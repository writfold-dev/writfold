#!/bin/sh
# Check the drafts beside the RFC (docs/rfcs/2026-12-26-many-writers-one-kb.md).
#
#   sh check.sh lean    # Union.lean, then every mutant of mutants.py
#   sh check.sh tlc     # KbCommit.tla, KbSync.tla and KbUnion.tla: the design, each mutant, each probe
#                       # (a few minutes on four cores; KbUnion.cfg is most of it)
#   sh check.sh quick   # the same without KbUnion.cfg
#
# Needs `lean` (4.35, core only) for the first and `java` with tla2tools.jar
# for the others: both are in the project's proof and tools images. Set LEAN,
# JAVA or TLA_JAR to name them elsewhere. TLC's files go to a temporary
# folder; nothing is written beside the drafts. Run in no gate: these are
# drafts, and a bounded run that finds no error has checked its bounds only.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  ${LEAN:-lean} "$here/Union.lean"
  echo "LEAN ok: Union.lean"
  python3 "$here/mutants.py"
  ;;
tlc|quick)
  jar=${TLA_JAR:-/opt/tla/tla2tools.jar}
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  cp "$here"/*.tla "$here"/*.cfg "$work"
  cd "$work"
  bad=0
  for cfg in KbCommit.cfg KbCommit.mutant-*.cfg KbCommit.probe-*.cfg KbSync.cfg KbSync.mutant-*.cfg KbSync.probe-*.cfg KbUnion.cfg KbUnion.mutant-*.cfg KbUnion.probe-*.cfg; do
    if [ "$1" = quick ] && [ "$cfg" = KbUnion.cfg ]; then continue; fi
    out=$(${JAVA:-java} -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers "${WORKERS:-4}" \
      -metadir "$work/states-$cfg" -config "$cfg" "${cfg%%.*}.tla" 2>&1 || true)
    hit=$(printf '%s\n' "$out" | sed -n 's/^Error: \(Invariant\|Action property\) \([A-Za-z]*\) is violated.*/\2/p' | head -1)
    want=$(sed -n '1,3s/.*Expected: an\{0,1\} \([A-Za-z]*\) counterexample.*/\1/p' "$cfg" | head -1)
    states=$(printf '%s\n' "$out" | sed -n 's/^\([0-9]*\) states generated, \([0-9]*\) distinct states found.*/\2 distinct states/p' | tail -1)
    if [ "$hit" = "$want" ] && { [ -n "$want" ] || printf '%s\n' "$out" | grep -q 'No error has been found'; }; then
      echo "ok   $cfg: ${hit:-no error}${states:+, $states}"
    else
      echo "FAIL $cfg: wanted ${want:-no error}, got ${hit:-$(printf '%s\n' "$out" | grep -m1 -E 'Error|No error' || echo nothing)}"
      bad=1
    fi
  done
  [ "$bad" = 0 ] && echo "TLC ok" || { echo "TLC FAILED"; exit 1; }
  ;;
*)
  echo "usage: sh check.sh lean|tlc|quick" >&2
  exit 2
  ;;
esac
