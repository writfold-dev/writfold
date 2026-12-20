#!/bin/sh
# The flow's health as one mechanical gate (#750, docs/guide/flow-health.md):
# run each of the four reads in turn and stop at the first finding, printing
# that command and its own lines, then exiting with its status (2: a
# finding). Nothing here writes a rule or a record.
#
#   flow-health.sh [HOOKS.json]    run in the KB, as the gate's argv
#
# The registrations file is `hooks.json` here unless named.
set -u
HOOKS=${1:-hooks.json}

# Run one command; on a finding show it and stop with its status.
step() {
  out=$("$@" 2>&1)
  code=$?
  [ "$code" -eq 0 ] && { printf 'ok  %s\n' "$*"; return 0; }
  printf '$ %s\n%s\n' "$*" "$out"
  exit "$code"
}

step writfold kb lint --deny-warnings
# `kb check` reads the current run's gates, among them this one, whose
# receipt does not exist while it runs: that area cannot be clean here and is
# left to `gate status`. Every other area that asks for attention is a finding.
checked=$(writfold kb check 2>&1)
attention=$(printf '%s\n' "$checked" | grep ' \[attention\]' | grep -v '^check gates ')
[ -z "$attention" ] || { printf '$ writfold kb check\n%s\n' "$checked"; exit 2; }
printf 'ok  writfold kb check\n'
step writfold kb guard selftest --hooks "$HOOKS"
step writfold kb guard log
# `guard log` exits 2 for a rule that never matched and for an audit rule
# that would have refused; an audit rule whose end has passed enforces and
# is only flagged, so the flag is a finding here.
lapsed=$(writfold kb guard log 2>&1 | grep '!lapsed')
[ -z "$lapsed" ] || { printf '$ writfold kb guard log\n%s\n' "$lapsed"; exit 2; }
