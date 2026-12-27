#!/bin/sh
# Check the drafts of the RFC "one owner of the screen"
# (docs/rfcs/2026-12-27-one-owner-of-the-screen.md).
#
#   sh check-owner.sh lean   # Owner.lean, then every mutant of owner_mutants.py
#   sh check-owner.sh tlc    # HarnessWake.tla and HarnessStamp.tla: the design, each mistake, each probe
#
# Needs `lean` (4.35, core only) for the first and `java` with tla2tools.jar
# for the second (both are in the project's proof and tools images; set LEAN
# or TLA_JAR to name them elsewhere). Files that are made go to a temporary
# folder; nothing is written beside the drafts. Run in no gate: these are
# drafts.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  ${LEAN:-lean} "$here/Owner.lean"
  echo "LEAN ok: Owner.lean"
  python3 "$here/owner_mutants.py"
  ;;
tlc)
  jar=${TLA_JAR:-/opt/tla/tla2tools.jar}
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  cp "$here"/Harness*.tla "$here"/Harness*.cfg "$work"
  cd "$work"
  bad=0
  for model in HarnessWake HarnessStamp; do
    for cfg in "$model".cfg "$model".safety*.cfg "$model".mutant-*.cfg "$model".probe-*.cfg; do
      [ -f "$cfg" ] || continue
      out=$(java -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers "${WORKERS:-1}" \
        -metadir "$work/states-$cfg" -config "$cfg" "$model".tla 2>&1 || true)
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
  done
  [ "$bad" = 0 ] && echo "TLC ok" || { echo "TLC FAILED"; exit 1; }
  ;;
*)
  echo "usage: sh check-owner.sh lean|tlc" >&2
  exit 2
  ;;
esac
