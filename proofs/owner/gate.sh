#!/usr/bin/env bash
# End-to-end proof gate for `crates/writfold-harness-view/src/owner`
# (#1795, RFC 2026-12-27-one-owner-of-the-screen).
# Separate from Core's `proofs/` and `proofs/cells/` so neither triggers the other.
#
# Usage inside `ghcr.io/tauten-dev/tauten-lean:v2.11.1` (or with local Lean 4.35):
#   bash proofs/owner/gate.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
STARTED="$(date +%s)"
stamp() { echo "[$(( $(date +%s) - STARTED ))s] $*"; }

TMP_DIR="$(mktemp -d /tmp/writfold-owner-proof-gate.XXXXXX)"
trap 'rm -rf "$TMP_DIR"' EXIT

PROOFS_WORK="$TMP_DIR/owner"
cp -a "$ROOT/proofs/owner" "$PROOFS_WORK"
rm -rf "$PROOFS_WORK/.lake"

stamp "lake build (Owner, Audit)"
(
  cd "$PROOFS_WORK"
  lake build Owner Audit
)

stamp "mutants: proofs/owner/owner_mutants.py (34 planted mistakes)"
MUT_OUT="$TMP_DIR/mutants.log"
(
  cd "$PROOFS_WORK"
  LEAN="lake env lean" python3 owner_mutants.py
) | tee "$MUT_OUT"

SUMMARY="$(grep '^MUTANTS ' "$MUT_OUT" | tail -n 1 || true)"
if [[ "$SUMMARY" != "MUTANTS ok: 34 mutants" ]]; then
  echo "FAIL: unexpected mutant summary: $SUMMARY" >&2
  exit 1
fi

ELAPSED="$(( $(date +%s) - STARTED ))"
stamp "OWNER_PROOFS ok (${ELAPSED}s): $SUMMARY"
