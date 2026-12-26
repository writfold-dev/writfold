#!/bin/sh
# Check the drafts of the amendment "a goal over the run's plan"
# (docs/rfcs/2026-12-26-a-goal-holds-the-session.md).
#
#   sh check-plan.sh lean   # GoalPlan.lean, then every mutant of plan_mutants.py
#   sh check-plan.sh tlc    # HarnessGoalPlan.tla: the design, each mutant, each probe
#
# Needs `lean` (4.35, core only) for the first and `java` with tla2tools.jar
# for the second: both are in the project's proof and tools images. Set LEAN
# or TLA_JAR to name them elsewhere. TLC's files go to a temporary folder;
# nothing is written beside the drafts. Run in no gate: these are drafts.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  ${LEAN:-lean} "$here/GoalPlan.lean"
  echo "LEAN ok: GoalPlan.lean"
  python3 "$here/plan_mutants.py"
  ;;
tlc)
  jar=${TLA_JAR:-/opt/tla/tla2tools.jar}
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  cp "$here"/HarnessGoalPlan.tla "$here"/HarnessGoalPlan*.cfg "$work"
  cd "$work"
  bad=0
  for cfg in HarnessGoalPlan.cfg HarnessGoalPlan.mutant-*.cfg HarnessGoalPlan.probe-*.cfg; do
    out=$(java -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers "${WORKERS:-4}" \
      -metadir "$work/states-$cfg" -config "$cfg" HarnessGoalPlan.tla 2>&1 || true)
    hit=$(printf '%s\n' "$out" | sed -n 's/^Error: Invariant \([A-Za-z]*\) is violated.*/\1/p' | head -1)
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
  echo "usage: sh check-plan.sh lean|tlc" >&2
  exit 2
  ;;
esac
