#!/bin/sh
# Check the draft beside the RFC (docs/rfcs/2026-12-27-a-script-looks-and-proposes.md).
#
#   sh check.sh lean    # Compose.lean on the harness calculus's Term.lean, then every planted mistake
#
# Needs `lean` (4.35, core only): it is in the project's proof image. Set
# LEAN to name it elsewhere. Nothing is written beside the draft. Run in no
# gate: this is a draft.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  cp "$here/../2026-12-26-harness-calculus/Term.lean" "$here/Compose.lean" "$work"
  cd "$work"
  ${LEAN:-lean} -o Term.olean Term.lean
  LEAN_PATH="$work" ${LEAN:-lean} Compose.lean
  echo "LEAN ok: Compose.lean (on Term.lean of the harness calculus)"
  LEAN_PATH="$work" python3 "$here/mutants.py"
  ;;
*)
  echo "usage: sh check.sh lean" >&2
  exit 1
  ;;
esac
