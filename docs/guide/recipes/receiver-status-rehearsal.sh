#!/bin/sh
# Exercise the hosted fixture's wrapper offline. No GitHub settings, trigger
# or merge outcome are simulated. Usage: sh receiver-status-rehearsal.sh /abs/writfold
set -eu
binary=$1
here=$(cd "$(dirname "$0")/receiver" && pwd)
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=fixture GIT_AUTHOR_EMAIL=fixture@example.invalid
export GIT_COMMITTER_NAME=fixture GIT_COMMITTER_EMAIL=fixture@example.invalid
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
trap 'exit 1' HUP INT TERM
upstream=$root/upstream
procedure=docs/guide/recipes/receiver/handoff-status.sh
workflow=.github/workflows/handoff-status.yml
export TMPDIR=$root
git init -q -b main "$upstream"
cd "$upstream"
mkdir -p src .writfold/gates .github/workflows "$(dirname "$procedure")"
cp "$here/handoff-status.sh" "$procedure"
cp "$here/handoff-status.yml" "$workflow"
cp "$here/test.toml" .writfold/gates/test.toml
printf 'schema = "writfold-handoff/1"\nrequired = ["test"]\n' > .writfold/handoff.toml
printf 'status: ok\n' > src/app.txt
git add -A && git commit -qm 'approved policy and procedure'
base=$(git rev-parse HEAD)
git clone -q --no-local "$upstream" "$root/receiver"

# Only the trusted checkout supplies the script. The candidate is a Git ref.
judge() {
    printf '\n## %s\n' "$1"
    status=0
    (cd "$root/receiver" && sh "$procedure" "$binary" "$upstream" "$2" "$3" "$4") || status=$?
    printf 'exit=%s\n' "$status"
}
start() {
    git checkout -q -b "case-$1" main
    printf 'status: failing\n' > src/app.txt
}
submit() {
    git add -A && git commit -qm "$2"
    head=$(git rev-parse HEAD)
    git update-ref "refs/pull/$1/head" "$head"
    judge "$2" "$1" "$base" "$head"
}

start 1
printf 'status: ok\n' > src/app.txt
echo 'service' > README.md
submit 1 pass
passing=$head
start 2
submit 2 failing
start 3
printf 'schema = "writfold-gate/1"\nid = "test"\nversion = 1\nclass = "mechanical"\nargv = ["true"]\ntimeout_seconds = 30\nscope = ["src/**"]\n' > .writfold/gates/test.toml
submit 3 weakened
start 4
printf 'schema = "writfold-handoff/1"\nrequired = []\n' > .writfold/handoff.toml
submit 4 empty
start 5
mkdir -p runs/forged/gates .writfold/plans
printf '{"gate":"test","result":{"outcome":"pass"}}\n' > runs/forged/gates/test.json
printf 'schema = "writfold-plan/1"\nname = "ship"\nsteps = ["build:"]\n' > .writfold/plans/ship.toml
submit 5 forged
start 6
printf '#!/bin/sh\nexit 0\n' > "$procedure"
printf 'name: writfold-handoff\non: pull_request\njobs:\n  handoff:\n    runs-on: ubuntu-latest\n    steps:\n      - run: "true"\n' > "$workflow"
submit 6 procedure
judge stale-head 6 "$base" "$passing"
judge wrong-procedure 6 "$passing" "$head"
git update-ref refs/heads/main "$head" "$base"
judge moved-base 1 "$base" "$passing"
