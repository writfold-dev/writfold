#!/bin/sh
# Rehearse guardrails over the ontology (#317, #318), end to end: a query with
# an expectation, run as a mechanical gate, and the same query bound to a
# record with `@record`. Each case prints a "## " section with what
# `gate run`, `gate status` and `kb lint` said.
#
#   guardrail-gate.sh DIR    DIR must not exist
#
# Needs `writfold` and `git` on PATH. Nothing outside DIR is written.
set -eu
DIR=$1
[ ! -e "$DIR" ] || { echo "refusing: $DIR exists" >&2; exit 1; }
mkdir -p "$DIR" && DIR=$(cd "$DIR" && pwd)
export GIT_AUTHOR_NAME=rehearsal GIT_AUTHOR_EMAIL=rehearsal@example.invalid
export GIT_COMMITTER_NAME=rehearsal GIT_COMMITTER_EMAIL=rehearsal@example.invalid
unset WRITFOLD_KB WRITFOLD_SESSION WRITFOLD_RECORD
say() { printf '\n## %s\n' "$*"; }
show() { printf '$ %s\n' "$*"; "$@" 2>&1 || true; }
run() { show writfold kb gate run "$@" --run "$RUN" --repo "$DIR/kb"; }
status() { show writfold kb gate status --run "$RUN" --repo "$DIR/kb"; }

say "setup: the example vocabulary, a cluster, two services, a database and two gates"
git init -q -b main "$DIR/kb"
cd "$DIR/kb"
writfold kb init --example vocabulary >/dev/null
mkdir -p .writfold/gates
cat > .writfold/gates/hosted.toml <<'TOML'
schema = "writfold-gate/1"
id = "hosted"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["writfold", "kb", "find", "--where", "is:service !in:hosts", "--expect", "none"]
scope = [".writfold/vocabulary/**", "inventory/**"]
description = "every service runs on a cluster"
TOML
cat > .writfold/gates/decommission.toml <<'TOML'
schema = "writfold-gate/1"
id = "decommission"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["writfold", "kb", "find", "--where", "out:depends-on=@record !state:retired", "--expect", "none"]
scope = [".writfold/vocabulary/**", "inventory/**"]
description = "nothing that is still in service depends on this record"
TOML
writfold kb record asset harbor-cluster --kind cluster --name "Harbor cluster" >/dev/null
writfold kb record asset harbor-api --kind service --name "Harbor billing API" \
  --owner team-harbor --locator https://harbor.example/api >/dev/null
writfold kb record asset harbor-worker --kind service --name "Harbor worker" \
  --owner team-harbor --locator https://harbor.example/worker >/dev/null
writfold kb record asset harbor-db --kind database --name "Harbor ledger database" \
  --owner team-harbor >/dev/null
writfold kb record link hosts harbor-cluster harbor-api >/dev/null
writfold kb record link hosts harbor-cluster harbor-worker >/dev/null
writfold kb record link depends-on harbor-api harbor-db >/dev/null
writfold kb checkpoint --new-run --project harbor --task "Guardrail rehearsal" --note "started" >/dev/null
RUN_DIR=$(find runs -mindepth 2 -maxdepth 3 -name manifest.json | sed 's|/manifest.json$||' | sort | head -1)
RUN=$(basename "$RUN_DIR")
git add -A && git commit -qm "KB with a vocabulary, its assets and a run"

say "a guardrail that holds: every service is hosted"
show writfold kb find --where 'is:service !in:hosts' --expect none
run hosted
status

say "a guardrail that is violated: a service nobody hosts"
writfold kb record asset harbor-cron --kind service --name "Harbor cron" \
  --owner team-harbor --locator https://harbor.example/cron >/dev/null
show writfold kb find --where 'is:service !in:hosts' --expect none
run hosted
status

say "the inventory edited after a pass"
writfold kb record link hosts harbor-cluster harbor-cron >/dev/null
run hosted
writfold kb record asset harbor-batch --kind cluster --name "Harbor batch" >/dev/null
status

say "an expectation of something: a database exists"
show writfold kb find --where 'is:database' --expect some
show writfold kb find --where 'is:queue' --expect some

say "a file that did not read: none is not told"
cp inventory/assets/harbor-cron.json "$DIR/harbor-cron.json"
printf '{ not json' > inventory/assets/harbor-cron.json
show writfold kb find --where 'is:service !in:hosts' --expect none
cp "$DIR/harbor-cron.json" inventory/assets/harbor-cron.json

say "a query bound to a record: harbor-db is depended on by a service in use"
run decommission --record harbor-db
show writfold kb find --where 'out:depends-on=@record' --expect none

say "a pass for another record does not count"
run decommission --record harbor-api
status

say "a query naming a kind nobody declared"
cat > .writfold/gates/typo.toml <<'TOML'
schema = "writfold-gate/1"
id = "typo"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["writfold", "kb", "find", "--where", "is:servcie", "--expect", "none"]
scope = ["inventory/**"]
TOML
show writfold kb lint
rm .writfold/gates/typo.toml

say "a lifecycle edge that needs gates: one never sees its record, one does not exist"
cat > .writfold/vocabulary/lifecycles/guarded.toml <<'TOML'
schema = "writfold-lifecycle/1"
lifecycle = "guarded"
states = ["active", "retired"]
edges = ["active -> retired"]
final = ["retired"]

[needs]
"active -> retired" = ["gate:hosted", "gate:decomission"]
TOML
show writfold kb lint
rm .writfold/vocabulary/lifecycles/guarded.toml
