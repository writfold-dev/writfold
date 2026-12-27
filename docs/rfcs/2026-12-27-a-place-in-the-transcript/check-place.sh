#!/bin/sh
# Check the draft of the RFC "a place in the transcript"
# (docs/rfcs/2026-12-27-a-place-in-the-transcript.md).
#
#   sh check-place.sh        # Place.lean, then every mutant of place_mutants.py
#
# Needs `lean` (4.35, core only; it is in the project's proof image, set LEAN
# to name it elsewhere). The copies go to a temporary folder; nothing is
# written beside the draft. Run in no gate: this is a draft.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
${LEAN:-lean} "$here/Place.lean"
echo "LEAN ok: Place.lean"
python3 "$here/place_mutants.py"
