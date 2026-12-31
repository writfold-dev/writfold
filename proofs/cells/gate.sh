#!/usr/bin/env bash
# End-to-end pure-integer Lean 4 proof gate for crates/writfold-cells (#1400, #1923).
# Zero Charon/Aeneas extraction; runs in <5 s inside ghcr.io/tauten-dev/tauten-lean:v2.11.1.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
STARTED="$(date +%s)"
stamp() { echo "[$(( $(date +%s) - STARTED ))s] $*"; }

TMP_DIR="$(mktemp -d /tmp/writfold-cells-proof-gate.XXXXXX)"
trap 'rm -rf "$TMP_DIR"' EXIT

# Reuse prebuilt image packages and optional persistent WRITFOLD_CELLS_LAKE_CACHE volume.
LAKE_CACHE="${TAUTEN_LAKE_CACHE:-${WRITFOLD_CELLS_LAKE_CACHE:-$TMP_DIR/lake-cache}}"
mkdir -p "$LAKE_CACHE/packages" "$LAKE_CACHE/build"
if [[ -d /work/proofs/.lake/packages ]]; then
  for pkg in /work/proofs/.lake/packages/*; do
    base="$(basename "$pkg")"
    if [[ ! -e "$LAKE_CACHE/packages/$base" ]]; then
      ln -s "$pkg" "$LAKE_CACHE/packages/$base"
    fi
  done
fi

PROOFS_WORK="$TMP_DIR/cells"
cp -a "$ROOT/proofs/cells" "$PROOFS_WORK"
rm -rf "$PROOFS_WORK/.lake"
ln -s "$LAKE_CACHE" "$PROOFS_WORK/.lake"

stamp "lake build (Cells, Audit, cells-calc)"
(
  cd "$PROOFS_WORK"
  lake build TautenMachine.Calibrate Cells Audit cells-calc
)

stamp "calibrate: proofs/cells/Calibrate.lean"
CAL_OUT="$TMP_DIR/calibrate.log"
(
  cd "$PROOFS_WORK"
  lake env lean Calibrate.lean
) | tee "$CAL_OUT"

SUMMARY="$(grep '^CALIBRATE_SUMMARY ' "$CAL_OUT" | tail -n 1 || true)"
if [[ -z "$SUMMARY" ]]; then
  echo "FAIL: missing CALIBRATE_SUMMARY line" >&2
  exit 1
fi
if ! echo "$SUMMARY" | grep -q 'failures=0'; then
  echo "FAIL: calibration reported failures: $SUMMARY" >&2
  exit 1
fi

# Smoke-test the compiled native Lean oracle binary and verify locked differential vectors.
PING="$("$PROOFS_WORK/.lake/build/bin/cells-calc" ping)"
if [[ "$PING" != "ok" ]]; then
  echo "FAIL: cells-calc ping returned '$PING'" >&2
  exit 1
fi
if [[ -f "$ROOT/proofs/cells/differential_vectors.in" ]]; then
  "$PROOFS_WORK/.lake/build/bin/cells-calc" batch \
    < "$ROOT/proofs/cells/differential_vectors.in" \
    > "$TMP_DIR/differential_vectors.got"
  if ! diff -u "$ROOT/proofs/cells/differential_vectors.out" "$TMP_DIR/differential_vectors.got"; then
    echo "FAIL: differential_vectors.out drifted from compiled cells-calc oracle" >&2
    exit 1
  fi
fi

ELAPSED="$(( $(date +%s) - STARTED ))"
stamp "CELLS_PROOFS ok (${ELAPSED}s): $SUMMARY"
