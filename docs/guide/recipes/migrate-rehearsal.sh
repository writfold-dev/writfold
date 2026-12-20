#!/bin/sh
# Rehearse the migration page (docs/guide/migrating-hooks.md, #728): the
# plugin's registrations proved with the self-test, one rule written in
# audit, a call it would have refused, and what the log and status then
# say. Every `$ writfold ...` line on the page is a line printed here.
#
#   migrate-rehearsal.sh DIR    DIR must not exist
#
# Needs `writfold` and `git` on PATH. Nothing outside DIR is written.
set -eu
DIR=$1
[ ! -e "$DIR" ] || { echo "refusing: $DIR exists" >&2; exit 1; }
mkdir -p "$DIR" && DIR=$(cd "$DIR" && pwd)
HERE=$(cd "$(dirname "$0")" && pwd)
export GIT_AUTHOR_NAME=rehearsal GIT_AUTHOR_EMAIL=rehearsal@example.invalid
export GIT_COMMITTER_NAME=rehearsal GIT_COMMITTER_EMAIL=rehearsal@example.invalid
unset WRITFOLD_KB WRITFOLD_SESSION WRITFOLD_RECORD CLAUDE_PLUGIN_ROOT
say() { printf '\n## %s\n' "$*"; }
show() { printf '$ %s\n' "$*"; "$@" 2>&1 || echo "# exit=$?"; }

git init -q -b main "$DIR/kb"
cd "$DIR/kb"
writfold kb init --example vocabulary >/dev/null
mkdir -p .writfold/guards
cp "$HERE/../../../plugins/writfold/hooks/hooks.json" hooks.json
cat > .writfold/guards/push-needs-a-run.toml <<'TOML'
schema = "writfold-guard-rule/1"
id = "push-needs-a-run"
event = "pre-tool-use"
commands = ["git push"]
require = ["run.current"]
action = "deny"
mode = "audit"
audit_until = "2099-01-31"
description = "a push only inside a run"
TOML
git add -A
git commit -qm "the KB, with one rule in audit"

say "selftest"
show writfold kb guard selftest --hooks hooks.json

say "check"
show writfold kb guard check --kind shell --command 'git push origin main' --session s1

say "status"
show writfold kb guard status

say "log"
show writfold kb guard log --rule push-needs-a-run
