#!/bin/sh
# Check the draft beside the RFC (docs/rfcs/2026-12-27-followed-flows.md).
#
#   sh check.sh lean    # FollowedFlow.lean, core Lean only
#
# Needs `lean` (4.35): it is in the project's proof image. Set LEAN to name it
# elsewhere. Run in no gate: this is a draft.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  ${LEAN:-lean} "$here/FollowedFlow.lean"
  echo "LEAN ok: FollowedFlow.lean"
  ;;
*)
  echo "usage: sh check.sh lean" >&2
  exit 1
  ;;
esac
