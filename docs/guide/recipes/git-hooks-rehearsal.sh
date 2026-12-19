#!/bin/sh
# Rehearse the Git hook recipe (#722): one rule that owes a current run
# before `git commit` or `git push`, the two hooks installed, and a push
# written three ways. Each case prints a "## " section with what Git said.
#
#   git-hooks-rehearsal.sh DIR    DIR must not exist
#
# Needs `writfold` and `git` on PATH. Nothing outside DIR is written.
set -eu
DIR=$1
[ ! -e "$DIR" ] || { echo "refusing: $DIR exists" >&2; exit 1; }
mkdir -p "$DIR" && DIR=$(cd "$DIR" && pwd)
HERE=$(cd "$(dirname "$0")" && pwd)
export GIT_AUTHOR_NAME=rehearsal GIT_AUTHOR_EMAIL=rehearsal@example.invalid
export GIT_COMMITTER_NAME=rehearsal GIT_COMMITTER_EMAIL=rehearsal@example.invalid
unset WRITFOLD_KB WRITFOLD_SESSION WRITFOLD_RECORD
say() { printf '\n## %s\n' "$*"; }
show() { printf '$ %s\n' "$*"; "$@" 2>&1 || echo "# exit=$?"; }

git init -q --bare "$DIR/remote.git"
git init -q -b main "$DIR/kb"
cd "$DIR/kb"
git remote add origin "$DIR/remote.git"
writfold kb init --example vocabulary >/dev/null
mkdir -p .writfold/guards
cat > .writfold/guards/needs-a-run.toml <<'TOML'
schema = "writfold-guard-rule/1"
id = "needs-a-run"
event = "pre-tool-use"
commands = ["git commit", "git push"]
require = ["run.current"]
action = "deny"
description = "commit and push only inside a run"
TOML
git add -A
git commit -qm "the KB, before the hooks"
cp "$HERE/git-pre-push.sh" .git/hooks/pre-push
cp "$HERE/git-commit-msg.sh" .git/hooks/commit-msg
chmod +x .git/hooks/pre-push .git/hooks/commit-msg
cat > ship.sh <<'SH'
#!/bin/sh
git push origin main
SH

say "commit"
echo change > change.txt
git add change.txt
show git commit -m "a change"

say "push, plain"
show git push origin main

say "push, in sh -c with a variable"
show sh -c 'verb=push; git $verb origin main'

say "push, from a script"
show sh ship.sh
