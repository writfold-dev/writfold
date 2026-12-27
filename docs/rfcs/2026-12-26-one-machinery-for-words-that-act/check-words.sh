#!/bin/sh
# Check the drafts of the RFC "one machinery for words that act"
# (docs/rfcs/2026-12-26-one-machinery-for-words-that-act.md).
#
#   sh check-words.sh lean   # Words.lean, then every mutant of words_mutants.py
#   sh check-words.sh tlc    # HarnessList.tla: the design, each mutant, each probe
#   sh check-words.sh bytes  # match_draft.rs: the matcher over bytes, every small case, then its timing
#
# Needs `lean` (4.35, core only) for the first, `java` with tla2tools.jar
# for the second (both are in the project's proof and tools images; set LEAN
# or TLA_JAR to name them elsewhere) and `rustc` for the third. Files that
# are made go to a temporary folder; nothing is written beside the drafts.
# Run in no gate: these are drafts.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  ${LEAN:-lean} "$here/Words.lean"
  echo "LEAN ok: Words.lean"
  python3 "$here/words_mutants.py"
  ;;
tlc)
  jar=${TLA_JAR:-/opt/tla/tla2tools.jar}
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  cp "$here"/HarnessList.tla "$here"/HarnessList*.cfg "$work"
  cd "$work"
  bad=0
  for cfg in HarnessList.cfg HarnessList.mutant-*.cfg HarnessList.probe-*.cfg; do
    out=$(java -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers "${WORKERS:-4}" \
      -metadir "$work/states-$cfg" -config "$cfg" HarnessList.tla 2>&1 || true)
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
bytes)
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  ${RUSTC:-rustc} --edition 2021 -C opt-level=3 -o "$work/match_draft" "$here/match_draft.rs"
  "$work/match_draft" small
  "$work/match_draft" time "${PATHS:-}"
  ;;
*)
  echo "usage: sh check-words.sh lean|tlc|bytes" >&2
  exit 2
  ;;
esac
