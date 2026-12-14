#!/bin/sh
# Rehearse the knowledge, plan and improvement journey (#286) over a declared
# vocabulary, end to end on the built binary: declared words, valid, invalid
# and incomplete records, a plan whose retire step relies on a ticket (a
# premise, pinned when the step is done), guarded retirement with fresh,
# failed, stale and wrong-subject evidence, a declared on-record exception, a
# reflection and a reviewed change to a constraint, drift of each input on its
# own (the premise among them), a gate that declares a premise with each of
# its bindings moved in turn (stage 3, #326), an adoption of a moved premise
# and the fresh check it does not replace (stage 5, #327), the standards
# fixture's cases on their native side (stage 7, #329), and a replay on a
# rebuilt index, a fresh clone and an earlier commit; then stage 9 (#358): a
# fake worker (fixtures/kb/agent-review/worker.sh) traced through the execution
# view (`agent view`) from profile to reflection, beside agent inspect, plan
# status and gate status, with its adverse rows, and what it does not show.
# Each case prints a "## " section with what the verbs said.
#
#   ontology-journey.sh DIR    DIR must not exist
#
# Needs `writfold` with `record asset --field` (#419), `git` and `python3`
# (standard library for reading JSON) on PATH, and the repository's
# fixtures/vocabulary-interop/ and fixtures/kb/agent-review/ beside this
# recipe. Nothing outside DIR is written.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
DIR=$1
[ ! -e "$DIR" ] || { echo "refusing: $DIR exists" >&2; exit 1; }
mkdir -p "$DIR" && DIR=$(cd "$DIR" && pwd)
export GIT_AUTHOR_NAME=rehearsal GIT_AUTHOR_EMAIL=rehearsal@example.invalid
export GIT_COMMITTER_NAME=rehearsal GIT_COMMITTER_EMAIL=rehearsal@example.invalid
unset WRITFOLD_KB WRITFOLD_SESSION WRITFOLD_RECORD
say() { printf '\n## %s\n' "$*"; }
show() { printf '$ %s\n' "$*"; "$@" 2>&1 || true; }
pick() { grep "$@" || true; } # a filter that may match nothing
norm() { sed -e 's/ kb=[^ ]*//' -e 's/ index=[^ ]*//'; } # the two trailer words that say how, not what
V=.writfold/vocabulary
asset() { # ID KIND NAME OWNER [EXTRA JSON LINES]
  printf '{\n  "id": "%s",\n  "kind": "%s",\n  "name": "%s",\n  "owner": "%s",\n  "lifecycle": "active",\n%s  "schema_version": 1\n}\n' \
    "$1" "$2" "$3" "$4" "${5:-}" > "inventory/assets/$1.json"
}

say "setup: a vocabulary of services, databases and teams, two gates and a plan"
git init -q -b main "$DIR/kb"
cd "$DIR/kb"
writfold kb init >/dev/null
mkdir -p $V/kinds/org $V/relations $V/lifecycles .writfold/gates .writfold/plans
cat > $V/kinds/workload.toml <<'TOML'
schema = "writfold-asset-kind/1"
kind = "workload"
description = "Anything that runs"
required = ["owner"]
lifecycle = "workload"
TOML
cat > $V/kinds/service.toml <<'TOML'
schema = "writfold-asset-kind/1"
kind = "service"
description = "A deployed process with an API"
is_a = "workload"
required = ["locator"]

[field.locator]
type = "string"

[field.criticality]
type = "string"
enum = ["low", "medium", "high"]
TOML
cat > $V/kinds/database.toml <<'TOML'
schema = "writfold-asset-kind/1"
kind = "database"
description = "A store of records"
is_a = "workload"
TOML
cat > $V/kinds/postgres-database.toml <<'TOML'
schema = "writfold-asset-kind/1"
kind = "postgres-database"
description = "A database that speaks the Postgres protocol"
is_a = "database"
required = ["pg_version"]

[field.pg_version]
type = "integer"
minimum = 12
maximum = 17
TOML
cat > $V/kinds/org/team.toml <<'TOML'
schema = "writfold-asset-kind/1"
kind = "team"
description = "A group answerable for workloads"
TOML
cat > $V/relations/owned-by.toml <<'TOML'
schema = "writfold-relation/1"
relation = "owned-by"
description = "The team answerable for a workload"
from = ["workload"]
to = ["org/team"]
each_from = "one"
TOML
cat > $V/relations/depends-on.toml <<'TOML'
schema = "writfold-relation/1"
relation = "depends-on"
description = "A service needs another service or a database"
from = ["service"]
to = ["service", "database"]
TOML
cat > $V/lifecycles/workload.toml <<'TOML'
schema = "writfold-lifecycle/1"
lifecycle = "workload"
states = ["planned", "active", "deprecated", "retired"]
edges = ["planned -> active", "active -> deprecated", "deprecated -> retired"]
past = ["active -> retired"]
final = ["retired"]

[needs]
"deprecated -> retired" = ["gate:decommission"]

[invariants]
never = ["retired -> active"]
TOML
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
cat > .writfold/gates/decommission.toml <<'TOML'
schema = "writfold-gate/1"
id = "decommission"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["writfold", "kb", "find", "--where", "out:depends-on=@record !state:retired", "--expect", "none"]
scope = [".writfold/vocabulary/**", "inventory/**"]
description = "nothing still in service depends on this record"
TOML
cat > .writfold/gates/reflected.toml <<'TOML'
schema = "writfold-gate/1"
id = "reflected"
version = 1
class = "run-record"
require = ["run.reflected"]
description = "the run holds a reflection entry and a proposal or an explicit none"
TOML
cat > .writfold/plans/retire.toml <<'TOML'
schema = "writfold-plan/1"
name = "retire"
description = "check the vocabulary, retire what is owed, reflect"
steps = ["check: vocabulary", "retire: premise=HBR-7", "reflect: reflected"]
TOML
printf '$ writfold kb lint\n'
writfold kb lint 2>&1
show writfold kb vocab

say "typed asset worksheet: the declarations before any records (#419)"
# Compare the document, not the display rows (their instance counts change).
vocabulary() {
  writfold kb vocab --json > "$DIR/vocab.json" || [ "$?" = 2 ]
  python3 -I -c '
import json, sys
reply = json.load(sys.stdin)
if "vocabulary" not in reply:
    sys.exit(reply["trailer"]["reason"])
v = reply["vocabulary"]
if not v["whole"]:
    sys.exit("unread: " + json.dumps(v["unread"]))
print(json.dumps(v, sort_keys=True))
' < "$DIR/vocab.json"
}
field_pin() {
  writfold kb cite make --kind vocab id=kind:postgres-database#field:pg_version |
    sed -n 's/^cite .* def=\([0-9a-f]*\) .*/\1/p'
}
vocabulary > "$DIR/before.json"
FIELD_PIN=$(field_pin)
[ "${#FIELD_PIN}" = 16 ]
# This worksheet is for these Harbor declarations only, not a second validator.
python3 -I - "$DIR/before.json" <<'PY'
import json, sys
with open(sys.argv[1]) as source:
    v = json.load(source)
assert v["schema"] == "writfold-vocabulary/1"
kind, = (k for k in v["kinds"] if k["name"] == "postgres-database")
print("identity:", v["identity"])
print(json.dumps({k: kind[k] for k in ("name", "at", "def", "ancestors", "chain")}))
assert kind["chain"] == "whole" and kind["ancestors"] == ["database", "workload"]
groups = {}
for source in ("required", "fields"):
    for row in kind[source]:
        group = groups.setdefault(row["key"], {"required": [], "fields": []})
        group[source].append(row)
assert set(groups) == {"owner", "pg_version"}
assert groups["owner"] == {"required": [{"key": "owner", "from": "workload"}], "fields": []}
version = groups["pg_version"]
assert version["required"] == [{"key": "pg_version", "from": kind["name"]}]
field, = version["fields"]
assert field == {"key": "pg_version", "from": kind["name"], "type": "integer",
                 "minimum": 12, "maximum": 17, "enum": None}
assert kind["lifecycle"] == {"from": "workload", "name": "workload"}
life, = (l for l in v["lifecycles"] if l["name"] == kind["lifecycle"]["name"])
states = [s["state"] for s in life["states"]]
assert states[0] == "planned" and "active" in states
print("--owner", json.dumps(groups["owner"]))
print("--field {key}:{type}=".format(**field), json.dumps(version))
print("--lifecycle", states, "from", kind["lifecycle"]["from"])
PY

say "typed asset refusals: same fresh ID, no file after each attempt"
writfold kb record asset team-harbor --kind org/team --name 'Harbor team'
ledger=inventory/assets/harbor-ledger.json
refuse_ledger() {
  printf '$ writfold kb record asset harbor-ledger --kind postgres-database --name "Harbor ledger" --lifecycle active %s\n' "$*"
  code=0
  writfold kb record asset harbor-ledger --kind postgres-database --name 'Harbor ledger' \
    --lifecycle active "$@" 2>&1 || code=$?
  [ "$code" = 3 ] && [ ! -e "$ledger" ] || exit 1
  printf 'exit 3, no ledger file\n'
}
refuse_ledger --owner team-harbor --field pg_version:string=15
refuse_ledger --owner team-harbor --field pg_version:integer=18
refuse_ledger --owner team-harbor --field pg_version:integer=18 --field pg_version:integer=15
refuse_ledger --field pg_version:integer=15 --field owner:string=other

say "typed asset creation: owner is a field, owned-by is a link"
writfold kb record asset harbor-ledger --kind postgres-database \
  --name 'Harbor ledger' --owner team-harbor --lifecycle active \
  --field pg_version:integer=15
grep '^  "pg_version": 15$' "$ledger"
code=0
writfold kb vocab check > "$DIR/unlinked.txt" 2>&1 || code=$?
cat "$DIR/unlinked.txt"
[ "$code" = 2 ]
grep -q 'owned-by takes one per postgres-database; harbor-ledger has none' "$DIR/unlinked.txt"
writfold kb record link owned-by harbor-ledger team-harbor
writfold kb vocab check
vocabulary > "$DIR/after.json"
cmp "$DIR/before.json" "$DIR/after.json"
[ "$(field_pin)" = "$FIELD_PIN" ]
printf 'same vocabulary and pg_version citation def: %s\n' "$FIELD_PIN"

say "valid knowledge: a team, a service, a database, and the links between them"
writfold kb record asset harbor-api --kind service --name "Harbor API" \
  --owner team-harbor --locator https://harbor.example/api >/dev/null
writfold kb record asset harbor-reports --kind postgres-database \
  --name 'Harbor reports' --owner team-harbor --lifecycle active \
  --field pg_version:integer=14 >/dev/null
asset harbor-cache database "Harbor cache" team-harbor
writfold kb record link owned-by harbor-api team-harbor >/dev/null
writfold kb record link owned-by harbor-reports team-harbor >/dev/null
writfold kb record link owned-by harbor-cache team-harbor >/dev/null
writfold kb record link depends-on harbor-api harbor-ledger >/dev/null
show writfold kb vocab check
git add -A && git commit -qm "KB with a vocabulary and a conforming estate"
GOOD=$(git rev-parse HEAD)
judged_good() { writfold kb vocab check 2>&1 || true; writfold kb find --where 'is:database' 2>&1 || true; }
judged_good | norm > "$DIR/judged-good.txt"

say "invalid: a kind nobody declared, then hand edits of the type and range for the reader"
show writfold kb record asset harbor-queue --kind queue --name "Harbor queue"
asset harbor-ledger postgres-database "Harbor ledger" team-harbor '  "pg_version": "15",
'
asset harbor-reports postgres-database "Harbor reports" team-harbor '  "pg_version": 18,
'
show writfold kb vocab check
git checkout -q -- inventory

say "incomplete: a required field missing, an owner missing, a second owner"
show writfold kb record asset harbor-orders --kind postgres-database --name "Harbor orders" --owner team-harbor
writfold kb record asset harbor-orders --kind postgres-database \
  --name 'Harbor orders' --owner team-harbor --lifecycle active \
  --field pg_version:integer=16 >/dev/null
show writfold kb vocab check
writfold kb record asset team-dock --kind org/team --name "Dock team" >/dev/null
show writfold kb record link owned-by harbor-api team-dock
git checkout -q -- inventory
git clean -fdq inventory

say "a graph that conforms, a scope that is not whole: an unread file is not a pass"
printf '{ not json' > inventory/relationships/owned-by__harbor-cache__team-harbor.json
show writfold kb vocab check
show writfold kb find --where 'is:workload !out:owned-by' --expect none
git checkout -q -- inventory

say "witnesses: what is written is not what is derived"
show writfold kb find --where 'is:database'
show writfold kb find --where 'kind:database'
show writfold kb find --where 'is:database !kind:postgres-database'
show writfold kb context harbor-ledger
cat inventory/assets/harbor-ledger.json

say "the plan: a run, a plan whose retire step names a premise, the vocabulary cited"
writfold kb status harbor-api --set active >/dev/null
git add -A && git commit -qm "harbor-api is active"
show writfold kb cite make --kind vocab id=kind:postgres-database#field:pg_version
show writfold kb checkpoint --new-run --project harbor --task "Retire the harbor estate" --note "started"
RUN=$(ls runs | head -1)
show writfold kb plan set retire --run "$RUN" --repo "$DIR/kb"
show writfold kb plan status --gates --run "$RUN" --repo "$DIR/kb"
show writfold kb vocab next harbor-ledger --run "$RUN" --repo "$DIR/kb"

say "premises: the ticket the retire step relies on, and a citation, which is not a pin"
show writfold kb record ticket HBR-7 --title "Retire the harbor estate" --assets harbor-ledger,harbor-reports \
  --status todo --summary "retire harbor-ledger and harbor-reports once nothing in service depends on them"
TOKEN=$(writfold kb cite make --kind vocab id=lifecycle:workload#edge:deprecated-\>retired | sed -n 's/^cite [^ ]* \(⟦.*⟧\)$/\1/p')
show writfold kb checkpoint --run "$RUN" --note "Plan: retire harbor-ledger once harbor-api is gone. Relying on $TOKEN"
show writfold kb plan status --run "$RUN" --repo "$DIR/kb"
git add -A && git commit -qm "run, plan and a cited reliance"

say "step 1: the vocabulary gate, then the step is done"
show writfold kb gate run vocabulary --run "$RUN" --repo "$DIR/kb"
show writfold kb plan advance --run "$RUN" --repo "$DIR/kb"

say "retirement refused: no evidence for this record"
writfold kb status harbor-ledger --set deprecated >/dev/null
show writfold kb status harbor-ledger --set retired

say "evidence that fails: a service in use still depends on the database"
show writfold kb gate run decommission --record harbor-ledger --run "$RUN" --repo "$DIR/kb"
show writfold kb find --where 'out:depends-on=harbor-ledger !state:retired'
show writfold kb status harbor-ledger --set retired

say "evidence about another record does not count"
writfold kb status harbor-reports --set deprecated >/dev/null
show writfold kb gate run decommission --record harbor-api --run "$RUN" --repo "$DIR/kb"
show writfold kb status harbor-reports --set retired

say "evidence that went stale: the inventory moved after the pass"
show writfold kb gate run decommission --record harbor-reports --run "$RUN" --repo "$DIR/kb"
writfold kb record asset team-dock --kind org/team --name "Dock team" >/dev/null
show writfold kb status harbor-reports --set retired
show writfold kb gate run decommission --record harbor-reports --run "$RUN" --repo "$DIR/kb"
show writfold kb status harbor-reports --set retired

say "fresh evidence: the dependent is retired, so the database may be"
writfold kb status harbor-api --set deprecated >/dev/null
show writfold kb gate run decommission --record harbor-api --run "$RUN" --repo "$DIR/kb"
show writfold kb status harbor-api --set retired
show writfold kb gate run decommission --record harbor-ledger --run "$RUN" --repo "$DIR/kb"
show writfold kb status harbor-ledger --set retired
git add -A && git commit -qm "harbor-api, harbor-ledger and harbor-reports retired"

say "an edge that is not clean: retiring without deprecating, on the record"
show writfold kb status harbor-cache --set retired
show writfold kb status harbor-cache --set retired --note "never used; switched off in the console" --by owner
grep -A6 writfold_change inventory/assets/harbor-cache.json
git add -A && git commit -qm "harbor-cache retired on the record"

say "a hand edit across a gated edge is flagged, not taken"
asset harbor-batch database "Harbor batch" team-harbor
sed -i 's/"lifecycle": "active"/"lifecycle": "deprecated"/' inventory/assets/harbor-batch.json
writfold kb record link owned-by harbor-batch team-harbor >/dev/null
git add -A && git commit -qm "harbor-batch is deprecated"
sed -i 's/"lifecycle": "deprecated"/"lifecycle": "retired"/' inventory/assets/harbor-batch.json
show writfold kb vocab check --since HEAD
git checkout -q -- inventory
show writfold kb gate status --run "$RUN" --repo "$DIR/kb"

say "step 2 done: its premise is pinned now, at completion, not when the plan was read"
show writfold kb plan advance --run "$RUN" --repo "$DIR/kb"
sed -n '/"premises"/,/]/p' runs/"$RUN"/plan/done-retire.1~retire.json
printf 'pinned blob is the ticket file now: %s\n' \
  "$(grep -q "$(git hash-object ktlo/*/hbr-7-*.md)" runs/"$RUN"/plan/done-retire.1~retire.json && echo yes || echo no)"

say "reflection: what the run learned is written down and cites the constraint it concerns"
OLD=$(ls runs/"$RUN"/gates/vocabulary-*.json | head -1)
OLDSUM=$(sha256sum "$OLD" | cut -d' ' -f1)
PIN=$(writfold kb cite make --kind vocab id=kind:postgres-database#field:pg_version | sed -n 's/^cite [^ ]* \(⟦.*⟧\)$/\1/p')
show writfold kb checkpoint --run "$RUN" --note "reflection: retiring went by the gates, and harbor-reports still ran Postgres 14, which no longer gets fixes. The constraint to review is $PIN"
show writfold kb checkpoint --run "$RUN" --note "no proposal: the constraint changes through a reviewed Git change, not a record"
show writfold kb gate run reflected --run "$RUN" --repo "$DIR/kb"
show writfold kb plan advance --run "$RUN" --repo "$DIR/kb"
git add -A && git commit -qm "the run's reflection"

say "a reviewed change to a constraint: a branch, its diff, a merge"
git switch -q -c tighten-pg-version
sed -i 's/minimum = 12/minimum = 15/' $V/kinds/postgres-database.toml
show writfold kb delta --since main
show writfold kb vocab check
git commit -qam "postgres-database: pg_version from 15 (Refs reflection of the retire run)"
git switch -q main
git merge -q --no-ff tighten-pg-version -m "Review: tighten pg_version to 15 and above"
git log --oneline -3

say "after the change: old receipts keep their inputs, new checks use the new definition"
printf 'old receipt unchanged: %s\n' "$([ "$(sha256sum "$OLD" | cut -d' ' -f1)" = "$OLDSUM" ] && echo yes || echo no)"
show writfold kb gate status --run "$RUN" --repo "$DIR/kb"
show writfold kb gate run vocabulary --run "$RUN" --repo "$DIR/kb"
show writfold kb vocab check
show writfold kb stale runs
git add -A && git commit -qm "a check under the new definition"

say "drift: each input moves on its own and only its own judgment follows"
asset harbor-spare database "Harbor spare" team-harbor
sed -i 's/"lifecycle": "active"/"lifecycle": "deprecated"/' inventory/assets/harbor-spare.json
writfold kb record link owned-by harbor-spare team-harbor >/dev/null
CITES=$(writfold kb cite make --kind vocab id=kind:service | sed -n 's/^cite [^ ]* \(⟦.*⟧\)$/\1/p')
CITEF=$(writfold kb cite make --kind vocab id=kind:service#field:criticality | sed -n 's/^cite [^ ]* \(⟦.*⟧\)$/\1/p')
writfold kb checkpoint --run "$RUN" --note "Relying on $CITES and $CITEF" >/dev/null
writfold kb gate run decommission --record harbor-spare --run "$RUN" --repo "$DIR/kb" >/dev/null
git add -A && git commit -qm "harbor-spare, a pass for it, and two citations"
judge() { # what moved, in three lines
  printf '  receipt: %s\n' "$(writfold kb vocab next harbor-spare --run "$RUN" --repo "$DIR/kb" 2>&1 | sed -n 's/^ *needs: gate:decommission \(\[[a-z]*\]\).*/\1/p')"
  writfold kb stale runs 2>&1 | sed -n -e 's/^cite vocab:\([^ ]*\) \[\([a-z]*\)\].*/  cite \1 [\2]/p' -e 's/.* checked=\([0-9]*\) stale=\([0-9]*\) .*/  citations checked=\1 stale=\2/p'
  printf '  identity: %s\n' "$(writfold kb vocab check 2>&1 | sed -n 's/.* identity=\([0-9a-f]*\) .*/\1/p')"
  writfold kb plan status --run "$RUN" --repo "$DIR/kb" 2>&1 | sed -n -e 's/^step \(retire#1\/retire \[done\]\).*\( !stale\)$/  step: \1\2/p' \
    -e 's/^step \(retire#1\/retire \[done\]\).*/  step: \1/p' -e 's/^ *premise: \(HBR-7 \[[a-z]*\]\).*/  premise: \1/p'
}
say "drift, none: the baseline"
judge
say "drift, vocabulary: the description of kind service is edited"
sed -i 's/A deployed process with an API/A deployed process with a public API/' $V/kinds/service.toml
judge
git checkout -q -- .
say "drift, source record: harbor-spare is renamed"
sed -i 's/Harbor spare/Harbor spare database/' inventory/assets/harbor-spare.json
judge
git checkout -q -- .
say "drift, gate definition: the decommission gate's timeout is edited"
sed -i 's/timeout_seconds = 60/timeout_seconds = 90/' .writfold/gates/decommission.toml
judge
git checkout -q -- .
say "drift, premise: the ticket the retire step relies on is edited, and nothing else"
sed -i 's/^summary: .*/summary: retire harbor-ledger only; harbor-reports stays until the audit closes/' ktlo/*/hbr-7-*.md
judge
show writfold kb plan status --run "$RUN" --repo "$DIR/kb"
git checkout -q -- .

say "stage 3, gate premises: a gate declares the ticket its check is about (#326)"
cat > .writfold/gates/ticketed.toml <<'TOML'
schema = "writfold-gate/1"
id = "ticketed"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["sh", "-c", "grep -q harbor-ledger ktlo/*/hbr-7-*.md && test -f inventory/assets/harbor-spare.json"]
scope = ["inventory/**"]
premises = ["HBR-7"]
description = "the retirement ticket still names the ledger, and the spare is inventoried"
TOML
writfold kb checkpoint --new-run --project harbor --task "Check the ticket" --note "started" >/dev/null
RUN2=$(ls runs | grep -v "^$RUN\$" | head -1)
show writfold kb gate run ticketed --run "$RUN2" --repo "$DIR/kb"
TICKETED=$(ls runs/"$RUN2"/gates/ticketed-*.json)
sed -n '/"premises"/,/]/p' "$TICKETED"
printf 'pinned blob is the ticket file now: %s\n' \
  "$(grep -q "$(git hash-object ktlo/*/hbr-7-*.md)" "$TICKETED" && echo yes || echo no)"
TSUM=$(sha256sum "$TICKETED" | cut -d' ' -f1)
git add -A && git commit -qm "a gate that declares the ticket, and its receipt"
gjudge() { # the gate's row, its premise and why lines
  writfold kb gate status --run "$RUN2" --repo "${1:-$DIR/kb}" 2>&1 |
    awk '/^gate ticketed /{p=1; print "  " $0; next} p && /^ +(premise|why):/{print "  " $0; next} /^[^ ]/{p=0}'
  printf '  receipt unchanged: %s\n' "$([ "$(sha256sum "$TICKETED" | cut -d' ' -f1)" = "$TSUM" ] && echo yes || echo no)"
}
say "stage 3, none: the baseline"
gjudge
say "stage 3, premise set: a second premise is declared"
sed -i 's/^premises = \["HBR-7"\]/premises = ["HBR-7", "HBR-8"]/' .writfold/gates/ticketed.toml
gjudge
git checkout -q -- .
say "stage 3, record bytes: only the ticket is edited"
sed -i 's/^summary: .*/summary: retire harbor-ledger only; harbor-reports stays until the audit closes/' ktlo/*/hbr-7-*.md
gjudge
show writfold kb gate run ticketed --run "$RUN2" --repo "$DIR/kb"
gjudge
git checkout -q -- . && git clean -fdq runs
say "stage 3, gate definition: the timeout is edited"
sed -i 's/timeout_seconds = 60/timeout_seconds = 90/' .writfold/gates/ticketed.toml
gjudge
git checkout -q -- .
say "stage 3, checker input: a file in the gate's scope changes"
sed -i 's/Harbor spare/Harbor spare database/' inventory/assets/harbor-spare.json
gjudge
git checkout -q -- .
say "stage 3, subject: the same gate judged for another repository"
git init -q -b main "$DIR/other"
(cd "$DIR/other" && mkdir inventory && printf 'x\n' > inventory/x && git add -A && git commit -qm other)
gjudge "$DIR/other"

say "stage 5, adoption: a step relies on the ticket and owes the gate that declares it (#327)"
cat > .writfold/plans/ticket.toml <<'TOML'
schema = "writfold-plan/1"
name = "ticket"
description = "check the ticket, then close"
steps = ["check: ticketed premise=HBR-7", "close:"]
TOML
show writfold kb plan set ticket --run "$RUN2" --repo "$DIR/kb"
show writfold kb plan advance --run "$RUN2" --repo "$DIR/kb"
DONE2=runs/"$RUN2"/plan/done-ticket.1~check.json
DSUM=$(sha256sum "$DONE2" | cut -d' ' -f1)
RECORDED=$(git hash-object ktlo/*/hbr-7-*.md)
git add -A && git commit -qm "a step that relies on the ticket and owes its gate"
kept() { # the done event and the gate's first receipt, byte for byte
  printf 'done event unchanged: %s\n' "$([ "$(sha256sum "$DONE2" | cut -d' ' -f1)" = "$DSUM" ] && echo yes || echo no)"
  printf 'first receipt unchanged: %s\n' "$([ "$(sha256sum "$TICKETED" | cut -d' ' -f1)" = "$TSUM" ] && echo yes || echo no)"
}

say "stage 5, the ticket is edited: the step reads stale on its premise and on its gate"
sed -i 's/^summary: .*/summary: retire harbor-ledger only; harbor-reports stays until the audit closes/' ktlo/*/hbr-7-*.md
NOW=$(git hash-object ktlo/*/hbr-7-*.md | cut -c1-8)
show writfold kb plan status --run "$RUN2" --repo "$DIR/kb"
writfold kb plan status --run "$RUN2" --repo "$DIR/kb" >/dev/null 2>&1 || true
printf 'adoption files after two status reads: %s\n' "$(ls runs/"$RUN2"/plan/adoptions 2>/dev/null | wc -l)"

say "stage 5, adoption refused: another revision, a step not done, a premise not recorded, no revision named"
show writfold kb plan repin --step ticket#1/check --premise HBR-7 --revision "$(echo "$RECORDED" | cut -c1-8)" --reason "reviewed" --by owner
show writfold kb plan repin --step ticket#1/close --premise HBR-7 --revision "$NOW" --reason "reviewed" --by owner
show writfold kb plan repin --step ticket#1/check --premise HBR-8 --revision "$NOW" --reason "reviewed" --by owner
show writfold kb plan repin --step ticket#1/nope --premise HBR-7 --revision "$NOW" --reason "reviewed" --by owner
show writfold kb plan repin --step ticket#1/check --premise HBR-7 --reason "reviewed" --by owner
printf 'adoption files after the refusals: %s\n' "$(ls runs/"$RUN2"/plan/adoptions 2>/dev/null | wc -l)"

say "stage 5, the adoption: a statement beside the done event; the gate stays stale"
show writfold kb plan repin --step ticket#1/check --premise HBR-7 --revision "$NOW" \
  --reason "the edit narrows the ticket to the ledger; the step's work still stands" --by owner
ADOPTION=$(ls runs/"$RUN2"/plan/adoptions/*.json)
printf '%s\n' "$ADOPTION"
sed -n -e '/"schema"/p' -e '/"from"/p' -e '/"blob"/p' -e '/"by"/p' "$ADOPTION"
printf 'from is the revision the done event recorded: %s\n' "$(grep -q "\"from\": \"$RECORDED\"" "$ADOPTION" && echo yes || echo no)"
printf 'to is the ticket file now: %s\n' "$(grep -q "\"blob\": \"$(git hash-object ktlo/*/hbr-7-*.md)\"" "$ADOPTION" && echo yes || echo no)"
kept
show writfold kb plan status --run "$RUN2" --repo "$DIR/kb"

say "stage 5, a fresh check, separately: only gate run makes the gate current again"
show writfold kb gate run ticketed --run "$RUN2" --repo "$DIR/kb"
show writfold kb plan status --run "$RUN2" --repo "$DIR/kb"
kept
git add -A && git commit -qm "the ticket edited, its premise adopted, its gate checked again"

say "a checker that cannot run is not a pass"
cat > .writfold/gates/external.toml <<'TOML'
schema = "writfold-gate/1"
id = "external"
version = 1
class = "mechanical"
timeout_seconds = 10
argv = ["writfold-no-such-validator", "--graph", "inventory"]
scope = ["inventory/**"]
description = "a validator that is not installed here"
TOML
show writfold kb gate run external --run "$RUN" --repo "$DIR/kb"
rm .writfold/gates/external.toml
rm runs/"$RUN"/gates/external-*.json

say "stage 7, the standards fixture: each case's native verdict as #329 expects it, differences kept"
FIX=$HERE/../../../fixtures/vocabulary-interop
field() { sed -n -e '/^\[export\]/q' -e "s/^$1 = \"\\(.*\\)\"\$/\\1/p" "$2"; }
interop() { # CASE_DIR: build its KB as scripts/vocabulary-interop does, run the native side
  c=$1; n=$(basename "$c"); kb="$DIR/interop/$n"
  mkdir -p "$kb/inventory/assets" "$kb/inventory/relationships"
  if [ "$(field vocabulary "$c/case.toml")" != none ]; then
    mkdir -p "$kb/.writfold" && cp -R "$FIX/base/vocabulary" "$kb/.writfold/vocabulary"
  fi
  if [ -d "$c/kb" ]; then cp -R "$c/kb/." "$kb/"; fi
  (cd "$kb" && git init -q -b main && git add -A && git commit -q --allow-empty -m case)
  if [ -f "$c/native.sh" ]; then
    code=0; (cd "$kb" && sh "$c/native.sh") >/dev/null 2>&1 || code=$?
    case $code in 0) got=admitted ;; 3) got=refused ;; *) got=unknown ;; esac
  else
    got=$( (cd "$kb" && writfold kb vocab check 2>&1) | sed -n 's/.* vocabulary=\([a-z]*\).*/\1/p' | tail -1)
    got=${got:-unknown} # no vocabulary= word is no verdict, as the fixture reads it
  fi
  want=$(field native "$c/case.toml")
  printf '%-34s native %-9s expected %-9s %s  shacl expected %-11s pair %s\n' "$n" "$got" "$want" \
    "$([ "$got" = "$want" ] && echo met || echo UNMET)" "$(field shacl "$c/case.toml")" "$(field pair "$c/case.toml")"
}
for c in "$FIX"/cases/*/; do
  case $(field shacl "$c/case.toml") in engine-error | malformed-report) continue ;; esac
  interop "${c%/}"
done > "$DIR/interop.txt"
cat "$DIR/interop.txt"
printf 'cases replayed: %s, native verdicts as expected: %s, kept divergences: %s\n' \
  "$(wc -l < "$DIR/interop.txt" | tr -d ' ')" "$(grep -c ' met ' "$DIR/interop.txt")" "$(grep -c 'pair diverge' "$DIR/interop.txt")"

say "replay: the same judgments from a rebuilt index, a fresh clone and an earlier commit"
judged_now() { # judgments, pins and their witnesses (paths, revisions), both runs; each
  # verb's exit is ignored (a misfit exits 2) so that every one of them is compared
  writfold kb vocab check 2>&1 || true
  writfold kb find --where 'is:database' 2>&1 || true
  writfold kb vocab next harbor-spare --run "$RUN" --repo "$PWD" 2>&1 || true
  writfold kb stale runs 2>&1 || true
  writfold kb gate status --run "$RUN" --repo "$PWD" 2>&1 || true
  writfold kb plan status --run "$RUN" --repo "$PWD" 2>&1 || true
  writfold kb plan status --gates --run "$RUN2" --repo "$PWD" 2>&1 || true
}
judged_now | norm > "$DIR/judged-now.txt"
rm -f "$DIR"/kb/.git/writfold/kb-index-*.sqlite
judged_now | norm > "$DIR/judged-rebuilt.txt"
printf 'rebuilt index, same judgments: %s\n' "$(cmp -s "$DIR/judged-now.txt" "$DIR/judged-rebuilt.txt" && echo yes || echo no)"
show writfold kb index verify
git clone -q "$DIR/kb" "$DIR/clone"
(cd "$DIR/clone" && judged_now | norm > "$DIR/judged-clone.txt")
printf 'fresh clone, same judgments: %s\n' "$(cmp -s "$DIR/judged-now.txt" "$DIR/judged-clone.txt" && echo yes || echo no)"
(cd "$DIR/clone" && git checkout -q "$GOOD" && rm -f .git/writfold/kb-index-*.sqlite &&
  judged_good | norm > "$DIR/judged-replay-good.txt")
printf 'clone at the conforming commit, the judgments recorded then: %s\n' \
  "$(cmp -s "$DIR/judged-good.txt" "$DIR/judged-replay-good.txt" && echo yes || echo no)"
printf 'and they are not today'"'"'s: %s\n' \
  "$(head -1 "$DIR/judged-good.txt" | cmp -s - "$DIR/judged-now.txt" && echo same || echo different)"
sed -n 's/.* \(vocabulary=[a-z]*\) .*/then: \1/p' "$DIR/judged-good.txt"
sed -n 's/.* \(vocabulary=[a-z]*\) .*/now:  \1/p' "$DIR/judged-now.txt" | head -1
printf 'the adoption and its pins in the clone: %s\n' \
  "$(grep -c 'premise: HBR-7 \[adopted\]' "$DIR/judged-clone.txt")"

say "stage 9, setup: a reviewer, its skills and tools, and a plan whose step owes its report, a gate and the ticket"
AGENT=$HERE/../../../fixtures/kb/agent-review
cp -R "$AGENT/.writfold/." .writfold/
cat > .writfold/gates/ticket-named.toml <<'TOML'
schema = "writfold-gate/1"
id = "ticket-named"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["sh", "-c", "grep -q harbor-ledger ktlo/*/hbr-7-*.md"]
scope = ["ktlo/**"]
description = "the retirement ticket still names the ledger"
TOML
cat > .writfold/plans/claims-review.toml <<'TOML'
schema = "writfold-plan/1"
name = "claims-review"
description = "a worker reviews the retirement; its report is bound to the invocation"
steps = ["review: deliver:claims-report ticket-named premise=HBR-7"]
TOML
show writfold kb lint
git add -A && git commit -qm "a reviewer, its skills and tools, and the claims-review plan"
writfold kb checkpoint --new-run --project harbor --task "Review the retirement" --note "started" >/dev/null
RUN3=$(ls runs | pick -v -e "^$RUN\$" -e "^$RUN2\$" | head -1)
show writfold kb plan set claims-review --run "$RUN3" --repo "$DIR/kb"
show writfold kb agent inspect reviewer

say "stage 9, the worker: prepared, run, reported, checked, read, gated"
printf 'Review the retirement of harbor-ledger: "nothing in service depends on it".\n' > "$DIR/task.md"
show writfold kb agent prepare reviewer --input "$DIR/task.md" --out "$DIR/pkg" --by harness --run "$RUN3" --repo "$DIR/kb"
INV=$(ls runs/"$RUN3"/invocations | sed -n 's/\.json$//p' | head -1)
sh "$AGENT/worker.sh" "$DIR/pkg" "$DIR/report.md"
cat "$DIR/report.md"
show writfold kb deliver prepare --mode claims-report --from "$DIR/report.md" --invocation "$INV" --run "$RUN3"
CAND=$(ls runs/"$RUN3"/deliveries | head -1)
show writfold kb deliver check "$CAND" --run "$RUN3"
show writfold kb deliver attest "$CAND" --check report.read --statement "read against the diff" --by owner
show writfold kb gate run ticket-named --run "$RUN3" --repo "$DIR/kb"
git add -A && git commit -qm "the worker's run, its report, its checks and the gate"
STEP3="step:$RUN3:claims-review#1/review"
INVN="invocation:runs/$RUN3/invocations/$INV.json"
CANDN="candidate:runs/$RUN3/deliveries/$CAND"
RECN="receipt:$(ls runs/"$RUN3"/gates/ticket-named-*.json)"
view() { writfold kb agent view --run "$RUN3" --repo "${R:-$DIR/kb}" "$@" 2>&1 || true; }
ask() { view --from "$@"; }

say "stage 9, the trace: profile, skill, tool, plan, step, gate and delivery, invocation, candidate, receipt"
for q in "agent:kb:reviewer includes" "skill:kb:verify-claims requires" "skill:kb:verify-claims names-plan" \
  "template-step:kb:claims-review/review owes" "$STEP3 instance-of" "$STEP3 owes" "$INVN prepared-for" \
  "$INVN at-step" "$CANDN reports" "$STEP3 stands-on"; do
  set -- $q
  ask "$1" --rel "$2" | pick -v '^# note'
done
view | pick -e "^node $STEP3 " -e "^edge .* checks $CANDN " -e "^edge .* states $CANDN "

say "stage 9, the same snapshot: agent inspect, plan status and gate status say what the view copied"
CLOSURE=$(writfold kb agent inspect reviewer 2>&1 | sed -n 's/^# closure=//p')
printf 'closure as agent inspect: %s\n' "$(view | grep -q "^node agent:kb:reviewer .* digest=$CLOSURE " && echo yes || echo no)"
show writfold kb plan status --gates --run "$RUN3" --repo "$DIR/kb"
show writfold kb gate status --run "$RUN3" --repo "$DIR/kb"
view | pick "^node $STEP3 "

say "stage 9, adverse: a grant with no observed call"
ask agent:kb:reviewer --rel grants --to tool:kb:git.diff | pick -v '^# note'
ask "$INVN" --rel called --to tool:kb:git.diff | pick -v '^# note'

say "stage 9, adverse: a reported call with no independent evidence"
git clone -q "$DIR/kb" "$DIR/adverse" && cd "$DIR/adverse"
writfold kb agent prepare reviewer --input "$DIR/task.md" --out "$DIR/pkg2" --by harness --run "$RUN3" --repo "$PWD" >/dev/null 2>&1
INV2=$(ls runs/"$RUN3"/invocations | sed -n 's/\.json$//p' | pick -v "^$INV\$" | head -1)
printf 'Reviewed. I ran git.diff and repo.read; nothing depends on harbor-ledger.\n' > "$DIR/report2.md"
writfold kb deliver prepare --mode claims-report --from "$DIR/report2.md" --invocation "$INV2" --run "$RUN3" >/dev/null 2>&1
CAND2=$(ls runs/"$RUN3"/deliveries | pick -v "^$CAND\$" | head -1)
R=$PWD
ask "candidate:runs/$RUN3/deliveries/$CAND2" --rel reports | pick -v '^# note'
ask "invocation:runs/$RUN3/invocations/$INV2.json" --rel called --to tool:kb:git.diff | pick -v '^# note'
ask "$STEP3" --rel stands-on --to "candidate:runs/$RUN3/deliveries/$CAND2" | pick -v '^# note'
writfold kb plan status --gates --run "$RUN3" --repo "$PWD" 2>&1 | pick -e '^step' -e 'deliver:claims-report'
unset R; cd "$DIR/kb" && rm -rf "$DIR/adverse" "$DIR/pkg2"

say "stage 9, adverse: a receipt about another subject"
R=$DIR/other
ask "$STEP3" --rel stands-on --to "$RECN" | pick -v '^# note'
writfold kb gate status --run "$RUN3" --repo "$DIR/other" 2>&1 | pick '^gate ticket-named'
unset R

say "stage 9, adverse: a stale definition, the skill edited after prepare"
sed -i 's/List each claim/List every claim/' .writfold/skills/verify-claims.toml
view | pick -e "^node skill:kb:verify-claims " -e "^edge $INVN used skill:kb:verify-claims " | sed 's/ @.*//'
NOWREV=$(view | sed -n 's/^node skill:kb:verify-claims .* revision=\([^ ]*\).*/\1/p')
printf 'the invocation used the skill as it is now: %s\n' \
  "$(view | grep -q "^edge $INVN used skill:kb:verify-claims .* revision=$NOWREV " && echo yes || echo no)"
writfold kb plan status --gates --run "$RUN3" --repo "$DIR/kb" 2>&1 | pick -e '^step' -e 'item: invocation.bound'
git checkout -q -- .

say "stage 9, adverse: a missing tool and a tool defined twice"
mv .writfold/tools/git.diff.toml "$DIR/git.diff.toml"
ask agent:kb:reviewer --rel grants --to tool:kb:git.diff | pick -v '^# note'
writfold kb agent inspect reviewer 2>&1 | pick '^# refused'
mv "$DIR/git.diff.toml" .writfold/tools/git.diff.toml
mkdir -p "$DIR/other/.writfold/tools" && cp .writfold/tools/repo.read.toml "$DIR/other/.writfold/tools/"
R=$DIR/other
ask agent:kb:reviewer --rel grants --to tool:kb:repo.read | pick -v '^# note'
writfold kb agent inspect reviewer --repo "$DIR/other" 2>&1 | pick '^# refused'
unset R; rm -rf "$DIR/other/.writfold"

say "stage 9, adverse: an incomplete root, a run that is not there and a repository that is not there"
writfold kb agent view --run run-nope --repo "$DIR/kb" --from run:run-nope --rel reflection 2>&1 | pick -v '^# note'
writfold kb agent view --run "$RUN3" --repo "$DIR/no-such-repo" --from agent:kb:reviewer --rel needs 2>&1 | pick -v '^# note'
ask agent:kb:reviewer --rel needs | pick -v '^# note'

say "stage 9, done: the step pins the ticket, the run holds a reflection"
show writfold kb plan advance --run "$RUN3" --repo "$DIR/kb"
show writfold kb checkpoint --run "$RUN3" --note "reflection: the reviewer's report was read against the diff; whether it followed its skill is not shown here"
git add -A && git commit -qm "the review step done and its reflection"
ask "$STEP3" --rel premise | pick -v '^# note'
ask "run:$RUN3" --rel reflection | pick -v '^# note'

say "stage 9, adverse: a stale premise, the ticket edited after the step"
sed -i 's/^summary: .*/summary: retire harbor-ledger; harbor-reports waits for the claims review/' ktlo/*/hbr-7-*.md
PREV=$(view | sed -n 's/^node record:HBR-7 .* revision=\([^ ]*\).*/\1/p')
printf 'the step pinned the ticket as it is now: %s\n' \
  "$(view | grep -q "^edge $STEP3 premise record:HBR-7 .* revision=$PREV " && echo yes || echo no)"
writfold kb plan status --run "$RUN3" --repo "$DIR/kb" 2>&1 | pick 'premise: HBR-7'
git checkout -q -- .

say "stage 9, replay: the same view from a rebuilt index and a fresh clone"
view --json > "$DIR/view-now.json"
rm -f "$DIR"/kb/.git/writfold/kb-index-*.sqlite
view --json > "$DIR/view-rebuilt.json"
printf 'rebuilt index, same view: %s\n' "$(cmp -s "$DIR/view-now.json" "$DIR/view-rebuilt.json" && echo yes || echo no)"
git clone -q "$DIR/kb" "$DIR/clone9"
(cd "$DIR/clone9" && R=$PWD && view --json > "$DIR/view-clone.json")
printf 'fresh clone, same view: %s\n' "$(cmp -s "$DIR/view-now.json" "$DIR/view-clone.json" && echo yes || echo no)"

say "stage 9, what this does not show"
printf '%s\n' \
  "exercised: a reviewer profile, its skills, tools and plan; a fake worker (worker.sh) prepared, run," \
  "  reported, checked and read; the trace through the execution view (agent view) from profile to" \
  "  reflection; its answers beside agent inspect, plan status and gate status; the adverse rows" \
  "not exercised: whether the worker called any tool (no call is read: called is never no), a tool" \
  "  contract or a payload that fails one (#146). The worker is a shell script: this shows the" \
  "  plumbing, never whether a model followed a skill. The reflection is retained text; its quality" \
  "  is not verified, and nothing here shows that anything was learned. The SHACL side of the" \
  "  fixture is replayed by scripts/vocabulary-interop, not by this recipe."
