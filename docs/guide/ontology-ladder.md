# The ontology ladder: taxonomy, ontology, knowledge base, guardrails

> **Status:** built in v0.6.0-dev.50 for the parts it shows (the query gates of rung 4 against the dev.50 binary, [recipe](recipes/guardrail-gate.sh)), which are the vocabulary keys and verbs of v0.6.0-dev.42 to dev.49 ([#304](https://github.com/writfold-dev/writfold/issues/304), part of [#299](https://github.com/writfold-dev/writfold/issues/299); the design is the [ontology ladder RFC](../rfcs/2026-12-02-ontology-ladder.md)). Every command and output below was run against the v0.6.0-dev.47 or v0.6.0-dev.48 binary in a scratch KB (the section on citing the vocabulary against dev.48, its two `renamed` rows of `kb stale` against the dev.50 tree, [#325](https://github.com/writfold-dev/writfold/issues/325); the section on asking in these words against dev.49); run ids, digests and paths are the ones of that run, and a `…` stands for text left out. Reconciled with v0.6.0-dev.52 on 2 December 2026 ([#333](https://github.com/writfold-dev/writfold/issues/333)): [where each claim is exercised](#where-each-claim-is-exercised) names the test or recipe that runs it, and [what is Writfold's own](#what-is-writfolds-own-and-what-is-proved) separates what is proved from what is tested. What is not built is [listed at the end](#what-is-not-built) and labelled planned, with its issues.

The [vocabulary guide](vocabulary.md) explains each file and key. This page puts them in order. A team's words come in four rungs, each built on the one below it, and each rung does three things with its words: it **declares** them in a file, it **flags** the records that do not fit when it reads, and it **refuses** the writes that would not fit. Declaring is optional at every rung: a KB with no `.writfold/vocabulary/` directory behaves as it always did.

| Rung | What it is | Declared in | Flagged by | Refused by |
|---|---|---|---|---|
| 1 Taxonomy | the kinds of thing, in a tree | `kinds/*.toml`: `is_a`, `required`, `[field.*]`, subdirectories | `kb vocab check`, `kb context` | `record asset` |
| 2 Ontology | how things relate and change | `relations/*.toml`, `lifecycles/*.toml`: `from`, `to`, `each_from`, `edges`, `past`, `[needs]` | `kb vocab check`, `kb context` | `record link`, `status --set` |
| 3 Knowledge base | the records, as instances of the first two | `inventory/assets/`, `inventory/relationships/` | `kb vocab check [--since REV]`; `kb vocab --json` gives the whole to a tool | the same two writes |
| 4 Guardrails | rules that hold the three below | a gate over `kb vocab check` or over a query (`find --where … --expect`); `[needs]` naming a gate | the gate's receipt, `stale` when anything in its scope moved; `kb lint` of the gates named | `status --set` across a gated edge |

One rule runs up all four: **a rung only withholds.** A declaration takes admissions away and never makes one; "no" is said only of a universe that was read whole; a word that cannot be told is `untyped`, never a misfit; and a gate never passes on what it could not judge ([laws](../writfold/laws.md): law V, law T, law L). The reference for every file and string is [the vocabulary grammar](../writfold/vocabulary-grammar.md).

## The domain

A small platform team keeps its estate in a KB. It has services and databases, which are both things that run, and teams that answer for them. A service goes from `planned` to `active` to `deprecated`, and may not be `retired` until someone has switched it off. The KB is a Git repository with `inventory/assets/` and `inventory/relationships/`; the vocabulary goes in `.writfold/vocabulary/`.

## Rung 1: taxonomy

A taxonomy says what kinds of thing there are and which are kinds of which. One file per kind; its name is the file's stem, and a subdirectory is a namespace (`org/team`).

```toml
# .writfold/vocabulary/kinds/workload.toml
schema = "writfold-asset-kind/1"
kind = "workload"
description = "Anything that runs"
required = ["owner"]
```

```toml
# .writfold/vocabulary/kinds/service.toml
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
```

```toml
# .writfold/vocabulary/kinds/database.toml
schema = "writfold-asset-kind/1"
kind = "database"
description = "A store of records"
is_a = "workload"
```

```toml
# .writfold/vocabulary/kinds/org/team.toml
schema = "writfold-asset-kind/1"
kind = "team"
description = "A group answerable for workloads"
```

A service and a database are workloads, so both need an `owner` as well as what their own file asks. `kb vocab` lists the kinds, and a requirement that came from above says where:

```text
$ writfold kb lint
# coverage=complete files=4 clean=4 invalid=0 errors=0 warnings=0
$ writfold kb vocab
kind database [declared] A store of records assets=0 is_a=workload required[workload]=owner @.writfold/vocabulary/kinds/database.toml:2
kind org/team [declared] A group answerable for workloads assets=0 @.writfold/vocabulary/kinds/org/team.toml:2
kind service [declared] A deployed process with an API assets=0 required=locator fields=locator:string,criticality:string is_a=workload required[workload]=owner @.writfold/vocabulary/kinds/service.toml:2
kind workload [declared] Anything that runs assets=0 required=owner @.writfold/vocabulary/kinds/workload.toml:2
relation alerts-on [built-in] any -> any links=0
…
# coverage=complete records=0/0 shown=14 omitted=0 kinds=4 lifecycles=0 relations=0+10 identity=d9ffe74f359c kb=none index=rebuilt cursor=none q=a5fd9aff9273
```

- **Declared:** the kinds, the tree between them, the keys each requires and the type of a key's value.
- **Flagged:** an asset whose kind is not declared, whose required key is missing, or whose value is not of the declared type, once any kind file exists. A hand-written asset with `"criticality": "urgent"`:

  ```text
  $ writfold kb vocab check
  asset quay-cache [active] Quay cache @inventory/assets/quay-cache.json:1 !vocab=misfit
    vocab: field "criticality" of kind service takes one of "low", "medium", "high", and this asset has "urgent" @.writfold/vocabulary/kinds/service.toml:10
  # coverage=complete records=1/1 shown=1 omitted=0 vocabulary=misfit judged=1 fits=0 misfit=1 untyped=0 free=0 identity=d9ffe74f359c kb=none index=refreshed:1 cursor=none q=343ca7b2744f
  ```

- **Refused:** a write of an asset that does not fit.

  ```text
  $ writfold kb record asset quay-ui --kind dashboard --name "Quay board"
  writfold kb: refused: kind "dashboard" is not declared (database, org/team, service, workload); add .writfold/vocabulary/kinds/dashboard.toml or use a declared kind
  ```

Details: [subkinds and typed fields](vocabulary.md#subkinds-and-typed-fields), [namespaces](vocabulary.md#namespaces). For entering a declared field rather than editing JSON, see the [Harbor worksheet](ontology-journey.md#a-worksheet-from-the-declarations) (#419). It uses the same constraints: permission to supply a key through `--field` is separate from whether the asset fits.

## Rung 2: ontology

An ontology adds the relations between the kinds and the changes a kind goes through. `from` and `to` name kinds, and a subkind counts as its parent; `each_from = "one"` asks every workload for exactly one owner. A lifecycle lists the changes taken on the record (`edges`), those taken only after the fact (`past`), the final states, and what a change needs.

```toml
# .writfold/vocabulary/relations/owned-by.toml
schema = "writfold-relation/1"
relation = "owned-by"
description = "The team answerable for a workload"
from = ["workload"]
to = ["org/team"]
each_from = "one"
```

```toml
# .writfold/vocabulary/relations/depends-on.toml
schema = "writfold-relation/1"
relation = "depends-on"
description = "A service needs another service or a database"
from = ["service"]
to = ["service", "database"]
```

```toml
# .writfold/vocabulary/lifecycles/service.toml
schema = "writfold-lifecycle/1"
lifecycle = "service"
states = ["planned", "active", "deprecated", "retired"]
edges = ["planned -> active", "active -> deprecated", "deprecated -> retired"]
past = ["active -> retired"]
final = ["retired"]

[needs]
"deprecated -> retired" = ["gate:decommission"]
```

The service kind takes the lifecycle with one more line, `lifecycle = "service"`, under `is_a`. `kb vocab` now lists two declared relations and the lifecycle:

```text
$ writfold kb vocab
kind database [declared] A store of records assets=0 is_a=workload required[workload]=owner @.writfold/vocabulary/kinds/database.toml:2
…
kind service [declared] A deployed process with an API assets=0 lifecycle=service required=locator fields=locator:string,criticality:string is_a=workload required[workload]=owner @.writfold/vocabulary/kinds/service.toml:2
…
relation depends-on [declared] A service needs another service or a database service -> service|database links=0 @.writfold/vocabulary/relations/depends-on.toml:2
relation owned-by [declared] The team answerable for a workload workload -> org/team links=0 @.writfold/vocabulary/relations/owned-by.toml:2
…
lifecycle service [declared] 4 states, 4 changes, final: retired @.writfold/vocabulary/lifecycles/service.toml:2
# coverage=complete records=0/0 shown=15 omitted=0 kinds=4 lifecycles=1 relations=2+10 identity=20308addd83e kb=none index=refreshed:1 cursor=none q=a5fd9aff9273
```

- **Declared:** which kinds a relation joins, how many ends each subject takes, the states and the changes between them.
- **Flagged:** a workload with no owner (below), a relationship whose ends are of the wrong kind, a state word the lifecycle does not list.
- **Refused:** a link that breaks the ends or the count, and a state change the lifecycle does not list (shown here with the assets written in the next rung, `quay-api` owned by `team-quay`, and a second team, `team-dock`):

  ```text
  $ writfold kb record link owned-by quay-api team-dock
  writfold kb: refused: owned-by takes one per service; quay-api already has team-quay, so linking team-dock would make 2 (.writfold/vocabulary/relations/owned-by.toml:6)
  $ writfold kb status quay-api --set retired
  writfold kb: refused: planned -> retired is not a change lifecycle service lists; from planned: active (.writfold/vocabulary/lifecycles/service.toml:2)
  ```

Details: [counted relations](vocabulary.md#counted-relations), [changing a state on the record](vocabulary.md#changing-a-state-on-the-record).

## Rung 3: the knowledge base

The records are the instances. An asset is a thing of a kind; a relationship is a link of a relation. Writing them is how the KB grows, and the two rungs below judge each one as it is written and again when it is read:

```text
$ writfold kb record asset team-quay --kind org/team --name "Quay team"
asset team-quay [active] Quay team @inventory/assets/team-quay.json:5
$ writfold kb record asset quay-api --kind service --name "Quay API" --owner team-quay --locator https://quay.example/api
asset quay-api [planned] Quay API @inventory/assets/quay-api.json:6
$ writfold kb record asset quay-db --kind database --name "Quay database" --owner team-quay
asset quay-db [active] Quay database @inventory/assets/quay-db.json:6
$ writfold kb record link depends-on quay-api quay-db
relationship rel:depends-on__quay-api__quay-db [explicit] quay-api depends-on quay-db @inventory/relationships/depends-on__quay-api__quay-db.json:4
```

A new asset is allowed to be written before its owner link exists, since the asset has to exist first, so `kb vocab check` reports it until the link is there:

```text
$ writfold kb vocab check
asset quay-api [planned] Quay API @inventory/assets/quay-api.json:6 !vocab=misfit
  vocab: owned-by takes one per service; quay-api has none @.writfold/vocabulary/relations/owned-by.toml:6
asset quay-db [active] Quay database @inventory/assets/quay-db.json:6 !vocab=misfit
  vocab: owned-by takes one per database; quay-db has none @.writfold/vocabulary/relations/owned-by.toml:6
# coverage=complete records=4/4 shown=2 omitted=0 vocabulary=misfit judged=4 fits=2 misfit=2 untyped=0 free=0 identity=20308addd83e kb=none index=fresh cursor=none q=343ca7b2744f
$ writfold kb record link owned-by quay-api team-quay
relationship rel:owned-by__quay-api__team-quay [explicit] quay-api owned-by team-quay @inventory/relationships/owned-by__quay-api__team-quay.json:4
$ writfold kb record link owned-by quay-db team-quay
relationship rel:owned-by__quay-db__team-quay [explicit] quay-db owned-by team-quay @inventory/relationships/owned-by__quay-db__team-quay.json:4
$ writfold kb vocab check
# coverage=complete records=7/7 shown=0 omitted=0 vocabulary=conforms judged=7 fits=7 misfit=0 untyped=0 free=0 identity=20308addd83e kb=none index=fresh cursor=none q=343ca7b2744f
```

`conforms` is said only because something was judged and all of it fit: with no vocabulary, or no records, the answer is `unknown`. The trailer's `identity=` is the first twelve digits of the identity of the vocabulary, so two clones can tell whether they are judging by the same one.

### The vocabulary itself, for tools

`kb vocab --json` also prints the whole vocabulary as one derived document under the key `vocabulary` (schema `writfold-vocabulary/1`; the shape is [on the reference page](../writfold/vocabulary-grammar.md#the-normal-form)). It depends on the declarations alone, never on the records, and nothing reads it back as a source. An agent that wants to know what a `service` is, and where each requirement came from, reads it rather than the three directories:

```text
$ writfold kb vocab --json | jq -c '.vocabulary.kinds[] | select(.name == "service")'
{"ancestors":["workload"],"at":{"line":2,"path":".writfold/vocabulary/kinds/service.toml"},"chain":"whole","def":"462da6578e766388","description":"A deployed process with an API","fields":[{"enum":null,"from":"service","key":"locator","maximum":null,"minimum":null,"type":"string"},{"enum":["low","medium","high"],"from":"service","key":"criticality","maximum":null,"minimum":null,"type":"string"}],"is_a":"workload","lifecycle":{"from":"service","name":"service"},"name":"service","namespace":"","required":[{"from":"service","key":"locator"},{"from":"workload","key":"owner"}],"short":"service"}
$ writfold kb vocab --json | jq -c '.vocabulary | del(.kinds, .relations, .lifecycles)'
{"identity":"20308addd83e6c843f6955b713b5c470f68fafd787bb2805366953f2db82e322","namespaces":["org"],"schema":"writfold-vocabulary/1","unread":[],"whole":true}
$ writfold kb vocab --json | jq -c '.vocabulary.lifecycles[0].edges[]'
{"from":"active","needs":[],"to":"deprecated","way":"clean"}
{"from":"active","needs":[],"to":"retired","way":"past"}
{"from":"deprecated","needs":["gate:decommission"],"to":"retired","way":"clean"}
{"from":"planned","needs":[],"to":"active","way":"clean"}
```

`whole` is true when every file of the three directories read; with one that did not, `whole` is false and `unread` names it, so a reader knows that a kind it does not find may merely be unread. The `identity` begins with the `identity=` of the trailer. See [json](json.md#vocabulary-from-v0-6-0-dev-42).

- **Declared:** nothing new; the records are what the first two rungs judge.
- **Flagged:** by `kb vocab check`, and in `kb context ID` on the record asked about; `kb vocab check --since REV` also judges the changes made since a revision, such as a state set by hand.
- **Refused:** by the two writes of the rungs below, which is the only place a record is stopped.

### Citing the vocabulary

A decision can rely on a declaration, and notice when it moves. A `kind=vocab` citation names a kind, a relation or a lifecycle, or one part of it (`kind:service#field:criticality`, `lifecycle:service#state:deprecated`, `lifecycle:service#edge:deprecated->retired`, `relation:owned-by#end:to`), and pins it by the `def` digest of the normal form: a whole declaration by its description, what it inherits and its parts, a part by that part alone, so editing a kind's description does not move a citation of one of its fields (built in v0.6.0-dev.48, [#306](https://github.com/writfold-dev/writfold/issues/306); the strings are on [the grammar page](../writfold/vocabulary-grammar.md#citations)). `cite make` prints the token, and refuses a name nothing declares or a part it lacks, with what is near:

```text
$ writfold kb cite make --kind vocab id=lifecycle:service#edge:deprecated->retired
cite vocab:lifecycle:service#edge:deprecated->retired ⟦cite kind=vocab id=lifecycle:service#edge:deprecated->retired def=47373b7f74b3bb69 seen=2026-12-02T08:03Z⟧
# note: pinned to the vocabulary as it reads now
$ writfold kb cite make --kind vocab id=kind:sevice
writfold kb: refused: kind "sevice" is not declared; did you mean `kind:service`?
$ writfold kb cite make --kind vocab id=lifecycle:service#edge:active->retire
writfold kb: refused: lifecycle:service has no edge "active -> retire"; its edges are: active -> deprecated, active -> retired, deprecated -> retired, planned -> active
```

The decision to retire the service, written in `proposals/decision/2026-12-02-retire-quay-api/proposal.md`, holds that token, one of the field `kind:service#field:criticality` and one of the whole `lifecycle:service`. `kb uses` lists what cites a declaration, each row with the verdict its citation reads now, and `kb context` shows the declaration:

```text
$ writfold kb uses lifecycle:service#edge:deprecated->retired
decision proposal/2026-12-02-retire-quay-api [proposed] Retire the Quay API @proposals/decision/2026-12-02-retire-quay-api/proposal.md:3
  via: cites (cite) @proposals/decision/2026-12-02-retire-quay-api/proposal.md:9
  cites: lifecycle:service#edge:deprecated->retired [fresh] @proposals/decision/2026-12-02-retire-quay-api/proposal.md:9
# note: citations of lifecycle:service; a verdict is read from the vocabulary as it is now, and reliance that no citation names is not traced
$ writfold kb context kind:service
kind kind:service A deployed process with an API @.writfold/vocabulary/kinds/service.toml:2
  chain: service -> workload
  field: locator: string (from service)
  field: criticality: string (from service)
  lifecycle: service (from service)
  records: 1 asset record(s) are of this kind
  cited: 1 citation(s); writfold kb uses kind:service
```

`kb stale` judges the citation against the vocabulary as the KB has it, with no Git run and nothing stored. The words are the shipped ones; the decision is proved ([laws](../writfold/laws.md), law U: `gone` is said only of a directory read whole). When the lifecycle file is renamed with its body unchanged, the citation of the whole lifecycle and the citation of the edge both read `renamed` and name the new file's declaration (a part is found elsewhere only when exactly one other declaration has the same part, else it is `gone`); when the edge loses its `[needs]` line both read `changed`; when a file of the directory does not read, nothing is `gone`:

```text
$ writfold kb stale proposals
cite vocab:lifecycle:service#edge:deprecated->retired [renamed] at 541fdbee21c8 @proposals/decision/2026-12-02-retire-quay-api/proposal.md:9 !renamed→svc
cite vocab:lifecycle:service [renamed] at 541fdbee21c8 @proposals/decision/2026-12-02-retire-quay-api/proposal.md:11 !renamed→svc
$ writfold kb stale proposals
cite vocab:lifecycle:service#edge:deprecated->retired [changed] at 617ba5599f95 lifecycle:service#edge:deprecated->retired def 47373b7f74b3bb69 → 62fcb0b32b278084 @proposals/decision/2026-12-02-retire-quay-api/proposal.md:9 !changed
cite vocab:lifecycle:service [changed] at 617ba5599f95 lifecycle:service def 98e31b4ab735d83b → 1a1401f13d332061 @proposals/decision/2026-12-02-retire-quay-api/proposal.md:11 !changed
$ writfold kb stale proposals
cite vocab:lifecycle:service#edge:deprecated->retired [unverifiable] at e877fe59f7ba a file of .writfold/vocabulary/lifecycles did not read, so lifecycle:service may be in it @proposals/decision/2026-12-02-retire-quay-api/proposal.md:9 !unverifiable
cite vocab:lifecycle:service [unverifiable] at e877fe59f7ba a file of .writfold/vocabulary/lifecycles did not read, so lifecycle:service may be in it @proposals/decision/2026-12-02-retire-quay-api/proposal.md:11 !unverifiable
```

`kb lint --records` reports what never resolved, at the line and column of the value; `stale` reports what resolved once and has since changed. A name is not called undeclared while a file of its directory did not read:

```text
$ writfold kb lint --records
error[ref.undefined]: kind "servce" is not declared
  --> proposals/decision/2026-12-02-retire-quay-api/proposal.md:10:48
   |
10 | …judged by: ⟦cite kind=vocab id=kind:servce#field:criticality def=a6d62c7cfdb898ec seen=2026-1…
   |                                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ no .writfold/vocabulary/kinds/servce.toml
   |
   = help: did you mean `kind:service`?
```

A part its declaration lacks is `ref.undefined` with the parts it has in a note, an `id` that is not a reference or a `def` that is not 16 hexadecimal digits is `value.form`, and two declarations answering one name is `ref.ambiguous`. A vocabulary citation that is not `fresh` grounds nothing: a checklist row never takes it as evidence.

- **Declared:** nothing; a citation is written in a record, by `cite make`.
- **Flagged:** by `kb stale` (five words) and, for a reference that never resolved, `kb lint --records`.
- **Refused:** `cite make` of a name or part that is not declared. No write of a record is refused by a citation.

### Asking in these words

Built in v0.6.0-dev.49 ([#311](https://github.com/writfold-dev/writfold/issues/311), [#314](https://github.com/writfold-dev/writfold/issues/314); [RFC](../rfcs/2026-12-02-kb-queries-in-ontology-terms.md)). The records are only as useful as the questions that reach them. `kb find --where EXPR` lists the **asset records** an expression holds of, in the words the vocabulary declares. The output below is from the v0.6.0-dev.49 binary in a scratch KB of the shape above: a `service` with the typed fields `latency_budget_ms` and `criticality`, a `database`, and a `postgres-database` that is a `database`; two services, a postgres database and a planned database; `harbor-api` depends on `harbor-db` and is `owned-by` the `team-quay` of a relationship file whose end is no record in this KB.

An expression is clauses separated by spaces, and every clause must hold. A clause is an atom, with `!` before it to negate it:

| Atom | Holds of a record that |
|---|---|
| `is:KIND` | has that kind **or a kind below it** (`is_a`) |
| `kind:KIND` | has that kind as written, nothing below it |
| `state:S` or `state:S,T` | is in one of those states (its lifecycle word) |
| `out:REL` or `out:REL=ID` | has a live link out over the relation, or to that record |
| `in:REL` or `in:REL=ID` | has a live link in, or from that record |
| `has:KEY` | has a value for the key, as a `required` key is read |
| `KEY=V`, `KEY<=N`, `KEY>=N`, `KEY<N`, `KEY>N` | has a field of that value; the orders need an integer |
| `fit:fits`, `fit:misfit`, `fit:untyped`, `fit:free` | [fits the vocabulary](#rung-3-the-knowledge-base), or not, as `kb vocab check` says, counted relations included |

From v0.6.0-dev.55 ([#340](https://github.com/writfold-dev/writfold/issues/340)) these atoms read a record exactly as the vocabulary does, and Lean proves the two readers agree: a link is **live** unless its status is `closed`, `retired` or a final state of its relation's lifecycle (as [counted relations](vocabulary.md#counted-relations) count), a key is there as a `required` key is (a non-blank string, a number or a list with a string; `[]`, an object, `null` and an undeclared `true` or `false` are not), and `fit:` includes the counts. Before, a gate built on `out:` treated a closed link as a use, and `has:owner` held of `"owner": []`. From v0.6.0-dev.60 ([#343](https://github.com/writfold-dev/writfold/issues/343)) a link's `from` names the same record for both: a record's ID, else another name (an `aliases` entry or the `locator`) of exactly one record. A link written from a name two records answer to is neither's: while it is live, `out:` and the count are undecided for each.

```text
$ writfold kb find --where 'is:database'
asset harbor-db [active] harbor-db @inventory/assets/harbor-db.json:1
  via: postgres-database is a database @.writfold/vocabulary/kinds/postgres-database.toml:2
asset ledger-db [planned] ledger-db @inventory/assets/ledger-db.json:1 !vocab=unknown
  via: kind database @.writfold/vocabulary/kinds/database.toml:2
# coverage=complete records=6/6 shown=2 omitted=0 matched=2 undecided=0 kb=f671ebd91f3c index=rebuilt cursor=none q=177efd881bdf
```

The subkind is found, and the `via:` line says why: the declaration that made the record match, with its line. A row is shown only when every clause is met, so every row is a witness. A comparison is on the type the file has: `"250"` is not `250`, an integer has no text order, and a missing value is no match.

```text
$ writfold kb find --where 'is:service latency_budget_ms<=500 criticality=high'
asset harbor-api [active] harbor-api @inventory/assets/harbor-api.json:1
  via: kind service @.writfold/vocabulary/kinds/service.toml:2
# coverage=complete records=8/8 shown=1 omitted=0 matched=1 undecided=0 kb=7fb7f4fee928 index=fresh cursor=none q=…
$ writfold kb find --where 'latency_budget_ms="250"'
# coverage=complete records=8/8 shown=0 omitted=0 matched=0 undecided=0 answer=none kb=7fb7f4fee928 index=fresh cursor=none q=fa3a8ef9ef77
```

Nothing shown is not always "none". "No service has an owner link" is true only of links Writfold can see. Here `harbor-api` is `owned-by` something that is no record in this KB, so whether it has an owner is not told, and it is counted, not shown and not dropped:

```text
$ writfold kb find --where 'is:service !out:owned-by'
asset quay-worker [active] quay-worker @inventory/assets/quay-worker.json:1
  via: kind service @.writfold/vocabulary/kinds/service.toml:2
# note: 1 record(s) could not be decided and are not shown
# coverage=partial records=8/8 shown=1 omitted=0 matched=1 undecided=1 kb=7fb7f4fee928 index=fresh cursor=none q=d4a19473fc2a
```

`undecided=1` makes the answer partial (exit 2). The trailer prints `answer=none` only when nothing matched, every file was read, and nothing was undecided (exit 0, as in the `"250"` query above); when nothing is shown and something is undecided, or a record file did not parse, it prints `answer=unknown reason=undecided` or `reason=incomplete` and exits 2. A negation keeps a doubt a doubt: `!is:database` of a record whose kind file did not read is undecided, not a match. These words are the proved [law U and law V](../writfold/laws.md) (`query::holds`, `negate`, `matched` and `any`).

A name that nothing declares is refused before any query runs, with its column and the nearest declared names:

```text
$ writfold kb find --where 'is:databse'
writfold kb: --where, column 4: kind "databse" is not declared (declared: cluster, database, postgres-database or service); did you mean `database`?
```

`kb delta --since REV --where EXPR` limits the records that changed since REV to those that match now. After the tag `before`, one commit added `audit-db` (a postgres database), changed `quay-worker` and added a note: A REV that is not in this clone is `unknown` (`reason=history-not-local`, exit 2), never "nothing changed":

```text
$ writfold kb delta --since before --where 'is:database'
delta audit-db [added] asset @inventory/assets/audit-db.json
  via: postgres-database is a database @.writfold/vocabulary/kinds/postgres-database.toml:2
# note: 1 changed path(s) are not asset records now and were not judged
# note: compared with before (f671ebd91f3c5a9f29312bfc7c8374c33bf56d5c)
# note: commits made since the base are included, whoever made them; a delta says what differs, not who wrote it
# coverage=complete records=8/8 shown=1 omitted=0 changed=3 matched=1 undecided=0 kb=7fb7f4fee928 index=fresh cursor=none q=ad58eafb9fe8
$ writfold kb delta --since 0000000000000000000000000000000000000000 --where is:database
# note: 0000000000000000000000000000000000000000 is not in this clone: what changed since it cannot be told
# coverage=partial records=8/8 shown=0 omitted=0 answer=unknown reason=history-not-local matched=0 undecided=0 kb=7fb7f4fee928 index=fresh cursor=none q=f12193e5d2db
```

`find --where` is its own listing: it takes no text and no `--kind`, `--project`, `--limit`, `--signatures` or `--context`. Without `--where`, `find` is exactly what it was. `is:`, `kind:`, a field and `fit:` need a vocabulary that declares what they name; `state:`, `has:`, `out:` and `in:` of the [built-in link types](vocabulary.md) do not. `@record` (the record a gate is bound to) is not built. The grammar is [on the reference page](../writfold/vocabulary-grammar.md#queries), and the JSON is [in the JSON guide](json.md#queries-from-v060-dev49).

## Rung 4: guardrails

A guardrail turns a judgment into something that holds without anyone remembering to ask. Three are built.

**A gate over the vocabulary.** A mechanical gate whose command is `kb vocab check` and whose scope covers the vocabulary and the inventory. Its receipt goes `stale` as soon as either moves ([gates](gates.md), [the recipe](vocabulary.md#keeping-the-kb-conforming-a-gate)):

```toml
# .writfold/gates/vocabulary.toml
schema = "writfold-gate/1"
id = "vocabulary"
version = 1
class = "mechanical"
timeout_seconds = 120
argv = ["writfold", "kb", "vocab", "check"]
scope = [".writfold/vocabulary/**", "inventory/**"]
description = "every asset and relationship fits the declared vocabulary"
```

```text
$ writfold kb gate run vocabulary --run RUN --repo .
gate vocabulary [satisfied] mechanical pass exit=0 at ladder-kb@044819455b2e scope=8be84e4307f2 paths=14 @runs/RUN/gates/vocabulary-….json:1
```

**A gate on a change.** The `[needs]` entry of the lifecycle names a gate that must have passed for this record before the change is taken:

```toml
# .writfold/gates/decommission.toml
schema = "writfold-gate/1"
id = "decommission"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["true"]
scope = ["inventory/**"]
description = "the service has been switched off"
```

```text
$ writfold kb status quay-api --set active
asset quay-api [active] Quay API @inventory/assets/quay-api.json:6
$ writfold kb status quay-api --set deprecated
asset quay-api [deprecated] Quay API @inventory/assets/quay-api.json:6
$ writfold kb status quay-api --set retired
writfold kb: refused: deprecated -> retired of quay-api needs gate decommission passed for it: no receipt of this run is about it; next: writfold kb gate run decommission --record quay-api
$ writfold kb gate run decommission --record quay-api --run RUN --repo .
gate decommission [pass] mechanical pass exit=0 record=quay-api@8d9fc6c23fcc @runs/RUN/gates/decommission-….json:1
$ writfold kb status quay-api --set retired
asset quay-api [retired] Quay API @inventory/assets/quay-api.json:6
```

- **Declared:** a gate, and the edge that needs it.
- **Flagged:** a gate whose receipt is `stale` or `failed`; `kb vocab check --since` for a hand edit across a gated edge.
- **Refused:** the change across the edge, with the command that would allow it ([gated edges](vocabulary.md#gated-edges)). A receipt about another record, or about this one before its file changed, does not count.

**A query as a gate** (built in v0.6.0-dev.50, [#316](https://github.com/writfold-dev/writfold/issues/316) to [#319](https://github.com/writfold-dev/writfold/issues/319); [RFC](../rfcs/2026-12-02-ontology-guardrails.md)). A rule in the vocabulary's words is a query with an expectation: `find --where EXPR --expect none` holds only when the whole KB was read and no record matches, and `--expect some` holds when a record matches. The gate runs it, so the receipt, its scope and its staleness are the gate's. The rule "every service runs on a cluster":

```toml
# .writfold/gates/hosted.toml
schema = "writfold-gate/1"
id = "hosted"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["writfold", "kb", "find", "--where", "is:service !in:hosts", "--expect", "none"]
scope = [".writfold/vocabulary/**", "inventory/**"]
description = "every service runs on a cluster"
```

```text
$ writfold kb find --where 'is:service !in:hosts' --expect none
# coverage=complete records=10/10 shown=0 omitted=0 matched=0 undecided=0 answer=none expect=holds kb=8410af1aecd2 index=rebuilt cursor=none q=754a933b6777
$ writfold kb gate run hosted --run RUN --repo .
gate hosted [satisfied] mechanical pass exit=0 at kb@8410af1aecd2 scope=bbd175e62b4a paths=14 @runs/RUN/gates/hosted-….json:1
```

A service nobody hosts is a witness. The rows are the matches, the trailer says `expect=violated`, and the exit is 2, so the gate fails:

```text
$ writfold kb find --where 'is:service !in:hosts' --expect none
asset harbor-cron [planned] Harbor cron @inventory/assets/harbor-cron.json:6
  via: kind service @.writfold/vocabulary/kinds/service.toml:2
# coverage=complete records=12/12 shown=1 omitted=0 matched=1 undecided=0 expect=violated kb=8410af1aecd2+dirty:2 index=fresh cursor=none q=754a933b6777
$ writfold kb gate run hosted --run RUN --repo .
gate hosted [failed] mechanical fail exit=2 at kb@8410af1aecd2+dirty:1 scope=02339e8892b0 paths=15 @runs/RUN/gates/hosted-….json:1 !failed
```

A record file that did not read leaves the answer unknown, never `holds`: "none" is told only of a whole scan.

```text
$ writfold kb find --where 'is:service !in:hosts' --expect none
# note: a record file did not read or the index is behind, so none is not told
# coverage=partial records=15/16 shown=0 omitted=0 answer=unknown reason=incomplete matched=0 undecided=0 expect=unknown unreadable=1 kb=8410af1aecd2+dirty:6 index=refreshed:1 cursor=none q=754a933b6777
```

To make a rule about one record, write `@record`: it is the record a gate run is bound to (`gate run NAME --record ID`). The command finds the ID in the environment variable `WRITFOLD_RECORD`, which `gate run --record` sets for it and no other run does; `find` replaces `@record` with it before it reads the expression. Outside such a run `@record` is a usage error.

```toml
# .writfold/gates/decommission.toml
schema = "writfold-gate/1"
id = "decommission"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["writfold", "kb", "find", "--where", "out:depends-on=@record !state:retired", "--expect", "none"]
scope = [".writfold/vocabulary/**", "inventory/**"]
description = "nothing that is still in service depends on this record"
```

```text
$ writfold kb gate run decommission --record harbor-db --run RUN --repo .
gate decommission [fail] mechanical fail exit=2 record=harbor-db@5dd00e48fda0 @runs/RUN/gates/decommission-….json:1
$ writfold kb gate run decommission --record harbor-api --run RUN --repo .
gate decommission [pass] mechanical pass exit=0 record=harbor-api@1d5bf47bf167 @runs/RUN/gates/decommission-….json:1
$ writfold kb find --where 'out:depends-on=@record' --expect none
writfold kb: --where, column 5: `@record` needs a record: run it as a gate with `gate run NAME --record ID`
```

The pass for `harbor-api` is about `harbor-api`; `harbor-db`'s failure stands, and a lifecycle edge that needs `gate:decommission` for `harbor-db` is still refused. The whole run is [`recipes/guardrail-gate.sh`](recipes/guardrail-gate.sh), which the test suite runs.

`kb lint` reads the gates a lifecycle names and the queries a gate runs, in files only:

```text
$ writfold kb lint
warning[policy.unbound-subject]: gate `hosted` never sees the record: a pass for one record would let
                              another through
 --> .writfold/vocabulary/lifecycles/guarded.toml:8:25
  |
8 | "active -> retired" = ["gate:hosted", "gate:decomission"]
  |                         ^^^^^^^^^^^ owed on an edge
  |
  = help: name `@record` in its `find --where` argv, or read $WRITFOLD_RECORD in its command;
          .writfold/gates/hosted.toml must be about the record it guards

error[ref.undefined]: lifecycle `guarded` owes gate `decomission`, which is not defined
 --> .writfold/vocabulary/lifecycles/guarded.toml:8:40
  |
8 | "active -> retired" = ["gate:hosted", "gate:decomission"]
  |                                        ^^^^^^^^^^^^^^^^ no .writfold/gates/decomission.toml in the KB root or the repository
  |
  = help: did you mean `decommission`?
```

A gate whose argv is `find --where EXPR` has its expression checked against the vocabulary at the line of the `argv` item (`ref.undefined` for a kind, relation or field nothing declares, `value.form` for text that is not an expression). The warning for a gate that never sees its record is `policy.unbound-subject`; a warning fails `kb lint` only with `--deny-warnings`.

## Where each claim is exercised

Each built claim of this page, the release it shipped in, and the executable check that runs it on every `cargo test` (the unit gate), unless marked otherwise. A recipe under [`recipes/`](recipes/) is a shell script a test runs on the built binary.

| Claim | Shipped | Exercised by |
|---|---|---|
| Kinds, relations and lifecycles declared, flagged and refused on write | dev.42 | `crates/writfold-kb/tests/vocab_files.rs`, `vocab_writes.rs`, `vocab_status.rs`; recipe [`vocabulary-gate.sh`](recipes/vocabulary-gate.sh) (`apps/writfold/tests/kb_vocabulary_gate_recipe.rs`) |
| `is_a`, `[field.*]` with inherited constraints, namespaces | dev.44 | `vocab_subkinds.rs`, `vocab_decl_tables.rs`, `vocab_sema.rs` |
| `each_from`: a count over distinct live ends, unknown when a file did not read | dev.45 | `vocab_counted.rs`; the "incomplete" and "a graph that conforms" stages of [`ontology-journey.sh`](recipes/ontology-journey.sh) |
| `[needs]`: a change across a gated edge needs a current pass about the record | dev.46 | `vocab_gated.rs`, `vocab_since.rs`; the guarded retirement stage of the journey |
| `kb vocab --json`, the normal form | dev.47 | `vocab_normal.rs` |
| The grammar reference agrees with the reader | dev.47 | `vocab_grammar.rs` |
| The Rust sema agrees with Lean's `check` on shared cases | dev.47 | `vocab_wf_cases.rs`; the quality gate's `wf-cases` step |
| `kind=vocab` citations and `kb stale` over them | dev.48 | `vocab_cite.rs`; the drift stage of the journey |
| `find --where`, `delta --where` | dev.49 | `find_where.rs`, `matching/expr_tests.rs`; the witnesses stage of the journey |
| `context --rel`, `impact --rel`, `kb path` | dev.49 | `walk_rel.rs` |
| `kb vocab next` | dev.49 | `vocab_next.rs` |
| `find --where … --expect`, `@record`, a query as a gate, the lint of guardrails | dev.50 | `guardrails.rs`; recipe [`guardrail-gate.sh`](recipes/guardrail-gate.sh) (`kb_guardrail_gate_recipe.rs`) |
| `[invariants]` on a lifecycle | dev.50 | `vocab_invariants.rs` |
| A plan step's premise, pinned at `plan advance` and read `!stale` when the record moves | dev.52 | `plan_premise.rs`; the premise stage of the journey ([guide](ontology-journey.md#3-the-plan-and-its-premise)) |
| The structural part compared with SHACL Core on 31 cases | dev.53 (fixture) | [`fixtures/vocabulary-interop/`](../../fixtures/vocabulary-interop/README.md), replayed by `scripts/vocabulary-interop`: a developer fixture, **not** run by `cargo test` or any gate; last recorded on the v0.6.0-dev.52 release |

Test files are under `crates/writfold-kb/tests/` unless a path says otherwise.

## What is Writfold's own, and what is proved

- **The syntax is a subset of TOML 1.0**, one reader for every definition file under `.writfold/` ([L0 of the grammar](../writfold/vocabulary-grammar.md#l0-the-toml-subset)): no inline tables, arrays of tables, booleans, floats or dates, and tables only where a schema names them. Every file it accepts is meant to be valid TOML, so any TOML tool reads a vocabulary; what the subset refuses is listed there.
- **The meaning is Writfold's**: law V (`free`, `fits`, `misfit`, `untyped`, and "conforms" only when the universe was read whole), law T (a lifecycle's changes and the gates they need) and law U (what was left over). The key names are borrowed (`type`, `minimum`, `maximum`, `enum` from JSON Schema; `is_a`, `required` from LinkML), the semantics is not: the [standards map](../writfold/vocabulary-grammar.md#the-standards-map) gives each construct's standard reading or says it is Writfold only.
- **Proved in Lean**: the decisions. The kernels `vocab::*`, `query::*`, `life::*`, `walk::chain`, `verdict::declared`, `pin::revision` and `plan::premise::stale` are extracted from the shipped Rust and proved to implement the laws ([assurance](assurance.md), [laws](../writfold/laws.md)); `Calculus.Ontology.check` is proved sound and complete for `WF` in Lean, and from v0.6.0-dev.56 the checker `ontology::check` that `kb lint` and `kb vocab check` run is proved to return its faults ([#331](https://github.com/writfold-dev/writfold/issues/331)).
- **Tested, not proved**: reading the files (the TOML reader, the declaration readers, the semantic passes that report faults at a line), gathering the facts a kernel judges, rendering, and the index. From v0.6.0-dev.56 the semantic passes say the proved checker's faults at their places ([#336](https://github.com/writfold-dev/writfold/issues/336)); that rendering, and the errors and warnings outside `WF`, are tested: on 29 shared cases with Lean's `check` and on generated vocabularies.
- **Standards**: nothing reads RDF, SHACL, OWL or LinkML. From v0.6.0-dev.54 `kb export` writes the structural part as RDFS and SHACL Core and the records as a data graph, with a manifest of what it sets out and leaves over ([export](export.md), [#330](https://github.com/writfold-dev/writfold/issues/330)); it is derived and never read back. The fixture above compares answers with a pinned SHACL validator on its cases, with hand-written and with exported graphs, and proves nothing about other inputs. The vocabulary files and `find --where` are closed at what v0.6.0-dev.52 reads, under the [growth rule](../writfold/vocabulary-grammar.md#the-growth-rule).

## What is not built

Everything below is **planned**; none of it acts in v0.6.0-dev.52, and the commands in these lists are not on the binary. They are accepted designs, each with its issues:

- **Premises on a gate** ([#326](https://github.com/writfold-dev/writfold/issues/326), dev.56) and **adopting a moved premise on the record** ([#327](https://github.com/writfold-dev/writfold/issues/327), dev.57); the [journey RFC](../rfcs/2026-12-02-knowledge-journey-completion.md). A plan step's own premise is built (above).
- **Import and other export targets** (JSON Schema, LinkML, JSON-LD) wait for a named consumer ([#337](https://github.com/writfold-dev/writfold/issues/337), Later); the RDFS and SHACL Core export is built in v0.6.0-dev.54 ([export](export.md)).
- **The rest of the worked journey**, stages 3 to 9 of the [journey RFC](../rfcs/2026-12-02-knowledge-journey-completion.md) (gate premises, adoption, the standards cases inside it, and what depends on them): [#286](https://github.com/writfold-dev/writfold/issues/286), dev.57.
- **Typed mentions of the vocabulary** ([RFC](../rfcs/2026-12-02-ontology-citations.md), Later): `kind:service` written in prose, unpinned and inferred. Citations of the vocabulary are [built](#citing-the-vocabulary); a bare word is still never a reference.
- **A guard rule that requires a query gate** is the existing `require = ["gate:<id>"]`; its recipe is not yet run by the test suite.
- **`[needs]` values other than `gate:<id>`**, and counts above one: see [what is not built](vocabulary.md#what-is-not-built) in the vocabulary guide.
- The website describes none of this until the verbs are exercised on `main`.
