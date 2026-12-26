#!/bin/sh
# Check the draft beside the RFC (docs/rfcs/2026-12-26-a-run-without-a-plan.md).
#
#   sh check.sh lean          # PlanSet.lean, then every mutant of mutants.py
#
# `lean` needs Lean 4.35 (core only): it is in the project's proof image. Set
# LEAN to name it elsewhere; a wrapper that runs Lean in a container must see
# this folder and TMPDIR. Run in no gate: these are drafts.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  (cd "$here" && ${LEAN:-lean} PlanSet.lean)
  echo "LEAN ok: PlanSet.lean"
  python3 "$here/mutants.py"
  ;;
*)
  echo "usage: sh check.sh lean" >&2
  exit 1
  ;;
esac
