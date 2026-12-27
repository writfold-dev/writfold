#!/bin/sh
# Check the drafts beside the RFC (docs/rfcs/2026-12-27-agents-and-messages.md).
#
#   sh check.sh lean    # Lifetime.lean and OnPool.lean, then every planted mistake of mutants.py
#   sh check.sh tlc     # AgentLoop.tla: the design, each planted mistake, each probe
#
# Needs `lean` (4.35, core only) for the first and `java` with tla2tools.jar
# for the second: both are in the project's proof and tools images. Set LEAN,
# JAVA or TLA_JAR to name them elsewhere. TLC's files go to a temporary
# folder; nothing is written beside the drafts. Run in no gate: these are
# drafts, and what TLC reports was checked up to the bounds of each
# configuration and no further.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  # OnPool.lean builds on the harness calculus's Term.lean and on Lifetime.lean.
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  cp "$here/../2026-12-26-harness-calculus/Term.lean" "$here/Lifetime.lean" "$here/OnPool.lean" "$work"
  cd "$work"
  ${LEAN:-lean} -o Term.olean Term.lean
  ${LEAN:-lean} -o Lifetime.olean Lifetime.lean
  echo "LEAN ok: Lifetime.lean"
  LEAN_PATH="$work" ${LEAN:-lean} OnPool.lean
  echo "LEAN ok: OnPool.lean (on Term.lean of the harness calculus)"
  LEAN_PATH="$work" python3 "$here/mutants.py"
  ;;
tlc)
  jar=${TLA_JAR:-/opt/tla/tla2tools.jar}
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  cp "$here"/*.tla "$here"/*.cfg "$work"
  cd "$work"
  bad=0
  for cfg in *.cfg; do
    model=${cfg%%.*}.tla
    out=$("${JAVA:-java}" -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers "${WORKERS:-2}" \
      -metadir "$work/states-$cfg" -config "$cfg" "$model" 2>&1 || true)
    hit=$(printf '%s\n' "$out" | sed -n 's/^Error: Invariant \([A-Za-z]*\) is violated.*/\1/p' | head -1)
    # TLC does not name a violated temporal property: a configuration has at most one.
    if [ -z "$hit" ] && printf '%s\n' "$out" | grep -q 'Temporal properties were violated'; then
      hit=$(sed -n 's/^PROPERTY \([A-Za-z]*\)$/\1/p' "$cfg" | head -1)
    fi
    want=$(sed -n '1s/.*\(Must violate\|Expected: a violation of\) \([A-Za-z]*\).*/\2/p' "$cfg")
    if [ "$hit" = "$want" ] && { [ -n "$want" ] || printf '%s\n' "$out" | grep -q 'No error has been found'; }; then
      echo "ok   $cfg: ${hit:-no error, $(printf '%s\n' "$out" | sed -n 's/.* \([0-9]* distinct states\) found.*/\1/p' | tail -1)}"
    else
      echo "FAIL $cfg: wanted ${want:-no error}, got ${hit:-$(printf '%s\n' "$out" | grep -m1 -E 'Error|No error|rror' || echo nothing)}"
      bad=1
    fi
  done
  [ "$bad" = 0 ] && echo "TLC ok" || { echo "TLC FAILED"; exit 1; }
  ;;
*)
  echo "usage: sh check.sh lean|tlc" >&2
  exit 1
  ;;
esac
