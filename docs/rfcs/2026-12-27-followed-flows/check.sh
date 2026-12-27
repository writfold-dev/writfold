#!/bin/sh
# Check the laws beside the RFC (docs/rfcs/2026-12-27-followed-flows.md).
#
#   sh check.sh lean    # FollowedFlow.lean, core Lean only, then every planted mistake
#
# Needs `lean` (4.35): it is in the project's proof image. Set LEAN to name it
# elsewhere. Nothing is written beside this folder. Run in no gate: this is an
# RFC model.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  ${LEAN:-lean} "$here/FollowedFlow.lean"
  echo "LEAN ok: FollowedFlow.lean"
  python3 "$here/mutants.py"
  ;;
*)
  echo "usage: sh check.sh lean" >&2
  exit 1
  ;;
esac
