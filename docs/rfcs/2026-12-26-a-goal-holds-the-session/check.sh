#!/bin/sh
# Check the drafts beside the RFC (docs/rfcs/2026-12-26-a-goal-holds-the-session.md).
#
#   sh check.sh lean    # Goal.lean, then every mutant of mutants.py
#   sh check.sh tlc     # HarnessGoal.tla: the design, its liveness, each mutant, each probe
#                       # (about ten minutes on four cores)
#
# Needs `lean` (4.35, core only) for the first and `java` with tla2tools.jar
# for the second: both are in the project's proof and tools images. Set LEAN
# or TLA_JAR to name them elsewhere. TLC's files go to a temporary folder;
# nothing is written beside the drafts. Run in no gate: these are drafts.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  ${LEAN:-lean} "$here/Goal.lean"
  echo "LEAN ok: Goal.lean"
  python3 "$here/mutants.py"
  ;;
tlc)
  jar=${TLA_JAR:-/opt/tla/tla2tools.jar}
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  cp "$here"/HarnessGoal.tla "$here"/HarnessGoal*.cfg "$work"
  cd "$work"
  bad=0
  for cfg in HarnessGoal.cfg HarnessGoal.live.cfg HarnessGoal.mutant-*.cfg HarnessGoal.probe-*.cfg; do
    out=$(java -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers "${WORKERS:-4}" \
      -metadir "$work/states-$cfg" -config "$cfg" HarnessGoal.tla 2>&1 || true)
    hit=$(printf '%s\n' "$out" | sed -n 's/^Error: Invariant \([A-Za-z]*\) is violated.*/\1/p' | head -1)
    if [ -z "$hit" ] && printf '%s\n' "$out" | grep -q 'Temporal properties were violated'; then
      hit=Live
    fi
    want=$(sed -n '1s/.*\(Must violate\|Expected: a\) \([A-Za-z]*\).*/\2/p' "$cfg")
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
  echo "usage: sh check.sh lean|tlc" >&2
  exit 2
  ;;
esac
