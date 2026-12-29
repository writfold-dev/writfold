#!/bin/sh
# Rehearse units per member (#375) end to end: a repository whose KB holds
# a scope gate running changed-scope.sh (the files a change touches) and a
# design-review checklist with units = "each" over its manifest. Each case
# prints a "## " section with what `gate run` and `gate status` said.
# Covering units with reviewed reports is run by
# crates/writfold-kb/tests/agent_units_each.rs.
#
#   changed-scope-rehearsal.sh DIR     DIR must not exist
#
# Needs `writfold`, `git` and `sha256sum` on PATH. Nothing outside DIR is
# written.
set -eu
DIR=$1
HERE=$(cd "$(dirname "$0")" && pwd)
[ ! -e "$DIR" ] || { echo "refusing: $DIR exists" >&2; exit 1; }
mkdir -p "$DIR" && DIR=$(cd "$DIR" && pwd)
export GIT_AUTHOR_NAME=rehearsal GIT_AUTHOR_EMAIL=rehearsal@example.invalid
export GIT_COMMITTER_NAME=rehearsal GIT_COMMITTER_EMAIL=rehearsal@example.invalid
unset WRITFOLD_KB WRITFOLD_SESSION
say() { printf '\n## %s\n' "$*"; }
show() { printf '$ %s\n' "$*"; "$@" || true; }
run() { show writfold kb gate run changed --run "$RUN" --repo "$DIR/kb"; }
status() { show writfold kb gate status --run "$RUN" --repo "$DIR/kb"; }
review() {
    printf 'schema = "writfold-gate/1"\nid = "design-review"\nversion = 1\nclass = "checklist"\nscope = ["src/**"]\nitems_from = "changed/manifest.json"\nunits = "each"\n%s' "$1" \
        > .writfold/gates/design-review.toml
}

say "setup: three source files on main, the two gates, a run"
git init -q -b main "$DIR/kb"
cd "$DIR/kb"
writfold kb init >/dev/null
mkdir -p src .writfold/gates
for f in a b c; do printf 'fn %s() {}\n' "$f" > "src/$f.rs"; done
cp "$HERE/changed-scope.sh" .writfold/gates/changed-scope.sh
cat > .writfold/gates/changed.toml <<'EOF'
schema = "writfold-gate/1"
id = "changed"
version = 1
class = "mechanical"
argv = ["sh", "{gate}/changed-scope.sh", "--base", "main", "--out", "{artifacts}/manifest.json", "--", "src"]
timeout_seconds = 60
scope = ["src/**"]
retain = ["manifest.json"]
accept = ["satisfied"]
EOF
review ""
writfold kb checkpoint --new-run --project kb --task "units rehearsal" --note "started" >/dev/null
RUN_DIR=$(find runs -mindepth 2 -maxdepth 3 -name manifest.json | sed 's|/manifest.json$||' | sort | head -1)
RUN=$(basename "$RUN_DIR")
git add -A && git commit -qm "three files, the scope gate and the review checklist"
git checkout -q -b change

say "a change of three files owes three units"
printf 'fn a() { 1 }\n' > src/a.rs
printf 'fn b() { 2 }\n' > src/b.rs
printf 'fn n() {}\n' > src/new.rs
run
status

say "a fourth changed file makes the scope stale"
printf 'fn c() { 3 }\n' > src/c.rs
status
run
status

say "a deleted file is a member"
rm src/new.rs
git rm -q -f src/b.rs
run
kept=$(ls -td "$RUN_DIR"/evidence/changed-* | head -1)/manifest.json
grep -o '"id": "src/b.rs", "path": "src/b.rs", "digest": "[a-z]*"' "$kept"
status

say "a change outside the scope owes nothing, with empty allowed"
git checkout -q -f main
git checkout -q -B change
printf '# notes\n' > NOTES.md
run
status
review 'empty = "allowed"
'
status

say "a base that does not resolve"
sed -i 's/"--base", "main"/"--base", "no-such-base"/' .writfold/gates/changed.toml
run
kept=$(ls -td "$RUN_DIR"/evidence/changed-* | head -1)/manifest.json
grep -o '"coverage": "[a-z]*"' "$kept"
status
