# The journey: knowledge, plan, improvement

> **Status:** built in v0.6.0-dev.50; the step-premise stage since v0.6.0-dev.53; the gate-premise stage (section 6b) since v0.6.0-dev.57; adoption (section 6c), the standards fixture's native side (section 6d), the plan judgments in the replay and the closing list of what is not exercised since v0.6.0-dev.58. The recipe [`recipes/ontology-journey.sh`](recipes/ontology-journey.sh) runs the whole journey on a `writfold` binary and `apps/writfold/tests/kb_ontology_journey_recipe.rs` replays it in the test suite on the binary it builds ([#286](https://github.com/writfold-dev/writfold/issues/286), part of [#280](https://github.com/writfold-dev/writfold/issues/280)). A plan step's premise, pinned when the step is done ([#257](https://github.com/writfold-dev/writfold/issues/257), built in v0.6.0-dev.52), is replayed since [#335](https://github.com/writfold-dev/writfold/issues/335). Premises on a gate ([#326](https://github.com/writfold-dev/writfold/issues/326)) are replayed since v0.6.0-dev.57, and adopting a moved premise on the record ([#327](https://github.com/writfold-dev/writfold/issues/327)) and the cases of the [standards fixture](../../fixtures/vocabulary-interop/README.md) ([#329](https://github.com/writfold-dev/writfold/issues/329)) since v0.6.0-dev.58 ([stage map](#the-journey-rfcs-stages)). Stage 9, a fake worker traced through the execution view with its adverse rows (section 8), since v0.6.0-dev.68 ([#358](https://github.com/writfold-dev/writfold/issues/358)); its output is from a debug build of the v0.6.0-dev.68 branch. **Not built:** tool contracts and a payload that fails one ([#146](https://github.com/writfold-dev/writfold/issues/146)); the recipe ends by saying what it does not show. The output of sections 6c and 6d and of the replay is from a debug build of the v0.6.0-dev.58 branch; the v0.6.0-dev.58 release binary (`writfold-x86_64-linux-musl`, SHA-256 `44a6cd21…dd34956`) replayed the whole recipe after the tag and printed the same lines, apart from run ids, times and digests. The output of the premise stage (section 3 and the premise row of section 6) is from the v0.6.0-dev.52 release binary (`writfold-x86_64-linux-musl`, SHA-256 `26a6e7ae…2eb091`); the rest is from the v0.6.0-dev.49 binary built on the branch before dev.50's tag. Run ids, times and digests are those of one run, and a `…` stands for text left out.

[The ontology ladder](ontology-ladder.md) shows each verb on its own. This page uses them together, once, on one estate: declare words, write records that fit and records that do not, plan a retirement, let gates judge it, write down what the run learned, change a constraint through review, and check that the judgments hold when the index is rebuilt and the repository is cloned. Writfold keeps the words, the records and the evidence in Git text. Nothing here learns by itself: a person or an agent reads a reflection and edits a file, and a reviewer reads the diff.

## What each stage uses

| Stage | The native definition or record | Written by |
|---|---|---|
| Words | `.writfold/vocabulary/kinds/*.toml` (`writfold-asset-kind/1`), `relations/*.toml` (`writfold-relation/1`), `lifecycles/*.toml` (`writfold-lifecycle/1`); the vocabulary is plain structural TOML, the language [selected](../rfcs/2026-12-01-vocabulary-expressiveness.md) for it | you, reviewed in Git |
| Knowledge | `inventory/assets/*.json` and `inventory/relationships/*.json` | `record asset`, `record link`, `status --set`, or by hand |
| Judgment of knowledge | `kb vocab check`, `kb find --where … [--expect]`, `kb context`; derived from the two rows above, never stored | the binary |
| Plan | `.writfold/plans/retire.toml` (`writfold-plan/1`); a run `runs/RUN/` with `plan/splice-*.json` and `plan/done-*.json` | `checkpoint --new-run`, `plan set`, `plan advance` |
| Premise | `premise=HBR-7` on the `retire` step; the ticket `ktlo/2026/hbr-7-*.md`; its blob ID in the step's done event under `premises` | `record ticket`; the pin by `plan advance` |
| Gate | `.writfold/gates/*.toml` (`writfold-gate/1`): `vocabulary` and `decommission` run a command, `reflected` judges the run's records, `ticketed` declares `premises = ["HBR-7"]` (section 6b) | you |
| Evidence | receipts `runs/RUN/gates/*.json` (`writfold-gate-receipt/1`), and `writfold_change` on a record that crossed a gated edge | `gate run`, `status --set` |
| Reliance on a declaration | a `kind=vocab` citation token in a checkpoint entry | `cite make --kind vocab` |
| Reflection | checkpoint entries `reflection:` and `no proposal:` in `runs/RUN/checkpoint.md`, judged by the `run.reflected` check | you or an agent, with `checkpoint` |
| Improvement | a Git change to a vocabulary file, on a branch, merged after its diff is read | you, in Git |

The tool in this journey is `writfold kb` and nothing else; a gate runs a command and records how it exited. No skill ran. The bundled [`writfold:evaluate`](skills.md) skill writes the same kind of reflection entries, and what a declaration or a receipt shows is only that the entry or the command exists, never that a tool was used well or a skill was followed.

The vocabulary has `workload` (needs an owner and a lifecycle), `service` and `database` below it, `postgres-database` below `database` with a required integer `pg_version` from 12 to 17, and `org/team`; `owned-by` takes `each_from = "one"`; the lifecycle `workload` goes `planned`, `active`, `deprecated`, `retired`, with `deprecated -> retired` needing `gate:decommission` and `active -> retired` allowed only on the record. The files are in the recipe.

## The journey RFC's stages

| Stage ([RFC](../rfcs/2026-12-02-knowledge-journey-completion.md#design-and-exercised-sequence)) | Where | Since |
|---|---|---|
| 1. Declarations; valid, invalid and unread-scope records | sections 1 and 2 | v0.6.0-dev.50 |
| 2. A step premise pinned at completion, then only the premise moved | sections 3 and 6 | v0.6.0-dev.53 |
| 3. Gate premises, each binding moved on its own | section 6b | v0.6.0-dev.57 |
| 4. Retirement with no receipt, a failed one, one for another service and a stale one; a current pass; an on-record exception | section 4 | v0.6.0-dev.50 |
| 5. Adoption: bytes kept, exact revisions named, the stale gate stale until checked again | section 6c | v0.6.0-dev.58 |
| 6. A reflection and a reviewed Git change | section 5 | v0.6.0-dev.50 |
| 7. The standards fixture's cases, differences kept | section 6d | v0.6.0-dev.58 |
| 8. A rebuilt index and a fresh clone, judgments, pins and witnesses compared | section 7 | v0.6.0-dev.50; plan judgments since v0.6.0-dev.58 |
| 9. The execution view: a worker traced from profile to reflection, the adverse rows | section 8 (the failing-payload row waits for [#146](https://github.com/writfold-dev/writfold/issues/146)) | v0.6.0-dev.68 |

## 1. Valid, invalid and incomplete knowledge

### A worksheet from the declarations

Start with the files in the [recipe's setup](recipes/ontology-journey.sh), before writing any records. This is **not** the smaller `init --example vocabulary` vocabulary. The worksheet uses existing reads; the authoring examples below need a binary with [`record asset --field`](../rfcs/2026-12-14-typed-asset-fields.md) (#419, exercised by `kb_ontology_journey_recipe` for dev.79), not the older releases whose output is quoted here. The recipe also uses Python 3's standard library to read JSON.

```sh
writfold kb vocab --json
writfold kb lint
writfold kb cite make --kind vocab id=kind:postgres-database#field:pg_version
```

1. Read the envelope's **`vocabulary`** ([`writfold-vocabulary/1`](../writfold/vocabulary-grammar.md#the-normal-form)), not `rows`, which include record counts. No document? Show the trailer's `no-vocabulary` and stop. Unless `whole` is true, show `unread[]` and stop (even an empty list does not rule out a directory that could not be listed).
2. Find exactly one `kinds[]` entry by **`name`**, not the first matching `short`. Use a qualified name like `org/team` for a namespaced kind. Check the source at `at` and read the diagnostics: `whole` says the files read, not that the declarations make sense. Stop on errors, `chain` other than `whole` (`cycle` or `unread`), or a named lifecycle without one matching `lifecycles[].name`.
3. Group `required[]` and `fields[]` by `key`. Keep **every** `from`, `type`, `minimum`, `maximum` and `enum`. A requirement asks for presence; a field constrains a value if supplied. Use the [ordinary inputs](vocabulary.md#writing-a-declared-asset-field) or generated values for built-ins. For an extra key prompt once with `--field KEY:TYPE=` using the common field type, even if inherited. The value must satisfy **all** bounds and enums, not just the nearest ancestor's. Mark an unknown type, incompatible constraints, an unsupported shape or a required key with no supported input **unsupported** and stop. Do not guess a type from `required`.

For Harbor the read gives (dev.76, before any asset exists):

```text
identity: 0176e565fa89f5f298d61c7f76d2ebc1f1ad3df4dccd325cd16340946cc5cc80
name: postgres-database   at: .writfold/vocabulary/kinds/postgres-database.toml:2
def: 1f4c13a7d219a7ad     ancestors: [database, workload]   chain: whole
```

| From | Prompt | Answer for this asset |
|---|---|---|
| `workload` | `owner` required; built-in | `--owner team-harbor` |
| `postgres-database` | `pg_version` required; `integer`, minimum 12, maximum 17, `enum: null` | `--field pg_version:integer=15` |
| `workload` | lifecycle `workload`, first state `planned` | `--lifecycle active` explicitly |

The field citation's `def` is **`1383d95122d0d491`**, not the whole kind's `def`. The recipe compares the document and that field pin before and after the records, not the citation's `seen` time. This worksheet is advice, not a schema, a write prerequisite or a pin on the write. Never evaluate it as shell code. The writer reads the declarations in its own session; the worksheet can go stale.

### Write the ledger

Start with fresh IDs. **To try the refusals, pause after creating the team.** Run the ledger command below four times, replacing its `--field` line as shown. Keep the same fresh `harbor-ledger` ID. Each attempt should exit 3 and leave no `inventory/assets/harbor-ledger.json`. The recipe checks both before trying the next one.

| Replacement | Why refused |
|---|---|
| `--field pg_version:string=15` | text, not an integer |
| `--field pg_version:integer=18` | above 17 |
| `--field pg_version:integer=18 --field pg_version:integer=15` | repeated key; the second value cannot replace the first |
| `--field pg_version:integer=15 --field owner:string=other` (also omit `--owner team-harbor`) | protected key, even without `--owner` |

Here is the successful sequence, with the original field argument:

```sh
writfold kb vocab --json
writfold kb record asset team-harbor --kind org/team --name 'Harbor team'
writfold kb record asset harbor-ledger --kind postgres-database \
  --name 'Harbor ledger' --owner team-harbor --lifecycle active \
  --field pg_version:integer=15
writfold kb record link owned-by harbor-ledger team-harbor
writfold kb vocab check
```

Look for **`"pg_version": 15`** at the top level of the new asset, not `"15"`. Run `kb vocab check` between the ledger and link writes to see the difference between the `owner` key and an `owned-by` relationship: `harbor-ledger has none` (exit 2). Only after `record link` does this three-record KB conform (exit 0). Creating an asset neither certifies the inventory nor passes a gate.

### Read the estate

The recipe adds the service, another Postgres database (version 14), a plain database and the remaining links. An estate that fits:

```text
$ writfold kb vocab check
# coverage=complete records=10/10 shown=0 omitted=0 vocabulary=conforms judged=10 fits=10 misfit=0 untyped=0 free=0 identity=0176e565fa89 kb=none index=fresh cursor=none q=343ca7b2744f
```

**Invalid.** A write is refused when it names a kind nobody declared. Separately, the recipe edits two files **by hand** to test the reader, not the writer. A value of the wrong type or out of range is flagged with the line of the declaration it breaks:

```text
$ writfold kb record asset harbor-queue --kind queue --name "Harbor queue"
writfold kb: refused: kind "queue" is not declared (database, org/team, postgres-database, service, workload); add .writfold/vocabulary/kinds/queue.toml or use a declared kind
$ writfold kb vocab check
asset harbor-ledger [active] Harbor ledger @inventory/assets/harbor-ledger.json:6 !vocab=misfit
  vocab: field "pg_version" of kind postgres-database takes an integer from 12 to 17, and this asset has "15" @.writfold/vocabulary/kinds/postgres-database.toml:7
asset harbor-reports [active] Harbor reports @inventory/assets/harbor-reports.json:6 !vocab=misfit
  vocab: field "pg_version" of kind postgres-database takes an integer from 12 to 17, and this asset has 18 @.writfold/vocabulary/kinds/postgres-database.toml:7
# coverage=complete records=10/10 shown=2 … vocabulary=misfit judged=10 fits=8 misfit=2 …
```

**Incomplete.** A subkind inherits what its parents require, and a count is a requirement too. A missing required field (including `owner`) is refused at the write. The asset must exist before its `owned-by` link can be written, so the missing link is flagged until it exists, and a second distinct owner is refused:

```text
$ writfold kb record asset harbor-orders --kind postgres-database --name "Harbor orders" --owner team-harbor
writfold kb: refused: kind postgres-database requires pg_version, and this asset has none (.writfold/vocabulary/kinds/postgres-database.toml:2)
$ writfold kb vocab check
asset harbor-orders [active] Harbor orders @inventory/assets/harbor-orders.json:6 !vocab=misfit
  vocab: owned-by takes one per postgres-database; harbor-orders has none @.writfold/vocabulary/relations/owned-by.toml:6
$ writfold kb record link owned-by harbor-api team-dock
writfold kb: refused: owned-by takes one per service; harbor-api already has team-harbor, so linking team-dock would make 2 (.writfold/vocabulary/relations/owned-by.toml:6)
```

**Conforming data, incomplete scope.** One relationship file that does not parse leaves every asset whose count it might change `untyped`, the verdict `unknown`, and the guardrail `expect=unknown`. The records that did read fit, and that is not admission:

```text
$ writfold kb vocab check
asset harbor-api [planned] Harbor API @inventory/assets/harbor-api.json:6 !vocab=untyped
  vocab: owned-by takes one per service; harbor-api cannot be told: a relationship file did not read or an end does not resolve @.writfold/vocabulary/relations/owned-by.toml:6
…
# coverage=partial records=9/10 shown=4 … vocabulary=unknown judged=10 fits=5 misfit=0 untyped=5 free=0 … unreadable=1 …
$ writfold kb find --where 'is:workload !out:owned-by' --expect none
# note: 1 records could not be decided (a value or a declaration did not read); none is not told
# coverage=partial records=9/10 … answer=unknown reason=undecided matched=0 undecided=1 expect=unknown unreadable=1 …
```

The recipe tests, in the same sections, that `vocabulary=conforms` and `expect=holds` are absent. This is the case the kernel's scope judgment exists for: a structural check of the graph that was supplied says nothing about the graph that was asked about.

## 2. What is written and what is derived

A record file holds only what someone wrote. Membership of a broader kind is derived from the declarations, and every row says which one:

```text
$ writfold kb find --where 'is:database'
asset harbor-cache [active] Harbor cache @inventory/assets/harbor-cache.json:6
  via: kind database @.writfold/vocabulary/kinds/database.toml:2
asset harbor-ledger [active] Harbor ledger @inventory/assets/harbor-ledger.json:6
  via: postgres-database is a database @.writfold/vocabulary/kinds/postgres-database.toml:2
…
$ writfold kb find --where 'kind:database'
asset harbor-cache [active] Harbor cache @inventory/assets/harbor-cache.json:6
$ writfold kb context harbor-ledger
asset harbor-ledger [active] Harbor ledger @inventory/assets/harbor-ledger.json:6
  field: kind=postgres-database
  field: owner=team-harbor
asset harbor-api [planned] Harbor API @inventory/assets/harbor-api.json:6
  via: depends-on (from) harbor-ledger @inventory/relationships/depends-on__harbor-api__harbor-ledger.json:6
```

`harbor-ledger` is a `database` by the `is_a` line at `postgres-database.toml:2`, and the file `harbor-ledger.json` says `"kind": "postgres-database"` and no more. `kind:database` finds only what was written as `database`. Editing the declaration changes the first answer without touching the record; editing the record changes it without touching the declaration.

## 3. The plan, and its premise

The plan's middle step relies on a record: `"retire: premise=HBR-7"`, the ticket that asked for the retirement. A premise need not exist when the plan is set; the ticket is written before the step is done.

```text
$ writfold kb cite make --kind vocab id=lifecycle:workload#edge:deprecated->retired
cite vocab:lifecycle:workload#edge:deprecated->retired ⟦cite kind=vocab id=lifecycle:workload#edge:deprecated->retired def=47373b7f74b3bb69 seen=2026-12-02T20:07Z⟧
$ writfold kb checkpoint --new-run --project harbor --task "Retire the harbor estate" --note "started"
$ writfold kb plan set retire --run RUN --repo .
step retire#1/check [current] owes: vocabulary [open] @runs/RUN/plan/splice-retire.1.json:1
step retire#1/retire [later] no gates @runs/RUN/plan/splice-retire.1.json:1
step retire#1/reflect [later] gates: reflected @runs/RUN/plan/splice-retire.1.json:1
plan incomplete step 1/3 open; 3 steps: 0 passed @runs/RUN/plan/
$ writfold kb record ticket HBR-7 --title "Retire the harbor estate" --assets harbor-ledger,harbor-reports --status todo --summary "retire harbor-ledger and harbor-reports once nothing in service depends on them"
ticket HBR-7 [todo] Retire the harbor estate @ktlo/2026/hbr-7-retire-the-harbor-estate.md:5
```

`plan status` shows no premise before the step is done: nothing is pinned yet. When the retirements of section 4 are done, `plan advance` completes the step and records the premise's revision, the Git blob ID of the ticket file as it is in the work tree at that moment:

```text
$ writfold kb plan advance --run RUN --repo .
…
step retire#1/retire [done] no gates @runs/RUN/plan/done-retire.1~retire.json:1
  done: recorded 2026-12-02T20:07:10Z
  premise: HBR-7 [held] @ktlo/2026/hbr-7-retire-the-harbor-estate.md:1
…
$ sed -n '/"premises"/,/]/p' runs/RUN/plan/done-retire.1~retire.json
  "premises": [
    {
      "blob": "c4497e485fb4230771f6ce82f6328fc961b7c175",
      "path": "ktlo/2026/hbr-7-retire-the-harbor-estate.md",
      "record": "HBR-7"
    }
  ],
pinned blob is the ticket file now: yes
```

**The pin is taken when the step is completed.** It says which bytes of the ticket the step was done against. It is not evidence of the revision a worker read while planning, nor that anyone read it at all: an edit between `plan set` and `plan advance` is pinned as if it had always been there. What the pin buys is the later question, answered in section 6: has the ticket moved since the step was done?

The plan's text also goes into a checkpoint entry with a citation token (`Plan: retire harbor-ledger once harbor-api is gone. Relying on ⟦cite …⟧`). That is a reliance on a declaration written down, and `kb stale` reports it when the declaration moves (section 6); `plan status` does not read it. Retrieval leaves no premise either: reading the vocabulary, running `find` or `context` does not change `plan status`, which is derived from the plan's own events. A premise is a record ID named in a step string, nothing else ([premises](run-graph.md#premises-the-records-a-step-relies-on)).

## 4. Guarded retirement

`deprecated -> retired` needs `gate:decommission` passed for the record. The gate is the query `out:depends-on=@record !state:retired` with `--expect none`: nothing still in service depends on the record. Five cases, in the order the recipe runs them:

**No evidence.**

```text
$ writfold kb status harbor-ledger --set retired
writfold kb: refused: deprecated -> retired of harbor-ledger needs gate decommission passed for it: no receipt of this run is about it; next: writfold kb gate run decommission --record harbor-ledger
```

**Failed evidence.** A service still in use depends on the database. The query's rows are the witness, and the receipt stays a failure:

```text
$ writfold kb gate run decommission --record harbor-ledger --run RUN --repo .
gate decommission [fail] mechanical fail exit=2 record=harbor-ledger@a33632e47327 @runs/RUN/gates/decommission-….json:1
$ writfold kb find --where 'out:depends-on=harbor-ledger !state:retired'
asset harbor-api [active] Harbor API @inventory/assets/harbor-api.json:6
  via: harbor-api depends-on harbor-ledger @inventory/relationships/depends-on__harbor-api__harbor-ledger.json:6
$ writfold kb status harbor-ledger --set retired
writfold kb: refused: deprecated -> retired of harbor-ledger needs gate decommission passed for it: its newest receipt failed; next: writfold kb gate run decommission --record harbor-ledger
```

**Wrong subject.** A pass for `harbor-api` does not stand for `harbor-reports`:

```text
$ writfold kb gate run decommission --record harbor-api --run RUN --repo .
gate decommission [pass] mechanical pass exit=0 record=harbor-api@1bd8a8fd7a5b @runs/RUN/gates/decommission-….json:1
$ writfold kb status harbor-reports --set retired
writfold kb: refused: deprecated -> retired of harbor-reports needs gate decommission passed for it: no receipt of this run is about it; next: writfold kb gate run decommission --record harbor-reports
```

The same refusal reads when the pass is about the same record before its file changed: a pass for `harbor-api` taken while it was `active` does not count once it is `deprecated`.

**Stale evidence.** A pass for `harbor-reports` is taken, then another record is added, which moves the gate's `scope`:

```text
$ writfold kb status harbor-reports --set retired
writfold kb: refused: deprecated -> retired of harbor-reports needs gate decommission passed for it: its receipt is about other bytes of the record, another definition or other content in scope; next: writfold kb gate run decommission --record harbor-reports
```

**Fresh evidence.** `harbor-api` is deprecated, passes its own gate and is retired; then the gate for `harbor-ledger` passes, because nothing in service depends on it, and the change is taken. The change records the receipts it stood on in the record's `writfold_change`.

**A declared exception.** `active -> retired` is a `past` edge: it is taken only on the record, with a note and a name, and the note stays in the record's file.

```text
$ writfold kb status harbor-cache --set retired
writfold kb: refused: active -> retired is taken only on the record: add --note TEXT [--by WHO] (.writfold/vocabulary/lifecycles/workload.toml:2)
$ writfold kb status harbor-cache --set retired --note "never used; switched off in the console" --by owner
asset harbor-cache [retired] Harbor cache @inventory/assets/harbor-cache.json:6
# note: lifecycle: active -> retired on the record: never used; switched off in the console
```

**A hand edit across a gated edge** is flagged by the next `--since` read, not taken:

```text
$ writfold kb vocab check --since HEAD
asset harbor-batch [retired] Harbor batch @inventory/assets/harbor-batch.json:6 !vocab=off-table
  vocab: deprecated -> retired since HEAD; lifecycle workload needs gates for it, and the record holds no receipts it stood on @.writfold/vocabulary/lifecycles/workload.toml:2
```

**A checker that cannot run.** A gate whose command is not installed is `unknown` and records why; it never reads as a pass, and the recipe asserts it is not `[satisfied]`:

```text
$ writfold kb gate run external --run RUN --repo .
gate external [unknown] mechanical unknown error at kb@6ffb3ebb85aa scope=cae847de56c8 paths=16 @runs/RUN/gates/external-….json:1 !unknown
# note: the command did not run: could not run writfold-no-such-validator: native process IO failed: No such file or directory (os error 2); install it, name it by path, or list a wrapper's status in unknown_exit
```

A gate judges the exit of a command and the files it covers. It does not read the command's report, so a validator whose output is wrong but whose exit is 0 is a pass, and what the validator's own language can express is for that validator to say. The [language comparison](../rfcs/2026-12-01-vocabulary-expressiveness.md) records which structural checks a standards-based schema would add; this page runs none of them. The [standards fixture](../../fixtures/vocabulary-interop/README.md) runs them on their own: the same structural cases through `kb vocab check` and a pinned SHACL validator, with the differences asserted.

## 5. Reflection, and a reviewed change to a constraint

The run's reflection is two checkpoint entries and the gate that judges them. The first cites the field it concerns:

```text
$ writfold kb checkpoint --run RUN --note "reflection: retiring went by the gates, and harbor-reports still ran Postgres 14, which no longer gets fixes. The constraint to review is ⟦cite kind=vocab id=kind:postgres-database#field:pg_version def=1383d95122d0d491 seen=2026-12-02T11:00Z⟧"
$ writfold kb checkpoint --run RUN --note "no proposal: the constraint changes through a reviewed Git change, not a record"
$ writfold kb gate run reflected --run RUN --repo .
gate reflected [satisfied] run-record pass exit=0 at kb@688ca2b5fb9b scope=dd028f597c44 paths=1 @runs/RUN/gates/reflected-….json:1
$ writfold kb plan advance --run RUN --repo .
step retire#1/reflect [done] reflected [satisfied] @runs/RUN/plan/done-retire.1~reflect.json:1
plan complete-stale 3 steps: 3 passed; policy=same @runs/RUN/plan/
```

`reflected` shows that an entry exists, not that it is good ([run-record checks](gates.md#run-record-checks)). The plan reads `complete-stale` because the `vocabulary` gate that step 1 stood on is stale after the inventory moved; a done step stays done and says so.

The improvement is a Git change. On a branch, `minimum = 12` becomes `minimum = 15` in `postgres-database.toml`; the diff and `kb delta` are what a reviewer reads, and the merge is the review:

```text
$ writfold kb delta --since main
delta .writfold/vocabulary/kinds/postgres-database.toml [modified] config @.writfold/vocabulary/kinds/postgres-database.toml
$ writfold kb vocab check
asset harbor-reports [retired] Harbor reports @inventory/assets/harbor-reports.json:6 !vocab=misfit
  vocab: field "pg_version" of kind postgres-database takes an integer from 15 to 17, and this asset has 14 @.writfold/vocabulary/kinds/postgres-database.toml:7
$ git merge --no-ff tighten-pg-version -m "Review: tighten pg_version to 15 and above"
```

After the merge, the old pass receipt is the same file byte for byte (the recipe compares its SHA-256), still naming the `scope=` digest of the vocabulary it judged; `gate status` reads it `[stale]`, and a new `gate run vocabulary` writes a second receipt under the new definition, which fails because of the record the new constraint flags. The citation of the field reports the move:

```text
$ writfold kb gate run vocabulary --run RUN --repo .
gate vocabulary [failed] mechanical fail exit=2 at kb@05a21269e8bb scope=3014edd93a2f paths=22 @runs/RUN/gates/vocabulary-….json:1 !failed
$ writfold kb stale runs
cite vocab:kind:postgres-database#field:pg_version [changed] at 05a21269e8bb (1) kind:postgres-database#field:pg_version def 1383d95122d0d491 → 5fdedbf8c114b0af @runs/RUN/checkpoint.md:12 !changed
```

Nothing decides what to do about `harbor-reports`; the check says that one retired record is below the new minimum, and a person chooses.

## 6. Drift, one input at a time

A gate receipt, a citation, the vocabulary's identity and a step's premise each depend on different inputs. The recipe adds a deprecated database with a passing `decommission` receipt, a citation of `kind:service` and one of `kind:service#field:criticality`, then edits one thing, reads, and restores it. After the edit, the receipt of this record is `[met]` or `[open]` (read from `kb vocab next`), the citations that are not fresh are listed, `identity=` is the first digits of the vocabulary's identity, and the last column is the `retire` step and its premise as `plan status` reads them:

| Edited | receipt | citations not fresh | `identity=` | step `retire`, premise |
|---|---|---|---|---|
| nothing | `[met]` | `kind:postgres-database#field:pg_version` (from stage 5) | `3c80a477e93d` | `[done]`, `HBR-7 [held]` |
| the description of kind `service` (**vocabulary**) | `[open]` | the pg_version one, and `kind:service`; not `kind:service#field:criticality` | `eafa640191d2` | `[done]`, `HBR-7 [held]` |
| the name in the record `harbor-spare` (**source record**) | `[open]` | the pg_version one only | `3c80a477e93d` | `[done]`, `HBR-7 [held]` |
| `timeout_seconds` of the `decommission` gate (**gate input**) | `[open]` | the pg_version one only | `3c80a477e93d` | `[done]`, `HBR-7 [held]` |
| the summary of ticket `HBR-7` (**premise**) | `[met]` | the pg_version one only | `3c80a477e93d` | `[done] !stale`, `HBR-7 [moved]` |

The receipt stales in the first three edits because the gate's scope covers the vocabulary and the inventory, and its definition is part of what it binds. The other columns tell the cases apart: only an edit to the vocabulary moves its identity and its citations, the citation of a field does not move when the description of its kind does, and only an edit to the ticket moves the premise. The ticket is outside the gate's scope, so its receipt stays met. The premise row, from the v0.6.0-dev.52 release:

```text
$ writfold kb plan status --run RUN --repo .
…
step retire#1/retire [done] no gates @runs/RUN/plan/done-retire.1~retire.json:1 !stale
  why: no longer holds: premise HBR-7 [moved] (done stays done; list the gate or premise again on a later step if it must hold there)
  done: recorded 2026-12-02T20:07:10Z
  premise: HBR-7 [moved] recorded c4497e48, now 61836b87 @ktlo/2026/hbr-7-retire-the-harbor-estate.md:1
step retire#1/reflect [done] reflected [satisfied] @runs/RUN/plan/done-retire.1~reflect.json:1
plan complete-stale 3 steps: 3 passed; policy=same @runs/RUN/plan/
```

The step stays done and the plan does not move back; it reads `complete-stale`, as it did for the stale gate of step 1. Nothing re-runs and nothing adopts the new ticket: to rely on it, a later step names the premise again, or a person adopts it on the record (section 6c, from v0.6.0-dev.58); a gate's own premises are built from v0.6.0-dev.57 (below).

## 6b. A gate that declares a premise

From v0.6.0-dev.57 ([#326](https://github.com/writfold-dev/writfold/issues/326)) a gate can name the records its check is about. The recipe defines `ticketed`, a command that checks that ticket `HBR-7` still names the ledger and that the spare database is inventoried, with `scope = ["inventory/**"]` and `premises = ["HBR-7"]`, runs it in a run of its own, commits, and then moves one binding at a time and restores it. The receipt records the ticket's blob, as the step's done event does:

```json
  "premises": [
    {
      "blob": "2493b63cecf7734411493e8f8358029227e88af1",
      "path": "ktlo/2026/hbr-7-retire-the-harbor-estate.md",
      "record": "HBR-7"
    }
  ],
```

| Moved | the gate reads | premise line | why |
|---|---|---|---|
| nothing | `[satisfied]` | `HBR-7 [held]` | |
| a second premise declared (**premise set**) | `[stale]` | `HBR-7 [held]`, `HBR-8 [not recorded]` | `the definition changed since this receipt` |
| the ticket's summary (**record bytes**) | `[stale]` | `HBR-7 [moved] recorded 2493b63c, now 6c5957bb` | `no longer holds: premise HBR-7 [moved]; run the gate again …` |
| `timeout_seconds` (**gate definition**) | `[stale]` | `HBR-7 [held]` | `the definition changed since this receipt` |
| a file in scope (**checker input**) | `[stale]` | `HBR-7 [held]` | `changed in scope: inventory/assets/harbor-spare.json` |
| judged for another repository (**subject**) | `[open]` | none | `no receipt in this run for other` |

After the ticket edit the recipe runs the gate again: the new receipt records the new blob and the gate reads `[satisfied]`; the first receipt's bytes are unchanged in every row (`receipt unchanged: yes`). This output is from the v0.6.0-dev.57 release binary (`writfold-x86_64-linux-musl`, SHA-256 `9db63910…2746ad`), replayed after the tag; it matches the branch build's. The checker here happens to read the ticket, but Writfold does not hand it the ticket or check that it read it: a held premise says the ticket had these bytes before and after the check and has them now ([snapshot contract](../rfcs/2026-12-02-premise-pins.md#the-snapshot-contract-observed-input)).

## 6c. Adopting a moved premise

From v0.6.0-dev.58 ([#327](https://github.com/writfold-dev/writfold/issues/327), [guide](run-graph.md#adopting-a-moved-premise-plan-repin---premise)) a person can adopt, on the record, the present revision of one premise of one done step. In the second run the recipe sets a plan whose `check` step owes `ticketed` and relies on the ticket (`check: ticketed premise=HBR-7`), advances it, commits, and edits only the ticket. The step reads stale twice over, and reading it adopts nothing:

```text
step ticket#1/check [done] ticketed [stale] @runs/RUN2/plan/done-ticket.1~check.json:1 !stale
  why: no longer holds: ticketed [stale], premise HBR-7 [moved] (done stays done; …)
  premise: HBR-7 [moved] recorded 2493b63c, now 6c5957bb @ktlo/2026/hbr-7-retire-the-harbor-estate.md:1
adoption files after two status reads: 0
```

Every target that is not the one named is refused, and nothing is written:

```text
$ writfold kb plan repin --step ticket#1/check --premise HBR-7 --revision 2493b63c --reason reviewed --by owner
writfold kb: refused: not adopted: HBR-7 is at 6c5957bb now, not 2493b63c; review the record as it is now and name that revision; nothing written
$ writfold kb plan repin --step ticket#1/close --premise HBR-7 --revision 6c5957bb …
writfold kb: refused: not adopted: ticket#1/close is not done: there is no completion to adopt a premise for; nothing written
$ writfold kb plan repin --step ticket#1/check --premise HBR-8 --revision 6c5957bb …
writfold kb: refused: not adopted: the done event of ticket#1/check recorded no premise HBR-8 (it recorded: HBR-7); only a premise the step declared can be adopted; nothing written
$ writfold kb plan repin --step ticket#1/nope --premise HBR-7 --revision 6c5957bb …
writfold kb: refused: not adopted: ticket#1/nope is not a step of run RUN2; nothing written
$ writfold kb plan repin --step ticket#1/check --premise HBR-7 --reason reviewed --by owner
writfold kb: plan repin --premise needs --step PATH, --premise ID and --revision REV
```

The adoption names both revisions and keeps the done event and the gate's receipt byte for byte; the premise line says what the step now stands on, and the gate stays stale:

```text
$ writfold kb plan repin --step ticket#1/check --premise HBR-7 --revision 6c5957bb \
    --reason "the edit narrows the ticket to the ledger; the step's work still stands" --by owner
step ticket#1/check [done] ticketed [stale] @runs/RUN2/plan/done-ticket.1~check.json:1 !stale
  why: no longer holds: ticketed [stale] (done stays done; list the gate again on a later step if it must hold there)
  premise: HBR-7 [adopted] recorded 2493b63c, adopted 6c5957bb by owner: the edit narrows the ticket to the ledger; the step's work still stands @runs/RUN2/plan/adoptions/adopt-ticket.1~check@HBR-7.1.json:1
# note: recorded runs/RUN2/plan/adoptions/adopt-ticket.1~check@HBR-7.1.json (HBR-7 on ticket#1/check: adopted 6c5957bb in place of 2493b63c, by owner; a statement on the record, not a check: …)
  "from": "2493b63cecf7734411493e8f8358029227e88af1",
  "schema": "writfold-plan-adoption/1",
    "blob": "6c5957bb3d0495fa1fe85a07361b2da1b4e59153",
from is the revision the done event recorded: yes
to is the ticket file now: yes
done event unchanged: yes
first receipt unchanged: yes
```

Only a separate check makes the gate current: `gate run ticketed` writes a new receipt with the new blob, and the step reads `[done]` with no `!stale`, its premise still `[adopted]`; the done event and the first receipt are still unchanged. `--by owner` is the name given, not an authenticated identity.

## 6d. The standards fixture's cases

The [standards fixture](../../fixtures/vocabulary-interop/README.md) (#329) puts the same vocabulary questions to `writfold` and to a SHACL validator. The recipe builds each case's KB as `scripts/vocabulary-interop` does (the base vocabulary and the case's files in a new Git repository) and runs the native side (`kb vocab check`, or the case's `native.sh`), skipping the three cases that only break the validator (`m12` to `m14`). Each native verdict is the one `case.toml` expects, and the expected differences stay differences:

```text
c04-relationship-file-unread       native unknown   expected unknown   met  shacl expected conforms    pair diverge
c05-no-record                      native unknown   expected unknown   met  shacl expected conforms    pair diverge
c09-undeclared-kind                native misfit    expected misfit    met  shacl expected conforms    pair diverge
l2-two-records-one-team            native conforms  expected conforms  met  shacl expected violates    pair diverge
…
m15-receipt-for-another-record     native refused   expected refused   met  shacl expected conforms    pair diverge
m16-receipt-stale                  native refused   expected refused   met  shacl expected conforms    pair diverge
cases replayed: 28, native verdicts as expected: 28, kept divergences: 9
```

An unread file (`c04`, `m06`) and an empty target set (`c05`) read `unknown`, never `conforms`; a receipt about another record or a stale one (`m15`, `m16`) refuses a change the structure alone would allow. The validator's side is not run by the recipe (it needs `scripts/vocabulary-interop setup`, which uses the network). Alongside, `scripts/vocabulary-interop run` on the same branch build met all 31 cases (`agree=18 diverge=9 engine-error=2 malformed-report=1 unsupported=1`), as the [recorded v0.6.0-dev.54 run](../../fixtures/vocabulary-interop/results/v0.6.0-dev.54.md) did.

## 7. Replay

The state of the KB is the Git text; the SQLite file is derived. The recipe records the judgments of `vocab check`, `find --where 'is:database'`, `vocab next`, `stale`, `gate status` and, from v0.6.0-dev.58, `plan status` of both runs, with their pins and witnesses (each premise's revisions, the adoption's file, the receipts' paths), leaving out only the `kb=` and `index=` words of the trailer, since they say how and where, not what. (Before v0.6.0-dev.58 the recipe stopped recording at `vocab check`'s exit 2, so only that verb was compared; each verb is now compared, 56 lines in all.) Then:

```text
rebuilt index, same judgments: yes
$ writfold kb index verify
table files [equal] rows=33 sha256=…
…
check fts-integrity [ok]
fresh clone, same judgments: yes
clone at the conforming commit, the judgments recorded then: yes
and they are not today's: different
then: vocabulary=conforms
now:  vocabulary=misfit
the adoption and its pins in the clone: 1
```

It deletes the index file and judges again, clones the repository and judges there, then checks out the conforming commit in the clone and rebuilds the index there to compare the linked estate with the judgments recorded then. The earlier commit still judges as it did, and differs from today's, which is what Git history of the words and the records is for.

## 8. The execution view: a worker, traced (stage 9)

The KB gains the [agent example](agents.md)'s reviewer: its two tools, two skills and profile, the `claims-report` delivery mode, and a `claims-review` plan whose one step owes the reviewer's report, a gate `ticket-named` (a shell check that the HBR-7 ticket still names the ledger) and relies on the ticket (`premise=HBR-7`). A third run sets the plan; `agent prepare` records the invocation and writes the package; `fixtures/kb/agent-review/worker.sh` (a shell script, not a model) writes the report; `deliver prepare --invocation`, `deliver check`, `deliver attest` and `gate run` follow. `agent view` ([agents](agents.md#the-execution-view)) then answers, for each link of the trace, "is there an edge of this relation from this node", with each end's class and source. Run ids, invocation and candidate ids and digests are cut to `…`:

```text
ask agent:kb:reviewer includes scope=definitions answer=yes
  end agent:kb:reviewer includes skill:kb:verify-claims [resolved] declaration @.writfold/agents/reviewer.toml#skills
ask skill:kb:verify-claims requires scope=definitions answer=yes
  end skill:kb:verify-claims requires tool:kb:repo.read [resolved] declaration @.writfold/skills/verify-claims.toml#tools
ask template-step:kb:claims-review/review owes scope=definitions answer=yes
  end template-step:kb:claims-review/review owes delivery-mode:kb:claims-report [resolved] declaration @.writfold/plans/claims-review.toml#steps
  end template-step:kb:claims-review/review owes gate:kb:ticket-named [resolved] declaration @.writfold/plans/claims-review.toml#steps
ask step:run-…:claims-review#1/review instance-of scope=run answer=yes
  end … instance-of template-step:kb:claims-review/review [resolved] observation revision=sha256:d4bdca32… @runs/run-…/plan/splice-claims-review.1.json
ask invocation:runs/run-…/invocations/….json prepared-for scope=run answer=yes
  end … prepared-for agent:kb:reviewer [resolved] observation revision=sha256:788a8052… @runs/run-…/invocations/….json#agent
ask candidate:runs/run-…/deliveries/… reports scope=run answer=yes
  end … reports invocation:runs/run-…/invocations/….json [resolved] observation @runs/run-…/deliveries/…/delivery.json#invocation
ask step:run-…:claims-review#1/review stands-on scope=run answer=yes
  end … stands-on candidate:runs/run-…/deliveries/… [resolved] attested standing=attested …
  end … stands-on receipt:runs/run-…/gates/ticket-named-….json [resolved] checked standing=satisfied …
closure as agent inspect: yes
```

A grant, a requirement and an obligation are declarations; the invocation, the report and the step are observations; what the step stands on has the class of its standing, copied from `plan status` (the report attested by a person, the gate a checked pass). The section prints `plan status --gates` and `gate status` beside the view's step node, which carries the same words (`deliver:claims-report=attested ticket-named=satisfied`). After `plan advance` the done step's premise and the run's reflection are edges too (`premise record:HBR-7 … revision=adc4ab82…`, `reflection reflection:runs/run-…/checkpoint.md`).

The adverse rows, each with the outcome the recipe test asserts:

| Row | What the view says | Beside it |
|---|---|---|
| a grant with no observed call | `grants tool:kb:git.diff … answer=yes` (a declaration); `called tool:kb:git.diff scope=calls answer=unknown`, `left: observed-calls [unread]` | nothing reads a worker's calls, so "called" is never "no" |
| a reported call with no independent evidence (a second report, in a clone, saying "I ran git.diff") | `reports … answer=yes` (an observation); `called … answer=unknown`; the step stands on it `standing=open` | `plan status`: `deliver:claims-report [open] delivery 0/3 checks met` |
| a receipt about another subject | asked for the other repository, `stands-on receipt:… answer=no` | `gate status`: `gate ticket-named [open] … no receipt in this run for other` |
| a stale definition (the skill edited after prepare) | the invocation's `used` edge keeps the revision it recorded, beside the skill's present one: `used the skill as it is now: no` | `plan status`: `invocation.bound [stale] …; the profile's closure moved` |
| a missing tool, then a tool defined twice | `grants tool:kb:git.diff … answer=unknown`, `left: … tool:*:git.diff [unresolved]`; `grants tool:kb:repo.read … answer=unknown`, `[ambiguous]` | `agent inspect`: refused, each with its reason |
| a run that is not there, a repository that is not there | `answer=unknown`, `left: run:run-nope [missing]`; `left: no-such-repo [missing]` | the same question over the whole root says `answer=no` |
| a stale premise (the ticket edited after the step) | the `premise` edge keeps the blob recorded at `plan advance`: `pinned the ticket as it is now: no` | `plan status`: `premise: HBR-7 [moved] recorded adc4ab82, now 4fc1c09c` |
| a payload that fails its contract | not exercised: tool contracts are [#146](https://github.com/writfold-dev/writfold/issues/146) | — |

Then `agent view --json` is read before and after the index is deleted, and in a fresh clone: `rebuilt index, same view: yes`, `fresh clone, same view: yes`.

What this does not show: whether the worker called any tool (no call is read), whether it followed its skill (the worker is a shell script; a fake worker shows the plumbing, never a model's adherence), or whether the reflection is any good. The website may describe the execution view as present from this release, as this page does and no further.

## What this shows, and what it does not

- A declaration is a statement about records. It is not evidence that a tool ran, that a skill was followed, or that a person read it. A receipt shows that a command exited a certain way over certain bytes.
- The kernel's judgments (met, stale, refused, unknown) are proved in Lean for the decisions they make; this page tests that they are wired to the verbs. Reading files, running commands, rendering and the index are tested only. Nothing here proves a third-party engine.
- The vocabulary is native structural TOML. The recipe does not run SHACL or any other schema language, and claims no equivalence with one. It replays the native side of the [standards fixture](../../fixtures/vocabulary-interop/README.md)'s cases (section 6d); the comparison with SHACL Core runs beside it, in `scripts/vocabulary-interop`, and `kb export` (built in v0.6.0-dev.54, [export](export.md)) writes the graphs that fixture validates.
- An adoption is a statement on the record by a reported name, not a check: it never makes a gate current, never rewrites a done event or a receipt, and does not say the step's work holds under the new revision; it says that someone says so.
- The only worker is `worker.sh`, a shell script (section 8). Every check is a shell command, so the journey exercises plumbing, never whether a model followed a skill; the recipe ends by saying so. No tool call is read: whether a tool was called is unknown, never no.
- No stage learns. The reflection is text someone wrote, the constraint changes because a reviewer merged it, and a changed constraint can flag more records, not fewer; whether the change is an improvement is for the people who review it. The journey does not guarantee one.
- A premise pin says which bytes a step was completed against, taken at `plan advance`. It is not what an agent read while planning, and a held premise says the record has not moved, not that the step's reasoning still holds.
- Planned: tool contracts and their failing-payload row ([#146](https://github.com/writfold-dev/writfold/issues/146)); `[needs]` values other than `gate:<id>`; counts above one ([vocabulary, what is not built](vocabulary.md#what-is-not-built)). The website describes the journey only as far as this page shows it.
