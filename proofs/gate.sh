#!/usr/bin/env bash
# End-to-end proof gate for Writfold (tauten 2.0, #1898):
# 1. Pure-Rust -> bare Lean 4 drift check + typecheck for crates/writfold-domain
#    (`cargo-tauten emit-lean` + bare `lean`).
# 2. Charon + Aeneas extraction and drift check for crates/writfold-core against
#    proofs/Extracted/.
# 3. `lake build` (Calculus, Extracted, Writfold, Audit — full axiom audit).
# 4. Law coverage and core-mutant static checks.
# 5. Single-session in-Lean kernel calibration (`proofs/Calibrate.lean`),
#    emitting `CALIBRATE_SUMMARY ... failures=0` checked by `cargo tauten proofs`.
#
# Usage inside ghcr.io/tauten-dev/tauten-lean:v2.11.1:
#   cargo-tauten proofs [--update]
#   bash proofs/gate.sh [--update]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
UPDATE="${1:-}"
STARTED="$(date +%s)"
stamp() { echo "[$(( $(date +%s) - STARTED ))s] $*"; }

TMP_DIR="$(mktemp -d /tmp/writfold-proof-gate.XXXXXX)"
trap 'rm -rf "$TMP_DIR"' EXIT

# 1 & 2. Run pure-Lean emission (writfold-domain) and Charon+Aeneas extraction
# (writfold-core) in parallel in isolated shadow dirs (tauten#238, #1905).
DOMAIN_OUT="$TMP_DIR/domain-lean"
EXTRACT_OUT="$TMP_DIR/core-extract"
EMIT_ARGS=(--manifest-path "$ROOT/Cargo.toml" --target-dir "$TMP_DIR/emit-target" --out-dir "$DOMAIN_OUT" -- -p writfold-domain)
if [[ "${CARGO_NET_OFFLINE:-}" == "true" ]]; then
  EMIT_ARGS+=(--offline)
fi

stamp "parallel emit-lean (writfold-domain) + extract (charon $(charon version) / aeneas $(aeneas -version))"
(
  cargo-tauten emit-lean "${EMIT_ARGS[@]}"
  lean "$DOMAIN_OUT/WritfoldDomain.lean"
) > "$TMP_DIR/emit.log" 2>&1 &
EMIT_PID=$!

(
  sh "$ROOT/proofs/extract.sh" "$ROOT/crates/writfold-core" "$EXTRACT_OUT"
) > "$TMP_DIR/extract.log" 2>&1 &
EXTRACT_PID=$!

EMIT_OK=0
EXTRACT_OK=0
wait "$EMIT_PID" || EMIT_OK=$?
wait "$EXTRACT_PID" || EXTRACT_OK=$?
cat "$TMP_DIR/emit.log"
cat "$TMP_DIR/extract.log"
if [[ "$EMIT_OK" -ne 0 || "$EXTRACT_OK" -ne 0 ]]; then
  echo "FAIL: parallel emit-lean ($EMIT_OK) / extract ($EXTRACT_OK) failed" >&2
  exit 1
fi

if [[ "$UPDATE" == "--update" ]]; then
  mkdir -p "$ROOT/proofs/Domain"
  cp "$DOMAIN_OUT/WritfoldDomain.lean" "$ROOT/proofs/Domain/WritfoldDomain.lean"
  rm -rf "$ROOT/proofs/Extracted"
  cp -a "$EXTRACT_OUT" "$ROOT/proofs/Extracted"
  stamp "updated proofs/Domain/WritfoldDomain.lean and proofs/Extracted"
else
  if ! diff -u "$ROOT/proofs/Domain/WritfoldDomain.lean" "$DOMAIN_OUT/WritfoldDomain.lean"; then
    echo "FAIL: proofs/Domain/WritfoldDomain.lean differs from fresh emit-lean output; run 'sh proofs/refresh.sh'" >&2
    exit 1
  fi
  if ! diff -ru "$ROOT/proofs/Extracted" "$EXTRACT_OUT"; then
    echo "FAIL: proofs/Extracted differs from fresh translation of crates/writfold-core; run 'sh proofs/refresh.sh'" >&2
    exit 1
  fi
fi

# 3. Prepare an isolated Lake working copy (reusing prebuilt image mathlib/aeneas
#    packages and optional persistent TAUTEN_LAKE_CACHE / WRITFOLD_LAKE_CACHE volume).
LAKE_CACHE="${TAUTEN_LAKE_CACHE:-${WRITFOLD_LAKE_CACHE:-$TMP_DIR/lake-cache}}"
mkdir -p "$LAKE_CACHE/packages" "$LAKE_CACHE/build"
if [[ -d /work/proofs/.lake/packages ]]; then
  for pkg in /work/proofs/.lake/packages/*; do
    base="$(basename "$pkg")"
    if [[ ! -e "$LAKE_CACHE/packages/$base" ]]; then
      ln -s "$pkg" "$LAKE_CACHE/packages/$base"
    fi
  done
fi

PROOFS_WORK="$TMP_DIR/proofs"
cp -a "$ROOT/proofs" "$PROOFS_WORK"
rm -rf "$PROOFS_WORK/.lake"
ln -s "$LAKE_CACHE" "$PROOFS_WORK/.lake"

stamp "lake build (Calculus, Extracted, Writfold, Audit)"
(
  cd "$PROOFS_WORK"
  lake build TautenMachine.Calibrate Calculus Extracted Writfold Audit
)

# 4. Law coverage & core-mutant static checks.
stamp "law coverage"
python3 "$ROOT/laws/law_coverage.py"
stamp "core mutants: static checks"
python3 "$ROOT/laws/core_mutants.py" --check-sites

# 5. In-Lean kernel calibration (all 673 claims), parallelized via
#    TAUTEN_CALIBRATE_SHARD=k/n (tauten v2.0.3, #1903).
if [[ -z "${WRITFOLD_CALIBRATE_SHARDS:-}" ]]; then
  NCPUS="$(nproc 2>/dev/null || echo 4)"
  if [[ "$NCPUS" -ge 16 ]]; then
    SHARDS=12
  elif [[ "$NCPUS" -ge 8 ]]; then
    SHARDS=8
  else
    SHARDS=4
  fi
else
  SHARDS="$WRITFOLD_CALIBRATE_SHARDS"
fi
stamp "in-Lean calibration (Calibrate.lean, $SHARDS shard(s))"
if [[ "$SHARDS" -le 1 ]]; then
  (
    cd "$PROOFS_WORK"
    lake env lean Calibrate.lean
  )
else
  PIDS=()
  for ((k = 0; k < SHARDS; k++)); do
    (
      cd "$PROOFS_WORK"
      TAUTEN_CALIBRATE_SHARD="${k}/${SHARDS}" lake env lean Calibrate.lean > "$TMP_DIR/shard-${k}.log" 2>&1
    ) &
    PIDS+=($!)
  done
  SHARD_FAILED=0
  for ((k = 0; k < SHARDS; k++)); do
    if ! wait "${PIDS[$k]}"; then
      SHARD_FAILED=1
    fi
  done
  for ((k = 0; k < SHARDS; k++)); do
    cat "$TMP_DIR/shard-${k}.log"
  done
  if [[ "$SHARD_FAILED" -ne 0 ]]; then
    exit 1
  fi
fi

stamp "proofs gate: OK"
