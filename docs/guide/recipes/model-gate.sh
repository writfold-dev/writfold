#!/bin/sh
# Rehearse a gate whose command asks a model (#266), end to end, against a
# stand-in evaluator that asks no model and reaches no network. Each case
# prints a "## " section with what `gate run` and `gate status` said.
#
#   model-gate.sh DIR STANDIN_BIN    DIR must not exist; STANDIN_BIN holds
#                                    `evaluate` (fixtures/model-gate/bin)
#
# Needs `writfold` and `git` on PATH. Nothing outside DIR is written.
set -eu
DIR=$1
STANDIN=$(cd "$2" && pwd)
HERE=$(cd "$(dirname "$0")" && pwd)
[ ! -e "$DIR" ] || { echo "refusing: $DIR exists" >&2; exit 1; }
mkdir -p "$DIR" && DIR=$(cd "$DIR" && pwd)
export GIT_AUTHOR_NAME=rehearsal GIT_AUTHOR_EMAIL=rehearsal@example.invalid
export GIT_COMMITTER_NAME=rehearsal GIT_COMMITTER_EMAIL=rehearsal@example.invalid
unset WRITFOLD_KB WRITFOLD_SESSION
BASE_PATH=$PATH
say() { printf '\n## %s\n' "$*"; }
show() { printf '$ %s\n' "$*"; "$@" || true; }
with_evaluator() { PATH="$STANDIN:$BASE_PATH"; export PATH; }
without_evaluator() { PATH="$BASE_PATH"; export PATH; }
run() { show writfold kb gate run release-claims --run "$RUN" --repo "$DIR/service"; }
status() { show writfold kb gate status --run "$RUN" --repo "$DIR/service"; }

say "setup: a release note, its evidence, a rubric and the gate"
git init -q -b main "$DIR/service"
cd "$DIR/service"
mkdir -p docs evidence/release policies/release-claims .writfold/gates
echo "Retries are on by default." > docs/release.md
echo "test retry_default passed" > evidence/release/tests.txt
echo "Every claim in the release note is backed by an evidence file." > policies/release-claims/rubric.md
cp "$HERE/ask-model.sh" .writfold/gates/ask-model.sh
cat > .writfold/gates/release-claims.toml <<'TOML'
schema = "writfold-gate/1"
id = "release-claims"
version = 1
class = "observed"
description = "A model's judgment of the release note against the evidence files"
argv = ["sh", "{gate}/ask-model.sh", "{artifacts}", "policies/release-claims/rubric.md", "docs/release.md", "evidence/release/tests.txt"]
timeout_seconds = 120
scope = ["docs/release.md", "evidence/release/**", "policies/release-claims/**"]
retain = ["result.json"]
unknown_exit = [2, 127]
accept = ["satisfied"]
TOML
git add -A && git commit -qm "release note, evidence, rubric and gate"
git init -q -b main "$DIR/kb"
cd "$DIR/kb" && writfold kb init >/dev/null
writfold kb checkpoint --new-run --project service --task "Model gate rehearsal" --note "started" >/dev/null
RUN_DIR=$(find runs -mindepth 2 -maxdepth 3 -name manifest.json | sed 's|/manifest.json$||' | sort | head -1)
RUN=$(basename "$RUN_DIR")
# Writfold commits its own writes in a KB made in a new repository; this takes whatever else there is.
git add -A && git commit --allow-empty -qm "KB with a run"

say "evaluator not installed"
without_evaluator
run

say "evaluator abstains"
with_evaluator
MODEL_STANDIN_MODE=abstain run

say "evaluator judges a violation"
MODEL_STANDIN_MODE=fail run

say "evaluator judges the rubric met"
MODEL_STANDIN_MODE=pass run
status

say "rubric edited"
cd "$DIR/service" && echo "Every claim is backed, and nothing is promised." > policies/release-claims/rubric.md && cd "$DIR/kb"
status
cd "$DIR/service" && git checkout -q policies/release-claims/rubric.md && cd "$DIR/kb"

say "fresh clone without the evidence"
git add -A && git commit --allow-empty -qm "run with its receipt"
git clone -q "$DIR/kb" "$DIR/clone"
cd "$DIR/clone"
rm -rf "$RUN_DIR"/evidence
status
