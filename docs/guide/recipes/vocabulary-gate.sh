#!/bin/sh
# Rehearse a gate that keeps a KB conforming to its vocabulary (#279), end to
# end: `writfold kb vocab check` as a mechanical gate whose scope binds the
# vocabulary and the inventory. Each case prints a "## " section with what
# `gate run` and `gate status` said.
#
#   vocabulary-gate.sh DIR    DIR must not exist
#
# Needs `writfold` and `git` on PATH. Nothing outside DIR is written.
set -eu
DIR=$1
[ ! -e "$DIR" ] || { echo "refusing: $DIR exists" >&2; exit 1; }
mkdir -p "$DIR" && DIR=$(cd "$DIR" && pwd)
export GIT_AUTHOR_NAME=rehearsal GIT_AUTHOR_EMAIL=rehearsal@example.invalid
export GIT_COMMITTER_NAME=rehearsal GIT_COMMITTER_EMAIL=rehearsal@example.invalid
unset WRITFOLD_KB WRITFOLD_SESSION
say() { printf '\n## %s\n' "$*"; }
show() { printf '$ %s\n' "$*"; "$@" || true; }
run() { show writfold kb gate run vocabulary --run "$RUN" --repo "$DIR/kb"; }
status() { show writfold kb gate status --run "$RUN" --repo "$DIR/kb"; }

say "setup: a KB with the example vocabulary, three assets, one link and the gate"
git init -q -b main "$DIR/kb"
cd "$DIR/kb"
writfold kb init --example vocabulary >/dev/null
mkdir -p .writfold/gates
cat > .writfold/gates/vocabulary.toml <<'TOML'
schema = "writfold-gate/1"
id = "vocabulary"
version = 1
class = "mechanical"
timeout_seconds = 120
argv = ["writfold", "kb", "vocab", "check"]
scope = [".writfold/vocabulary/**", "inventory/**"]
description = "every asset and relationship fits the declared vocabulary"
TOML
writfold kb record asset harbor-cluster --kind cluster --name "Harbor cluster" >/dev/null
writfold kb record asset harbor-api --kind service --name "Harbor billing API" \
  --owner team-harbor --locator https://harbor.example/api >/dev/null
writfold kb record asset harbor-db --kind database --name "Harbor ledger database" \
  --owner team-harbor >/dev/null
writfold kb record link hosts harbor-cluster harbor-api >/dev/null
writfold kb checkpoint --new-run --project harbor --task "Vocabulary gate rehearsal" --note "started" >/dev/null
RUN_DIR=$(find runs -mindepth 2 -maxdepth 3 -name manifest.json | sed 's|/manifest.json$||' | sort | head -1)
RUN=$(basename "$RUN_DIR")
git add -A && git commit -qm "KB with a vocabulary, its assets and a run"

say "a conforming KB"
run
status

say "an asset of a kind nobody declared"
cat > inventory/assets/tide-board.json <<'JSON'
{
  "id": "tide-board",
  "kind": "dashboard",
  "name": "Tide board",
  "lifecycle": "active",
  "schema_version": 1
}
JSON
run
status
rm inventory/assets/tide-board.json

say "the vocabulary edited after a pass"
run
cat > .writfold/vocabulary/kinds/dashboard.toml <<'TOML'
schema = "writfold-asset-kind/1"
kind = "dashboard"
description = "A page people read to see how something is doing"
TOML
status
