# From a searchable ADR to a cited answer, offline

Manual experiment for [#424](../../rfcs/2026-12-14-adr-adoption.md). Use a
fresh Bash session with Git, jq, GNU sed and the indicated release binary.
Run one block at a time, **not** as an import script. All people, sources
and reviews here are fictional. No network, external checker or gate is
needed. Stop on unexpected output. Keep the two disposable repositories
separate from your own KB.

## A miss and a pin

```bash
wf=$HOME/.cache/writfold-release/700301580e20/writfold-x86_64-linux-musl
"$wf" --version                         # writfold 0.6.0-dev.75
kb() { "$wf" kb "$@"; }
unset WRITFOLD_KB WRITFOLD_SESSION WRITFOLD_KB_REPOS WRITFOLD_GIT
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_ALLOW_PROTOCOL=file
export GIT_AUTHOR_NAME=rehearsal GIT_AUTHOR_EMAIL=rehearsal@example.invalid
export GIT_COMMITTER_NAME=$GIT_AUTHOR_NAME GIT_COMMITTER_EMAIL=$GIT_AUTHOR_EMAIL
lab=$(mktemp -d)
git init -q -b main "$lab/ledger"
cd "$lab/ledger" || exit
# Just a label for the token, never contacted.
git remote add origin https://example.invalid/ledger.git
map_here() {
  mkdir -p .git/writfold
  printf 'ledger %s ref=HEAD\n' "$PWD" >.git/writfold/repos
}
map_here
kb init
mkdir -p docs/adr
adr=docs/adr/001-frost.md
cat >"$adr" <<'ADR'
# 001 Frost ledger
Status: proposed
Keep the frost ledger on paper because the orchard loses power at night.
Colour: blue
ADR
git add docs inventory && git commit -qm 'Seed fictional ADR (Refs #424)'
rev=$(git rev-parse HEAD)
kb find 'frost ledger'                  # doc, not a decision
kb why 'frost ledger'                   # exit 2: no-accepted-decision
pin=$(kb cite make ledger "$adr" 3-3 --json | jq -er '.rows[0].text')
printf '%s\n' "$pin"
```

Compare `rev=` with `$rev`, `blob=` with `git rev-parse "$rev:$adr"`,
and `L=3-3` with the rationale in `git show "$rev:$adr"`. This is a
`kind=code` citation of a Markdown line, not a pin of a decision's state.
The local [repository map](../validation.md) selects this clone's committed
`HEAD` for comparison, not uncommitted edits or a remote branch.

## A hand-prepared preview

Type the mapping as data. Here the reviewer chooses `adr-001` and lists
`Colour` as unsupported; neither is inferred. Only the Git hex ID below
is substituted. Do not interpolate untrusted prose or execute a displayed
`call:`. Stop before proposing if identity or status is unclear.

```bash
mkdir -p .writfold/catalogs
cat >.writfold/catalogs/adr.toml <<'TOML'
schema = "writfold-asset-catalog/1"
input = ".writfold/adr.json"
[fields]
id = "/id"
name = "/name"
locator = "/source"
notes = "/notes"
TOML
cat >.writfold/adr.json <<JSON
{"id":"adr-001","name":"Frost ledger","source":"ledger@$rev:docs/adr/001-frost.md","notes":"Power fails at night. Source status: proposed. Unmapped: Colour."}
JSON
git add .writfold && git commit -qm 'Prepare preview input (Refs #424)'
kb catalog diff adr >"$lab/first.patch"
kb catalog diff adr >"$lab/second.patch"
test -s "$lab/first.patch" && cmp "$lab/first.patch" "$lab/second.patch"
cat "$lab/first.patch"
git status --short                      # empty; do not apply the asset patch
```

## Reject one mapping, review another

```bash
offer() {
  kb propose decision --local --title "$1" --target-source "$adr" \
    --change 'Keep a paper log.' --why 'The orchard loses power at night.' \
    --evidence "$pin"
}
only_id() { kb proposals --json | jq -er '.rows | select(length == 1) | .[0].id'; }
offer 'Frost ledger'
first=$(only_id)
kb proposals show "$first"
```

Reject the vague title, then check the more specific one twice using the
**same** token. The second call reports `the same call is already proposed`.

```bash
kb proposals drop "$first"
kb proposals                            # no pending proposals
offer 'Frost ledger on paper'
offer 'Frost ledger on paper'
second=$(only_id)
kb proposals show "$second"
```

Check the title, rationale, path and token against the original. Only if
satisfied, accept this **queue entry**. It should write one draft, not an
accepted decision. Its dated ID differs from the catalog ID.

```bash
kb proposals accept "$second"
file=$(printf '%s' proposals/decision/*/proposal.md)
id=$(sed -n 's/^id: //p' "$file")
kb why 'frost ledger'                   # still exit 2
kb status "$id" --set proposed          # exit 3: not ready for review
```

## Separate, simulated decision review

The following material is new review input, **not** extracted from the ADR.
The table states a future check, not a result. No check runs here.

```bash
sed -i '/^## Research$/a\Nightly power cuts interrupt electronic logging.
/^## Alternatives considered$/a\- Use a battery-backed sensor.\n- Wait until morning to record readings.
/^## Acceptance gates$/a\| id | when | claim | check | by |\n|---|---|---|---|---|\n| log | applied | A blank page is available | Inspect the desk | rehearsal-reviewer |' "$file"
kb status "$id" --set proposed
cat "$file"
```

Stop and review. To simulate a positive review **only in this fictional
repository**, issue this transition explicitly. The actor is a test label,
not evidence of human approval. The original ADR still says `proposed`.

```bash
kb status "$id" --set accepted --by rehearsal-reviewer
git add proposals && git commit -qm 'Record synthetic review (Refs #424)'
```

## Cold read and movement

```bash
git clone -q --no-local "$PWD" "$lab/reader"
cd "$lab/reader" || exit
map_here
unset file rev adr pin                  # do not carry the writer's pin across
kb why 'frost ledger'                   # accepted, citation unchecked
kb repos                                # local map, target ref=HEAD
kb stale                                # one fresh Git citation
kb why 'frost ledger'                   # cite: ...:3-3 [fresh]
file=$(kb why 'frost ledger' --json | jq -er '.rows[0].more[] | select(.label=="cite") | .path')
grep -F '⟦cite kind=code' "$file"        # full original pin, not the KB trailer
rev=$(sed -nE 's/^⟦cite kind=code repo=ledger rev=([0-9a-f]{40}) .*/\1/p' "$file")
adr=docs/adr/001-frost.md               # path= in this example
git show "$rev:$adr"
```

The answer is `The orchard loses power at night.` The commit is in the
record at the `cite:` location, not in the locator printed by `why`.
`stale --cached` can check Git without updating the cache for `why`; use
plain `stale` in this synthetic KB with no checker declarations.

```bash
git mv "$adr" docs/adr/001-log.md && git commit -qm 'Simulate move (Refs #424)'
kb stale                                # exit 2: moved → docs/adr/001-log.md:3-3
kb why 'frost ledger'                   # accepted, cite marked moved
git rm -q docs/adr/001-log.md && git commit -qm 'Simulate loss (Refs #424)'
kb stale                                # exit 2: gone
kb why 'frost ledger'                   # accepted, cite marked gone
git diff --exit-code HEAD~2 HEAD -- proposals
printf 'Disposable repositories and patches: %s\n' "$lab"
```

Only the reader's source changed. The decision was neither rewritten nor
re-created. This checks an existing citation, **not** a second mapping run;
the catalog still describes the manually supplied JSON. Missing local
history can yield `unverifiable` instead of `gone`. Discard the temporary
directory after inspection.
