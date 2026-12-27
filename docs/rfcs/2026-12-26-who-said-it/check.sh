#!/bin/sh
# Check the draft beside the RFC (docs/rfcs/2026-12-26-who-said-it.md).
#
#   sh check.sh lean          # Author.lean, then every mutant of mutants.py
#
# The draft imports the proof project's theorems over the extracted kernels,
# so it is checked inside that project: run this in the project's proof
# image (proofs/Dockerfile), where `lake` and the Aeneas library are. It
# builds the three modules the draft imports, then checks the draft and each
# mutant with `lake env lean`. Set LEAN to another command that checks one
# file in `proofs/`. Run in no gate: these are drafts.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
proofs=$(cd "$here/../../../proofs" && pwd)
case "${1:-}" in
lean)
  (cd "$proofs" && lake build Writfold.Current Writfold.Policy Writfold.Plan)
  (cd "$proofs" && ${LEAN:-lake env lean} "$here/Author.lean")
  echo "LEAN ok: Author.lean"
  python3 "$here/mutants.py"
  ;;
*)
  echo "usage: sh check.sh lean" >&2
  exit 1
  ;;
esac
