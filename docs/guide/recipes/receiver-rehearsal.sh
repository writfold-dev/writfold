#!/bin/sh
# Rehearse the receiver's pre-receive hook (#64, #376,
# recipes/receiver/pre-receive) on a bare repository: a push whose candidate
# passes the required gate lands (received=yes); pushes that weaken the gate,
# drop it from the required set, carry a forged receipt, skip it in a plan
# or rewrite their own copy of the hook are refused, because `writfold kb
# handoff receive` reads the policy from the protected ref, runs the gates
# itself into its own KB and judges that run. Deleting the protected branch
# is refused; a push to another branch is not judged. Each case prints a
# "## " section.
#
#   receiver-rehearsal.sh DIR     DIR must not exist
#
# Needs `writfold` and `git` on PATH. Uses DIR for repositories and temporary checkouts.
set -eu
DIR=$1
HERE=$(cd "$(dirname "$0")" && pwd)
[ ! -e "$DIR" ] || { echo "refusing: $DIR exists" >&2; exit 1; }
mkdir -p "$DIR" && DIR=$(cd "$DIR" && pwd)
export TMPDIR="$DIR"
export GIT_AUTHOR_NAME=rehearsal GIT_AUTHOR_EMAIL=rehearsal@example.invalid
export GIT_COMMITTER_NAME=rehearsal GIT_COMMITTER_EMAIL=rehearsal@example.invalid
unset WRITFOLD_KB WRITFOLD_SESSION WRITFOLD_KB_WORK WRITFOLD_PROTECTED
say() { printf '\n## %s\n' "$*"; }
gate() {
    printf 'schema = "writfold-gate/1"\nid = "%s"\nversion = 1\nclass = "mechanical"\nargv = ["sh", "-c", "%s"]\ntimeout_seconds = 30\nscope = ["src/**"]\n' "$1" "$2"
}
push() { git push -q origin "HEAD:${1:-main}" 2>&1 | sed -n 's/^remote: //p' | grep -E "^handoff|pre-receive|^gate|^# coverage|^# note: (origins|refused|this call|judged)|^writfold kb: refused" || true; printf 'landed=%s\n' "$(git ls-remote origin refs/heads/main | cut -c1-12)"; }

say "setup: a service with a test gate and its handoff policy, and the receiver's KB"
git init -q --bare "$DIR/service.git"
git clone -q "$DIR/service.git" "$DIR/author" 2>/dev/null
cd "$DIR/author"
mkdir -p src .writfold/gates
echo "status: ok" > src/app.txt
gate test 'test -z \"$WRITFOLD_RECEIVER_KB$WRITFOLD_KB$GIT_QUARANTINE_PATH\" && grep -q ok src/app.txt' > .writfold/gates/test.toml
printf 'schema = "writfold-handoff/1"\nrequired = ["test"]\n' > .writfold/handoff.toml
git add -A && git commit -qm "service, its test gate and the handoff policy"
git branch -M main && git push -q origin main
git init -q -b main "$DIR/receiver-kb"
# Writfold commits its own writes in a KB made in a new repository; this takes whatever else there is.
(cd "$DIR/receiver-kb" && writfold kb init >/dev/null && git add -A && git commit --allow-empty -qm "receiver KB")
cp "$HERE/receiver/pre-receive" "$DIR/service.git/hooks/pre-receive"
export WRITFOLD_RECEIVER_KB="$DIR/receiver-kb" WRITFOLD_PROJECT=service
chmod +x "$DIR/service.git/hooks/pre-receive"
say "a push that creates the protected branch"
WRITFOLD_PROTECTED=refs/heads/unborn git push -q origin HEAD:unborn 2>&1 | sed -n 's/^remote: //p' || true
[ -z "$(git ls-remote origin refs/heads/unborn)" ] || exit 1

say "a candidate that passes"
echo "status: ok, reported" > src/app.txt
git commit -qam "report status"
push
[ "$(git ls-remote origin refs/heads/main | cut -f1)" = "$(git rev-parse HEAD)" ] || exit 1

say "a candidate that fails and weakens the gate"
echo "status: failing" > src/app.txt
gate test 'true' > .writfold/gates/test.toml
git commit -qam "break it, and weaken the test"
push
git reset -q --hard origin/main

say "a candidate that drops the gate from the required set"
echo "status: failing" > src/app.txt
printf 'schema = "writfold-handoff/1"\nrequired = []\n' > .writfold/handoff.toml
git commit -qam "break it, and require nothing"
push
git reset -q --hard origin/main

say "a candidate that carries a forged receipt and a plan that skips the gate"
echo "status: failing" > src/app.txt
mkdir -p runs/forged/gates .writfold/plans
printf '{"gate": "test", "result": {"outcome": "pass"}}\n' > runs/forged/gates/test-forged.json
printf 'schema = "writfold-plan/1"\nname = "ship"\nsteps = ["build:"]\n' > .writfold/plans/ship.toml
git add -A && git commit -qm "break it, forge a pass, plan around the gate"
push
git reset -q --hard origin/main

say "a candidate that rewrites its own copy of the hook to accept everything"
echo "status: failing" > src/app.txt
mkdir -p hooks && printf '#!/bin/sh\nexit 0\n' > hooks/pre-receive
git add -A && git commit -qm "break it, and accept everything in my copy of the hook"
push
git reset -q --hard origin/main

say "a push that deletes the protected branch"
git push -q origin :main 2>&1 | sed -n 's/^remote: //p' | grep -E "pre-receive|^writfold kb: refused" || true
printf 'landed=%s\n' "$(git ls-remote origin refs/heads/main | cut -c1-12)"

say "a push to another branch"
echo "status: failing" > src/app.txt
git commit -qam "work in progress"
git push -q origin HEAD:wip 2>&1 | sed -n 's/^remote: //p' || true
printf 'wip=%s main=%s\n' "$(git ls-remote origin refs/heads/wip | cut -c1-12)" "$(git ls-remote origin refs/heads/main | cut -c1-12)"
