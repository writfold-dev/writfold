#!/bin/sh
# Rehearse the flow-health page (docs/guide/flow-health.md, #750): the gate
# over a flow's own files, owed by a flow row before a push, and one finding
# of each kind. Every `$ writfold ...` line on the page is a line printed
# here by `show`.
#
#   flow-health-rehearsal.sh DIR    DIR must not exist
#
# Needs `writfold`, `git` and `sh` on PATH. Nothing outside DIR is written.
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
writfold kb init >/dev/null
mkdir -p .writfold/guards .writfold/flows .writfold/gates
cp "$HERE/../../../plugins/writfold/hooks/hooks.json" hooks.json
cp "$HERE/flow-health.sh" flow-health.sh
cp "$HERE/flow-health.toml" .writfold/gates/flow-health.toml
cat > .writfold/flows/release.toml <<'TOML'
schema = "writfold-flow/1"
id = "release"

[[before]]
id = "health"
commands = ["git push"]
require = ["gate:flow-health"]
say = "A push is held until the flow's health gate is met."
TOML
writfold kb checkpoint --new-run --project demo --task "Flow health" --note "started" >/dev/null
RUN_DIR=$(find runs -mindepth 2 -maxdepth 3 -name manifest.json | sed 's|/manifest.json$||' | sort | head -1)
RUN=$(basename "$RUN_DIR")
git add -A && git commit -qm "a flow, its health gate and the plugin's registrations"
gate() { show writfold kb gate run flow-health --run "$RUN" --repo "$DIR/kb"; }

say "a push before the gate was run"
show writfold kb guard check --kind shell --command 'git push' --session s1

say "the gate, on a flow that is whole"
gate
show writfold kb guard check --kind shell --command 'git push' --session s1
show writfold kb gate status --run "$RUN" --repo "$DIR/kb"

say "the flow changes: the receipt is stale"
sed -i 's/^say = .*/say = "A push is held until the flow health gate is met."/' .writfold/flows/release.toml
show writfold kb gate status --run "$RUN" --repo "$DIR/kb"
git checkout -q .writfold/flows/release.toml

finding() {
  say "$1"
  gate
  printf '$ cat the gate'"'"'s stdout\n'
  cat "$(ls -dt .git/writfold/gates/"$RUN"/flow-health-* | head -1)/stdout.tail"
}

cat > .writfold/guards/typo.toml <<'TOML'
schema = "writfold-guard-rule/1"
id = "typo"
event = "pre-tool-use"
commands = ["git commit"]
requires = ["run.current"]
action = "deny"
TOML
finding "a finding of lint: a rule with a key nobody reads"
rm .writfold/guards/typo.toml

cat > .writfold/gates/orphan.toml <<'TOML'
schema = "writfold-gate/1"
id = "orphan"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["true"]
scope = ["inventory/**"]
TOML
finding "a finding of lint, as a warning: a gate nothing names"
rm .writfold/gates/orphan.toml

cp hooks.json hooks.whole
cat > hooks.json <<'JSON'
{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "exec writfold kb hook stop"}]}]}}
JSON
finding "a finding of the self-test: sites the registrations leave out"
mv hooks.whole hooks.json

cat > .writfold/guards/tag-needs-a-run.toml <<'TOML'
schema = "writfold-guard-rule/1"
id = "tag-needs-a-run"
event = "pre-tool-use"
commands = ["git tag"]
require = ["run.current"]
action = "deny"
TOML
finding "a finding of the log: a rule that never matched"
rm .writfold/guards/tag-needs-a-run.toml

cat > .writfold/guards/old-audit.toml <<'TOML'
schema = "writfold-guard-rule/1"
id = "old-audit"
event = "pre-tool-use"
commands = ["git tag"]
require = ["run.current"]
action = "deny"
mode = "audit"
audit_until = "2020-01-31"
TOML
show writfold kb guard check --kind shell --command 'git tag v2' --session s1
finding "a finding of the log: an audit whose end has passed"
rm .writfold/guards/old-audit.toml

say "the flow is whole again"
gate
