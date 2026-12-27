#!/bin/sh
# Check the drafts beside the RFC (docs/rfcs/2026-12-22-sessions-in-daily-use.md, the amendment on a cut inside a turn).
#
#   sh check.sh lean    # Cut.lean, then every mutant of mutants.py
#   sh check.sh tlc     # HarnessCutInTurn.tla: the design, its liveness, each mutant, each probe
#
# Needs `lean` (4.35, core only) for the first and `java` with tla2tools.jar
# for the second: both are in the project's proof and tools images. Set LEAN
# or TLA_JAR to name them elsewhere. TLC's files go to a temporary folder;
# nothing is written beside the drafts. Run in no gate: these are drafts.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  ${LEAN:-lean} "$here/Cut.lean"
  echo "LEAN ok: Cut.lean"
  python3 "$here/mutants.py"
  ;;
tlc)
  jar=${TLA_JAR:-/opt/tla/tla2tools.jar}
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  cp "$here"/HarnessCutInTurn.tla "$here"/HarnessCutInTurn*.cfg "$work"
  cd "$work"
  bad=0
  for cfg in HarnessCutInTurn.cfg HarnessCutInTurn.design-*.cfg HarnessCutInTurn.mutant-*.cfg HarnessCutInTurn.probe-*.cfg; do
    out=$(java -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers "${WORKERS:-4}" \
      -metadir "$work/states-$cfg" -config "$cfg" HarnessCutInTurn.tla 2>&1 || true)
    hit=$(printf '%s\n' "$out" | sed -n 's/^Error: Invariant \([A-Za-z]*\) is violated.*/\1/p' | head -1)
    want=$(sed -n '1s/.*\(Must violate\|Expected: a\) \([A-Za-z]*\).*/\2/p' "$cfg")
    if [ "$hit" = "$want" ] && { [ -n "$want" ] || printf '%s\n' "$out" | grep -q 'No error has been found'; }; then
      echo "ok   $cfg: ${hit:-no error, $(printf '%s\n' "$out" | sed -n 's/.* \([0-9]* distinct states\) found.*/\1/p' | tail -1)}"
    else
      echo "FAIL $cfg: wanted ${want:-no error}, got ${hit:-$(printf '%s\n' "$out" | grep -m1 -E 'Error|No error' || echo nothing)}"
      bad=1
    fi
  done
  [ "$bad" = 0 ] && echo "TLC ok" || { echo "TLC FAILED"; exit 1; }
  ;;
*)
  echo "usage: sh check.sh lean|tlc" >&2
  exit 2
  ;;
esac
