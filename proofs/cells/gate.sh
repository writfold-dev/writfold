#!/usr/bin/env bash
# End-to-end proof gate for crates/writfold-cells (#1400, RFC 2026-12-24-layout-kernel).
# Separate from Core's proofs/ so neither triggers the other.
#
# Usage inside ghcr.io/tauten-dev/tauten-lean:v2.4.0:
#   bash proofs/cells/gate.sh [--update]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
UPDATE="${1:-}"
STARTED="$(date +%s)"
stamp() { echo "[$(( $(date +%s) - STARTED ))s] $*"; }

TMP_DIR="$(mktemp -d /tmp/writfold-cells-proof-gate.XXXXXX)"
trap 'rm -rf "$TMP_DIR"' EXIT

# 1. Charon + Aeneas extraction and drift check for crates/writfold-cells.
stamp "extract: charon $(charon version) / aeneas $(aeneas -version)"
EXTRACT_OUT="$TMP_DIR/cells-extract"
sh "$ROOT/proofs/cells/extract.sh" "$ROOT/crates/writfold-cells" "$EXTRACT_OUT"
if [[ "$UPDATE" == "--update" ]]; then
  rm -rf "$ROOT/proofs/cells/Extracted"
  cp -a "$EXTRACT_OUT" "$ROOT/proofs/cells/Extracted"
  stamp "updated proofs/cells/Extracted"
else
  stamp "drift check against proofs/cells/Extracted"
  if ! diff -ru "$ROOT/proofs/cells/Extracted" "$EXTRACT_OUT"; then
    echo "FAIL: proofs/cells/Extracted differs from fresh translation of crates/writfold-cells" >&2
    exit 1
  fi
fi

# 2. Isolated Lake working copy reusing prebuilt image mathlib/aeneas packages
#    and optional persistent WRITFOLD_CELLS_LAKE_CACHE volume.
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

stamp "lake build (Extracted, Cells, Audit)"
(
  cd "$PROOFS_WORK"
  lake build TautenMachine.Calibrate Extracted Cells Audit
)

# 3. Single-session kernel-replayed calibration of all 15 extracted functions.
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

ELAPSED="$(( $(date +%s) - STARTED ))"
stamp "CELLS_PROOFS ok (${ELAPSED}s): $SUMMARY"
