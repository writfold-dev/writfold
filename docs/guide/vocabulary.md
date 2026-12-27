# Your vocabulary: kinds, relations and lifecycles

> **Status:** built in v0.6.0-dev.42 ([RFC](../rfcs/2026-11-30-user-vocabulary.md), [#259](https://github.com/writfold-dev/writfold/issues/259)). The three definition files, `kb lint`, `kb vocab` and `kb vocab check` and the flags on reads are #276; the refusals of `record link`, the new `record asset` and the check of catalog rows are #277; `status --set` along a lifecycle and `vocab check --since REV` are #278; `kb init --example vocabulary` and the gate recipe are #279. The decisions are proved in Lean (law V and law T over a table, [laws](../writfold/laws.md)); reading the files, finding a record's words and printing are tested. From v0.6.0-dev.44 the files may also hold `is_a`, `[field.<key>]` tables, `each_from` and a `[needs]` table ([#290](https://github.com/writfold-dev/writfold/issues/290)), and [`kb lint` and `kb vocab check` catch the obvious mistakes in them](#mistakes-writfold-catches) ([#291](https://github.com/writfold-dev/writfold/issues/291)); `is_a`, `[field.<key>]` and subdirectories judge records from [subkinds and typed fields](#subkinds-and-typed-fields) and [namespaces](#namespaces) on; `each_from` judges records from v0.6.0-dev.45 ([counted relations](#counted-relations), [#284](https://github.com/writfold-dev/writfold/issues/284)); `[needs]` gates a state change from v0.6.0-dev.46 ([gated edges](#gated-edges), [#285](https://github.com/writfold-dev/writfold/issues/285), [#295](https://github.com/writfold-dev/writfold/issues/295)). `kb vocab --json` prints the [normal form](../writfold/vocabulary-grammar.md#the-normal-form) from v0.6.0-dev.47 ([#296](https://github.com/writfold-dev/writfold/issues/296)). What is not built is [listed at the end](#what-is-not-built) and labelled planned. `find --where --expect`, `@record` and the lint of gates named in `[needs]` and of query gates are built in v0.6.0-dev.50 ([#317](https://github.com/writfold-dev/writfold/issues/317), [#318](https://github.com/writfold-dev/writfold/issues/318); `vocab check --since` reads a hand-written receipts list, [#322](https://github.com/writfold-dev/writfold/issues/322)).

A team has its own words: a `service` and a `cluster`, `hosts` and `owns-contract`, `planned` and `retired`. An asset's `kind` and a relationship's `type` have always been free text. This page is how to **declare** those words in three small TOML files, what Writfold then **flags** when it reads a record that does not fit, and what it **refuses** to write. Declaring is optional: a KB with no `.writfold/vocabulary/` directory behaves exactly as before.

- A **kind** is the team's word for what an asset is (`service`, `database`).
- A **relation** is the team's word for a link between two assets (`hosts`, `depends-on`), with the kinds it may join.
- A **lifecycle** is the states a kind of asset moves through and the changes between them.

All three are definitions, not records. They live in Git text under the KB root, one file per name, and nobody has to commit them to use Writfold.

The same words in order, as four rungs (taxonomy, ontology, knowledge base, guardrails), each with what it declares, flags and refuses, on one worked domain: [the ontology ladder](ontology-ladder.md).

The exact grammar of the three files, of the records they judge and of what is planned next is the reference page [the vocabulary grammar](../writfold/vocabulary-grammar.md); each block there is marked shipped or planned.

`writfold kb vocab fmt --stdout` prints the whole vocabulary [on one page](vocabulary-language.md), and `writfold kb vocab help` prints how to read it.

## Try it

`kb init --example vocabulary` writes an editable example, create-new, never committing:

```text
$ writfold kb init --example vocabulary
wrote inventory/assets/.gitkeep
wrote .writfold/vocabulary/kinds/service.toml
wrote .writfold/vocabulary/kinds/database.toml
wrote .writfold/vocabulary/kinds/cluster.toml
wrote .writfold/vocabulary/relations/hosts.toml
wrote .writfold/vocabulary/relations/depends-on.toml
wrote .writfold/vocabulary/lifecycles/service.toml
wrote .gitattributes
# note: the kinds, relations and lifecycle are an example: these files are yours to edit or delete; delete the directory and nothing is judged again
# note: next: writfold kb checkpoint --new-run --project NAME --task TEXT --note TEXT
# note: written to the work tree; commit it to share it
# coverage=complete wrote=8 kept=0 dry_run=false
$ writfold kb lint
# coverage=complete files=6 clean=6 invalid=0 errors=0 warnings=0
```

The rest of the page uses that KB (an invented `harbor` estate). The files are yours after `init`.

## The three files

Each file is flat TOML with a `schema`, and its name is its stem: `kinds/service.toml` declares the kind `service`.

```toml
# .writfold/vocabulary/kinds/service.toml
schema = "writfold-asset-kind/1"
kind = "service"
description = "A deployed process with an owner and an API"
lifecycle = "service"
required = ["owner", "locator"]
```

`lifecycle` names a lifecycle file; the kind's state word then takes that lifecycle's states. `required` lists keys a record of this kind must carry with a non-empty value (presence only, no types).

```toml
# .writfold/vocabulary/relations/hosts.toml
schema = "writfold-relation/1"
relation = "hosts"
description = "The cluster a service or a database runs on"
from = ["cluster"]
to = ["service", "database"]
```

`from` and `to` list the kinds at each end. Write no key for "any kind"; an empty list is a fault. A relation may also name a `lifecycle` for the relationship's `status`.

From v0.6.0-dev.90 ([#941](https://github.com/writfold-dev/writfold/issues/941)) a relation may say its ends as pairs instead. `from` and `to` are two independent lists, so a relation that joins repositories to repositories and services to services would also take a service to a repository:

```toml
schema = "writfold-relation/1"
relation = "depends-on"
description = "What a repository or a service needs to work"
pairs = ["repo -> repo", "service -> service"]
```

A link fits when some pair takes both ends (the kind of the pair or one below it). `pairs` is written instead of `from` and `to`, and the two ends are one place, `ends`. An end whose kind cannot be told leaves the place `untyped`, unless the other end fits no pair, which is a misfit. `record link` refuses both. `each_from` asks every asset of a left kind. A `#end:from` or `#end:to` citation does not resolve on such a relation.

```toml
# .writfold/vocabulary/relations/depends-on.toml
schema = "writfold-relation/1"
relation = "depends-on"
description = "A service needs another service or a database to work"
from = ["service"]
to = ["service", "database"]
```

`depends-on` is one of the ten built-in relation types; a file named for a built-in type **types that type**, so it is listed once, as declared (`relations=2+10` in the trailer below counts the declared and the built-in ones). The other built-in types (`owned-by`, `deploys`, `monitors` and the rest) stay allowed with any kind at either end until a file speaks of them.

```toml
# .writfold/vocabulary/lifecycles/service.toml
schema = "writfold-lifecycle/1"
lifecycle = "service"
states = ["planned", "active", "deprecated", "retired"]
edges = ["planned -> active", "active -> deprecated", "deprecated -> active", "deprecated -> retired"]
past = ["active -> retired"]
final = ["retired"]
```

`edges` are the changes anyone may make with one command. `past` are changes taken **only on the record**: they need a reason (below). An edge in both is taken either way. `final` states have no way out, whatever the file lists. A state twice, an edge that names no state, an edge from a state to itself and an edge out of a final state are faults that `kb lint` reports at their line.

These files are read from the KB root only, never from a code repository's `.writfold/`.

## The keys the next releases use

Four more keys are read and checked from v0.6.0-dev.44. `is_a` and `[field.<key>]` also judge records from that release ([subkinds](#subkinds-and-typed-fields) below); `each_from` also judges records from v0.6.0-dev.45 ([counted relations](#counted-relations)); `[needs]` gates a state change from v0.6.0-dev.46 ([gated edges](#gated-edges)). Before that release writing it judged no record; it still lets `kb lint` find your mistakes first.

```toml
# .writfold/vocabulary/kinds/service.toml
schema = "writfold-asset-kind/1"
kind = "service"
description = "A deployed process with an owner and an API"
is_a = "workload"

[field.latency_budget_ms]
type = "integer"
minimum = 0
maximum = 60000

[field.criticality]
type = "string"
enum = ["low", "medium", "high"]
```

- **`is_a`** names the kind this one is a subkind of. **`[field.<key>]`** declares a key's `type` (`string`, `integer` or `boolean`) and, optionally, `minimum` and `maximum` (integers only), `enum` (the values it may take), `format` (strings only), `nullable`, `items` (lists) and `to` (refs).
- **`each_from`** in a relation file is `"one"`, `"some"` or `"at-most-one"`: how many distinct targets a record of the `from` kinds has over the relation ([counted relations](#counted-relations)).
- **`[needs]`** in a lifecycle file maps an edge, quoted, to what must hold before that change:

```toml
# .writfold/vocabulary/lifecycles/service.toml
schema = "writfold-lifecycle/1"
lifecycle = "service"
states = ["planned", "active", "deprecated", "retired"]
edges = ["planned -> active", "active -> deprecated", "deprecated -> retired"]
final = ["retired"]

[needs]
"deprecated -> retired" = ["gate:decommission"]
```

The files are still TOML, now with standard `[table]` headers, quoted keys and `true`/`false` in the kind and lifecycle schemas only. Every other definition file keeps refusing tables. An older binary refuses these keys and tables as unknown, so for it a file that uses them is unread and its places are `untyped` (nothing is judged `fits` on a guess); roll the binary out before the files.

## Subkinds and typed fields

Built in v0.6.0-dev.44 ([#283](https://github.com/writfold-dev/writfold/issues/283)). A kind with `is_a = "workload"` is a subkind of `workload`:

- a relation whose `from` or `to` lists `workload` takes an asset of any kind below it;
- an asset of the subkind is also judged against each ancestor's `required` and `[field.*]` tables, and its state word against the lifecycle of the nearest kind above it that names one (a subkind that names a different lifecycle than an ancestor is a `value.conflict` for `kb lint`);
- a chain that does not read to a root (a loop, a parent that is not declared, or one whose file did not read) leaves the asset `untyped`, never a misfit.

A `[field.<key>]` table gives the key a `type`. A record that has the key is judged: its value must be that type, an integer inside `minimum` and `maximum`, a string among the `enum`. Nothing is converted: `"5"` is not an integer, `1.5` is not an integer, and `null` is no type unless the field says `nullable = true`. A record without the key is not judged by the field (a missing key is the job of `required`). 

Two keys say more (from v0.6.0-dev.90, [#939](https://github.com/writfold-dev/writfold/issues/939)):

```text
[field.expires]
type = "string"
format = "date"       # "date" | "datetime" | "duration"; strings only
nullable = true       # any type; default false
```

`format` holds the form of the text: `date` is `YYYY-MM-DD`, `datetime` is `YYYY-MM-DDTHH:MM:SSZ`, `duration` is `<N>d` or `<N>h`. Only the form is judged: no clock is read, so a date that has passed still fits. With `enum` too, the text must meet both. `nullable = true` lets the value be `null`; it changes nothing about presence, so `null` never meets `required`, and `kb lint` warns when `required` names a nullable field.

A list and a field that names an asset (from v0.6.0-dev.90, [#940](https://github.com/writfold-dev/writfold/issues/940)):

```text
[field.tags]
type = "list"
items = "string"        # "string" | "integer" | "boolean" | "ref"
enum = ["frontend", "backend"]

[field.steward]
type = "ref"
to = ["team"]           # kind names, as a relation's `to`; no key means any asset
```

A list's value is an array and every item is of `items`; `enum`, `format`, `minimum`, `maximum` and `to` speak of each item. An empty array fits, one bad item is a misfit and the line names it, and `[null]` is a misfit whatever `nullable` says (that is about the field). For `required` and `has:`, a list key is there when its array is not empty.

A `ref` is read as a relationship's end is: an ID, else another name of exactly one asset. A kind under `to` fits and another kind is a misfit. Text that names no asset here, another name of two, or a kind that cannot be told is `untyped`, so a write of it is refused. A ref is checked and not walked: `context`, `impact`, `path`, `out:` and `in:` do not follow it. `--field` gives a ref as `steward:string=NAME`; it gives no list.

With the example's service kind extended:

```text
$ writfold kb vocab
kind infra/queue [declared] A message queue assets=1 is_a=workload required[workload]=owner @.writfold/vocabulary/kinds/infra/queue.toml:2
kind service [declared] A deployed process with an owner and an API assets=1 lifecycle=service required=locator fields=latency_budget_ms:integer,criticality:string,locator:string is_a=workload required[workload]=owner @.writfold/vocabulary/kinds/service.toml:2
kind workload [declared] Anything that runs assets=0 required=owner @.writfold/vocabulary/kinds/workload.toml:2
...
$ writfold kb vocab check
asset harbor-api [active] Harbor API @inventory/assets/harbor-api.json:1 !vocab=misfit
  vocab: field "latency_budget_ms" of kind service takes an integer from 0 to 60000, and this asset has 90000 @.writfold/vocabulary/kinds/service.toml:8
  vocab: field "criticality" of kind service takes one of "low", "medium", "high", and this asset has "urgent" @.writfold/vocabulary/kinds/service.toml:13
# coverage=complete records=2/2 shown=1 omitted=0 vocabulary=misfit judged=2 fits=1 misfit=1 untyped=0 free=0 identity=4e9cf07ff619 kb=none index=rebuilt cursor=none q=343ca7b2744f
```

The `required[workload]=owner` text says which ancestor a requirement came from. The place a misfit cites is the field's table in the kind file. `false` counts as a value for a key a field declares, so `required = ["live"]` is met by `"live": false` (before, a boolean read as absent for every key). A bound that no integer can meet across a kind and its parent (a `minimum` above the parent's `maximum`) is a warning (`value.unmeetable`), and a field a subkind redeclares keeps its parent's type and `format`, takes only values of the parent's `enum`, and allows `null` only where the parent does. It keeps a list's `items`, and its `to` kinds are under the parent's.

## Counted relations

Built in v0.6.0-dev.45 ([#284](https://github.com/writfold-dev/writfold/issues/284)). `each_from` in a relation file asks every asset of the relation's `from` kinds (a subkind counts, through `is_a`; a relation with no `from` asks every asset, and `kb lint` warns about it; a link whose `from` is another name of the asset counts for the asset, from v0.6.0-dev.46) for a number of distinct targets:

| `each_from` | the asset must have | a misfit when |
|---|---|---|
| `"one"` | exactly one end | there are none, or two different ends |
| `"some"` | at least one end | there are none |
| `"at-most-one"` | no second end | there are two different ends |

```toml
# .writfold/vocabulary/relations/owned-by.toml
schema = "writfold-relation/1"
relation = "owned-by"
description = "The team answerable for a service"
from = ["service"]
to = ["team"]
each_from = "one"
```

The ends of an asset are its relationship records of that type with it as `from`, counted by the distinct target they resolve to: two links to one team are one owner. A link does not count when its status is `closed` or `retired`, or a `final` state of the relation's lifecycle. Every other status counts, including `disputed` and `inferred`.

The answer follows the same rule as every place of the vocabulary. Two different ends are a misfit even when some relationship file did not read, because they are a witness. No end, or one end where `"one"` also needs no other, is only certain when every relationship file read and every end resolved to an asset; otherwise the asset is `untyped` (`vocab=untyped`), never a misfit.

```text
$ writfold kb vocab check
asset harbor-api [active] harbor-api @inventory/assets/harbor-api.json:1 !vocab=misfit
  vocab: owned-by takes one per service; harbor-api has none @.writfold/vocabulary/relations/owned-by.toml:6
asset harbor-db [active] harbor-db @inventory/assets/harbor-db.json:1 !vocab=misfit
  vocab: owned-by takes one per service; harbor-db has none @.writfold/vocabulary/relations/owned-by.toml:6
# coverage=complete records=4/4 shown=2 omitted=0 vocabulary=misfit judged=4 fits=2 misfit=2 untyped=0 free=0 identity=bc6ab2c79a6c kb=130a3bf433b6 index=rebuilt cursor=none q=343ca7b2744f
```

The place cited is the `each_from` line. A count is judged by `kb vocab check`, by `kb context ID` (for the asset asked about) and, from v0.6.0-dev.55, by a `find --where` expression with a `fit:` clause ([#340](https://github.com/writfold-dev/writfold/issues/340)); never on other `find` rows, which run at the start of every session and stay as fast as they were. A KB whose relations have no `each_from` reads exactly as before.

A link that is `closed` or `retired`, or in a final state of the relation's lifecycle, is not counted; while that lifecycle does not read, a link that is not closed cannot be told. From v0.6.0-dev.55 `out:` and `in:` in `find --where` read links the same way, so a guardrail written `is:service !out:owned-by` and a count `each_from = "one"` agree on every record ([the ontology ladder](ontology-ladder.md#asking-in-these-words)).

A write refuses an excess and never a missing end. `record link` stops a second different target (exit 3, nothing written) and names the end already there and the line. `record asset` can require the `owner` key, but not the `owned-by` link: the asset has to exist first. The missing link is flagged by `vocab check` until it is written.

```text
$ writfold kb record link owned-by harbor-api team-a
relationship rel:owned-by__harbor-api__team-a [explicit] harbor-api owned-by team-a @inventory/relationships/owned-by__harbor-api__team-a.json:4
$ writfold kb record link owned-by harbor-api team-b
writfold kb: refused: owned-by takes one per service; harbor-api already has team-a, so linking team-b would make 2 (.writfold/vocabulary/relations/owned-by.toml:6)
```

A link written by hand, or merged from another branch, can still make an excess. A read then names the ends:

```text
$ writfold kb context harbor-api
asset harbor-api [active] harbor-api @inventory/assets/harbor-api.json:1 !vocab=misfit
  vocab: owned-by takes one per service; harbor-api has 2: team-a, team-b @.writfold/vocabulary/relations/owned-by.toml:6
```

In `--json`, the row's `vocab` array has an object with `"place": "counted"` and the relation's name as `word` ([json](json.md)). The counts are of links in the KB root only; an attached store or another repository is not read, and nothing here says an owner does not exist in the world. A link is matched on the asset's own ID: a link whose `from` is an alias is not counted for the asset.

## Namespaces

Built in v0.6.0-dev.44 ([#298](https://github.com/writfold-dev/writfold/issues/298)). A subdirectory of `kinds/`, `relations/` or `lifecycles/` is a namespace: `kinds/infra/queue.toml` declares `queue` in `infra`, written `infra/queue` (nesting joins with `/`). Wherever a file names another declaration (`is_a`, `from`, `to`, `lifecycle`) the name is qualified, or short:

- a short name resolves in the namespace of the file that wrote it, then in the root, and nowhere else (a third namespace is reached only qualified);
- an asset's `kind` and a relationship's `type` sit in no namespace: a short word resolves in the root only, and a namespaced kind is written in full, `"kind": "infra/queue"`;
- a name nothing declares is `ref.undefined`, with the qualified names near it as the fix (`did you mean `infra/queue`?`); a short name that two declarations answer at the step that decides is reported with every candidate and never chosen;
- a relationship of a namespaced type is written to a file whose name has `.` for `/`: `infra.uses__a__b.json`;
- a vocabulary with no subdirectory reads as it always did, and its `identity=` is the same; an older binary does not read subdirectories at all, so roll it out first.

## Mistakes Writfold catches

> Built in v0.6.0-dev.44 ([#291](https://github.com/writfold-dev/writfold/issues/291)).

`kb lint` and `kb vocab check` read every file in `.writfold/vocabulary/` and then look at all of them together. Each mistake is reported at the line and column where it was made, says what was written, and names the one change that fixes it. Errors fail `kb lint` (exit 2); warnings do not, unless `--deny-warnings` is given. In `kb vocab check` the same diagnostics are printed to stderr and change no verdict, count or exit code: whether a record fits is decided from the declarations, never from these checks.

| Mistake | Code | Level |
|---|---|---|
| a `lifecycle`, a relation's `from`, `to` or `pairs`, or `is_a` that names a file that is not there (with the closest names offered) | `ref.undefined` | error |
| a file whose `kind`, `relation` or `lifecycle` is not its file name | `file.name` | error |
| a state no edge reaches from the first state | `value.unreachable` | warning |
| a state that is not `final` and has no edge out | `value.no-exit` | warning |
| an edge in both `edges` and `past` (it is taken either way) | `value.twice` | warning |
| a `[needs]` key that is not an edge of the lifecycle | `ref.undefined` | error |
| a `gate:<id>` in `[needs]` that names no gate definition (with the closest gate offered; from v0.6.0-dev.50) | `ref.undefined` | error |
| a gate in `[needs]` whose command never sees the record (no `@record` in its argv, no `WRITFOLD_RECORD` in it or in a script beside it; from v0.6.0-dev.50) | `policy.unbound-subject` | warning |
| a gate whose argv is `find --where EXPR` and whose expression names a kind, relation or field nothing declares, or is not an expression (reported at the `argv` item; from v0.6.0-dev.50) | `ref.undefined`, `value.form` | error |
| an `[invariants]` entry that names a state the lifecycle lacks; one the lifecycle's changes break, with a path (from v0.6.0-dev.50, [#297](https://github.com/writfold-dev/writfold/issues/297)) | `ref.undefined`; `value.conflict` | error |
| an `is_a` loop, naming the whole loop | `ref.cycle` | error |
| a subkind that gives a parent's field another `type` or `format`, an `enum` value the parent does not allow, or `null` where the parent does not | `value.conflict` | error |
| `format` on a field that is not a string, or an `enum` value that is not of the format | `value.conflict` | error |
| `required` naming a nullable field | `value.conflict` | warning |
| `items` without `list`, `to` without a ref, or a subkind with other `items` or a wider `to` | `value.conflict` | error |
| a list without `items` | `key.missing` | error |
| `pairs` with `from` or `to` | `key.not-here` | error |
| a pair that is not `kind -> kind`, or a pair twice; an empty `pairs` | `value.form`, `value.twice`, `key.range` | error |
| a `to` kind nothing declares | `ref.undefined` | error |
| `minimum` above `maximum`; `enum` values that are not the field's `type`; a bound on a field that is not an integer | `value.conflict` | error |
| an unknown field `type`, `items`, `format` or `each_from` (with the closest word offered) | `value.unknown` | error |
| a relation with `each_from` and no `from` (it judges every asset of every kind; built in v0.6.0-dev.46, [#321](https://github.com/writfold-dev/writfold/issues/321)) | `value.conflict` | warning |
| `required` naming a key no `[field.*]` declares, in a kind that declares fields | `ref.undefined` | warning |

Two things that look like mistakes are not reported: a `from` or `to` kind that no record uses, and a state word that no asset has reached. Neither can be told from the files alone.

A fixture with one mistake of each kind, and the output of `writfold kb lint` on it:

```text
$ writfold kb lint
error[ref.undefined]: kind "wokload" is not defined
 --> .writfold/vocabulary/kinds/batch.toml:4:8
  |
4 | is_a = "wokload"
  |        ^^^^^^^^^ no .writfold/vocabulary/kinds/wokload.toml
  |
  = help: did you mean `workload`?

error[ref.cycle]: `is_a` makes a loop: ring-a -> ring-b -> ring-a
 --> .writfold/vocabulary/kinds/ring-a.toml:4:8
  |
4 | is_a = "ring-b"
  |        ^^^^^^^^ closes a loop
  |
  = help: remove the `is_a` line of one kind in the loop

error[value.conflict]: `minimum` 10 is above `maximum` 5 in field `size`
 --> .writfold/vocabulary/kinds/bounds.toml:6:11
  |
6 | minimum = 10
  |           ^^ above the maximum
  |
  = help: write a `minimum` of at most 5, or raise `maximum`
  = note: `maximum` is on line 7

warning[ref.undefined]: `required` names "criticalty", which no `[field.*]` declares
 --> .writfold/vocabulary/kinds/service.toml:5:13
  |
5 | required = ["criticalty"]
  |             ^^^^^^^^^^^^ no field of this name
  |
  = help: add a `[field.criticalty]` table, or remove "criticalty" from `required`
  = note: did you mean `criticality`?

error[value.conflict]: field `criticality` lists "extreme", which kind "workload" does not allow
 --> .writfold/vocabulary/kinds/service.toml:9:16
  |
9 | enum = ["low", "extreme"]
  |                ^^^^^^^^^ outside the parent's `enum`
  |
  = help: write one of "low", "medium", "high", or add it to the parent's `enum`
  = note: the parent's `enum` is at .writfold/vocabulary/kinds/workload.toml line 7

error[value.unknown]: `each_from` "atmost-one" is not one of the three words
 --> .writfold/vocabulary/relations/owns.toml:6:13
  |
6 | each_from = "atmost-one"
  |             ^^^^^^^^^^^^ not a count
  |
  = help: did you mean "at-most-one"?

warning[value.unreachable]: state "orphan" is never reached from "planned", the first state
 --> .writfold/vocabulary/lifecycles/svc.toml:3:57
  |
3 | states = ["planned", "active", "deprecated", "retired", "orphan", "limbo"]
  |                                                         ^^^^^^^^ no edge leads here
  |
  = help: add an edge into it, such as "planned -> orphan", or remove the state

error[ref.undefined]: `[needs]` key "active -> deprecatd" is not an edge of this lifecycle
  --> .writfold/vocabulary/lifecycles/svc.toml:10:1
   |
10 | "active -> deprecatd" = ["gate:review"]
   | ^^^^^^^^^^^^^^^^^^^^^ in neither `edges` nor `past`
   |
   = help: did you mean "active -> deprecated"?
```

(Eight of the eighteen diagnostics the fixture produces, in the order `kb lint` prints them; the run ends `14 errors, 4 warnings in 10 files`.) The mistakes inside one file, such as a key given twice, a table given twice or a quoted key that is not closed, are reported by the reader at their line ([errors](errors.md)).

## What a vocabulary says of a record

`kb vocab` lists what is declared, with how many records use each and an `identity=` digest two clones can compare. `kb vocab --json` also prints the whole vocabulary as one document under the key `vocabulary` (from v0.6.0-dev.47, [#296](https://github.com/writfold-dev/writfold/issues/296)): every name qualified, each kind with its ancestors and each inherited key marked with the kind it comes from, a `def` digest per declaration, and `whole` and `unread` saying whether every file read ([json](json.md#vocabulary-from-v0-6-0-dev-42), [the schema](../writfold/vocabulary-grammar.md#the-normal-form)):

```text
$ writfold kb vocab
kind cluster [declared] Where services and databases run assets=1 @.writfold/vocabulary/kinds/cluster.toml:2
kind database [declared] A store of records that services read and write assets=1 required=owner @.writfold/vocabulary/kinds/database.toml:2
kind service [declared] A deployed process with an owner and an API assets=1 lifecycle=service required=owner,locator @.writfold/vocabulary/kinds/service.toml:2
relation depends-on [declared] A service needs another service or a database to work service -> service|database links=1 @.writfold/vocabulary/relations/depends-on.toml:2
relation hosts [declared] The cluster a service or a database runs on cluster -> service|database links=1 @.writfold/vocabulary/relations/hosts.toml:2
relation alerts-on [built-in] any -> any links=0
relation consumes [built-in] any -> any links=0
…
lifecycle service [declared] 4 states, 5 changes, final: retired @.writfold/vocabulary/lifecycles/service.toml:2
# coverage=complete records=5/5 shown=15 omitted=0 kinds=3 lifecycles=1 relations=2+10 identity=ea18292db0d8 kb=04e4086a0093 index=fresh cursor=none q=a5fd9aff9273
```

Each word in each **place** of a record is judged into one of four:

| Judgment | Meant by | Example |
|---|---|---|
| **free** | no file speaks of that place | an asset's kind, in a KB with nothing under `kinds/` |
| **fits** | a file speaks of it and lists the word | a `service` where `kinds/service.toml` exists |
| **misfit** | a file speaks of it and does not list the word | a `dashboard` once any file is under `kinds/` and none is `dashboard.toml` |
| **untyped** | it could not be told | an end of a link that is not an asset in this KB; an asset with no `kind`; a definition file that does not read |

The places are an asset's `kind`, its required keys and its state word, and a relationship's `type`, the kind of the asset at each end and its state word. A record's judgment is its worst place: a misfit decides; else an untyped place; else it fits if any place was judged; else it is free.

While a definition file does not read, nothing it could decide is told. Every asset is `untyped` while a relation file does not read, since what that file counts, and of which kinds, is unknown; `find --where` is `coverage=partial` and `--expect` answers `unknown` where it would have said `holds`; `vocab check` does not say `conforms`; and each names the file.

Three things follow, and each is a theorem of law V:

- **A place is closed by its first declaration.** Silence is free; one file under `kinds/` and every asset's kind is judged. One file under `relations/` and every relationship's type is judged against the declared relations and the ten built-in ones.
- **Not being able to tell is not a misfit.** A broken file under `kinds/` leaves the kinds that did read as `fits` and every other kind `untyped`, never `misfit` and never `free`. Fix the file; `kb lint` names it.
- **A KB conforms only when something was judged.** With no vocabulary, or no records in it, `kb vocab check` says `unknown`, never `conforms`.

## What reads flag

Reads show a record and flag it; no read changes its rows, order, ranks or exit code. A record that does not fit carries `!vocab=misfit` or `!vocab=untyped` and one `vocab:` line for each place, citing the declaration:

```text
$ writfold kb context tide-board
asset tide-board [active] Tide board @inventory/assets/tide-board.json:5 !vocab=misfit
  vocab: kind "dashboard" is not declared (cluster, database, service) @.writfold/vocabulary/kinds
  field: kind=dashboard
# coverage=complete records=7/7 shown=1 omitted=0 kb=04e4086a0093+dirty:2 index=fresh cursor=none q=c2857604c2fa
```

`vocab=unknown`, the older flag, keeps its meaning (a state word outside its list) and now reads the states of the lifecycle a kind or relation names. With `--json` the row has a `vocab` key ([json](json.md#vocabulary-from-v0-6-0-dev-42)).

`kb vocab check` lists every record that is not `fits` or `free`, and says whether the KB conforms:

```text
$ writfold kb vocab check
asset tide-board [active] Tide board @inventory/assets/tide-board.json:5 !vocab=misfit
  vocab: kind "dashboard" is not declared (cluster, database, service) @.writfold/vocabulary/kinds
relationship rel:depends-on__harbor-api__ledger-2 [explicit] harbor-api depends-on ledger-2 @inventory/relationships/depends-on__harbor-api__ledger-2.json:4 !vocab=untyped
  vocab: to ledger-2 is not an asset in this KB, so its kind cannot be told @.writfold/vocabulary/relations/depends-on.toml:5
# coverage=complete records=7/7 shown=2 omitted=0 vocabulary=misfit judged=7 fits=5 misfit=1 untyped=1 free=0 identity=ea18292db0d8 kb=04e4086a0093+dirty:2 index=refreshed:2 cursor=none q=343ca7b2744f
```

The exit codes: `vocabulary=conforms` is 0; `misfit` or `unknown` is 2; a definition that does not read is 3, naming the file. `kb check` gains a `check vocabulary` row when a vocabulary is declared, and `kb policy`'s `identity=` gains one line then; a KB without a vocabulary reads as before.

A record the vocabulary rejects is **never set aside**: it is flagged and counted until it is fixed. The ways out are Git text, in a reviewed commit: fix the record, or change the declaration.

## What writes refuse

The verbs that make a record judge it first and refuse, with exit 3 and nothing written, naming the declaration:

```text
$ writfold kb record asset harbor-cluster --kind cluster --name "Harbor cluster"
asset harbor-cluster [active] Harbor cluster @inventory/assets/harbor-cluster.json:5
$ writfold kb record asset harbor-api --kind service --name "Harbor billing API" --owner team-harbor --locator https://harbor.example/api
asset harbor-api [planned] Harbor billing API @inventory/assets/harbor-api.json:6
$ writfold kb record asset tide-board --kind dashboard --name "Tide board"
writfold kb: refused: kind "dashboard" is not declared (cluster, database, service); add .writfold/vocabulary/kinds/dashboard.toml or use a declared kind
$ writfold kb record asset quay-worker --kind service --name "Quay worker" --owner team-quay
writfold kb: refused: kind service requires locator, and this asset has none (.writfold/vocabulary/kinds/service.toml:2)
$ writfold kb record link hosts harbor-db harbor-api
writfold kb: refused: hosts takes from = cluster, and harbor-db is a database (.writfold/vocabulary/relations/hosts.toml:4)
$ writfold kb record link hosts harbor-cluster harbor-api
relationship rel:hosts__harbor-cluster__harbor-api [explicit] harbor-cluster hosts harbor-api @inventory/relationships/hosts__harbor-cluster__harbor-api.json:4
```

- **`record asset ID --kind K --name TEXT`** writes one create-new `inventory/assets/<id>.json`; `--owner`, `--lifecycle`, `--locator`, `--projects`, `--aliases` and `--notes` are optional. With no `--lifecycle` it writes the first state of the kind's lifecycle (`planned` above), or `active` for a kind without one. It refuses an undeclared kind, a missing required key and a state outside the lifecycle.
- **`record link TYPE FROM TO`** takes the ten built-in types and the declared relations. An end whose kind the relation does not list, or whose kind cannot be told (an end that is not an asset yet), is refused. `--status` takes the relation's lifecycle states when it names one.
- **`catalog check` and `catalog diff`** judge each wanted row's kind, required keys and state word. A row that does not fit makes the plan invalid, and no patch is printed, for the rows that fit too ([catalogs](catalogs.md)).

With no vocabulary these ordinary writes stay open. The extra inputs below need a declaration.

### Writing a declared asset field

With the [typed asset fields change](../rfcs/2026-12-14-typed-asset-fields.md) (#419, dev.79), **`kb record asset` only** takes `--field KEY:TYPE=VALUE`, once per extra key. The [Harbor worksheet and recipe](ontology-journey.md#a-worksheet-from-the-declarations) show how to find the inputs in `kb vocab --json`. For example, `--field pg_version:integer=15` supplies the JSON number `15` on the new asset. Older binaries reject the flag but can read the same `schema_version: 1` JSON. There is no patch, catalog mapping or proposal form of this option.

Use one argument per value. Split at the first `=`. The head has one `:` and the exact case-sensitive key `[A-Za-z0-9_-]+`: no trimming, dotted paths, quoting or escapes in the key. The tag describes **your input**, not a conversion to the declared type:

| Tag | Value |
|---|---|
| `integer` | `0` or `-?[1-9][0-9]*` in the signed 64-bit range; no `+`, `-0`, leading zeroes, decimal point or exponent |
| `boolean` | `true` or `false` |
| `string` | the remaining text verbatim, even empty; shell quotes group one argument, as in `--field 'label:string=a, b:c=d'` |

`pg_version:string=15` is text even though it looks like a number. `--field 'pg_version:integer="15"'` passes literal quotes to the integer parser and is invalid. Bad syntax, overflow, CR or LF, an unknown tag or the wrong verb or record kind is a usage error (exit 1). No null, list, object or file input. This is not the `--where` comparison syntax.

Supply `id` as the positional argument and use `--kind`, `--name`, `--aliases`, `--owner`, `--lifecycle`, `--projects`, `--locator` and `--notes` for the corresponding built-ins. The writer generates `schema_version`. None of those keys may go through `--field`, even if declared or omitted. Also protected: `owner_source`, `inspect`, `created`, `verified_at`, `ttl`, `writfold_catalog`, `writfold_change`.

A well-spelled argument can still be **refused** (exit 3, no asset created or replaced):

- Give `--kind` one [root or qualified name](#namespaces), not a comma-separated list. The kinds directory must be fully listed, the kind uniquely resolved and its parents readable to a root. The semantic checks must complete without errors on those kind files. Warnings on the chain and errors in unrelated files are not by themselves a refusal. `whole: true` is not a diagnostic report: for example, integer bounds on a boolean are errors even when the file reads. Check `kb lint`, not just `vocabulary=conforms`.
- Each extra key needs a `[field.<key>]` on that chain. `required` alone is not enough. A protected, repeated (even with equal values or different tags) or undeclared key stops the write.
- The writer checks the complete pending asset as usual, including the state, required keys and **every** inherited field declaration. A blank string can be text yet fail presence; integer `0` and boolean `false` count for their declared fields. One create writes the extra keys at top level in byte order, not a second edit.

## Changing a state on the record

When a kind (or a relation) names a lifecycle, `kb status ID --set WORD` writes the asset's `lifecycle` (or the relationship's `status`) along that lifecycle's table. An edge in `edges` is clean. An edge in `past` needs `--note TEXT` (and may take `--by WHO`) and is a change **on the record**. Any other change is refused with the changes the table has from the present state:

```text
$ writfold kb status harbor-api --set retired
writfold kb: refused: planned -> retired is not a change lifecycle service lists; from planned: active (.writfold/vocabulary/lifecycles/service.toml:2)
$ writfold kb status harbor-api --set active
asset harbor-api [active] Harbor billing API @inventory/assets/harbor-api.json:6
# note: written to the work tree; commit it to share it
$ writfold kb status harbor-api --set planned
writfold kb: refused: active -> planned is not a change lifecycle service lists; from active: deprecated, retired (on the record) (.writfold/vocabulary/lifecycles/service.toml:2)
$ writfold kb status harbor-api --set retired
writfold kb: refused: active -> retired is taken only on the record: add --note TEXT [--by WHO] (.writfold/vocabulary/lifecycles/service.toml:2)
$ writfold kb status harbor-api --set retired --note "the vendor shut the API down" --by tarek
asset harbor-api [retired] Harbor billing API @inventory/assets/harbor-api.json:6
# note: lifecycle: active -> retired on the record: the vendor shut the API down
# note: written to the work tree; commit it to share it
$ writfold kb status harbor-api --set active
writfold kb: refused: retired -> active is not a change lifecycle service lists; retired is final, so nothing leaves it (.writfold/vocabulary/lifecycles/service.toml:2)
```

A change on the record writes, beside the word, a `writfold_change` key and nothing else changes in the file (every other byte, key order and indentation are kept):

```json
  "lifecycle": "retired",
  "writfold_change": {
    "from": "active",
    "to": "retired",
    "at": "2026-12-01T12:47:22Z",
    "note": "the vendor shut the API down",
    "by": "tarek"
  },
```

`by` is written only with `--by` (since v0.6.0-dev.43; before, an empty `"by": ""` was written without it).

The file holds the last change made on the record; earlier ones are in Git history. `--note` or `--by` on an edge listed only in `edges` is a usage error: a clean edge has no way past to give a reason for. `--set` to the word the record already has writes nothing (`# note: already active`, exit 0). Refused as before: a record whose kind names no lifecycle (`status --set does not write asset records in v1`), and a record a catalog manages (its input is its authority).

### Hand edits and catalog patches: `--since`

A table is enforced where Writfold writes. A person can still edit the JSON, and a catalog patch can still set a word. Neither is ever refused; `kb vocab check --since REV` shows them. For each asset and relationship whose state word differs between REV and the work tree it asks for the way of that edge, and flags an edge the table does not list, a change out of a final state, and a `past` edge with no matching `writfold_change`:

```text
$ writfold kb vocab check --since HEAD
asset harbor-api [active] Harbor billing API @inventory/assets/harbor-api.json:6 !vocab=off-table
  vocab: retired -> active since HEAD; retired is final in lifecycle service @.writfold/vocabulary/lifecycles/service.toml:2
# coverage=complete records=5/5 shown=1 omitted=0 vocabulary=misfit judged=5 fits=5 misfit=0 untyped=0 free=0 identity=ea18292db0d8 off-table=1 kb=129818efb461+dirty:1 index=refreshed:1 cursor=none q=d1517a3bfab5
$ writfold kb vocab check --since HEAD
asset edge-gw [retired] Edge gateway @inventory/assets/edge-gw.json:6 !vocab=off-table
  vocab: active -> retired since HEAD; lifecycle service takes it only on the record, and the record has no writfold_change for it @.writfold/vocabulary/lifecycles/service.toml:2
# coverage=complete records=6/6 shown=1 omitted=0 vocabulary=misfit judged=6 fits=6 misfit=0 untyped=0 free=0 identity=ea18292db0d8 off-table=1 kb=2800a2ce6112+dirty:1 index=refreshed:1 cursor=none q=d1517a3bfab5
$ writfold kb vocab check --since no-such-rev
# note: no-such-rev is not in this clone, so state changes since it cannot be judged (untyped: history-not-local)
# coverage=partial records=6/6 shown=0 omitted=0 answer=unknown reason=history-not-local vocabulary=unknown judged=6 fits=6 misfit=0 untyped=0 free=0 identity=ea18292db0d8 kb=2800a2ce6112 index=refreshed:1 cursor=none q=3963a787334d
```

(The two answers above are from two edits of two different assets, each made after a commit; the work tree was restored between them.) A REV that is not in this clone is `unknown`: missing history is not evidence of a change. A record that did not exist at REV is not judged. Each exits 2. The word `vocabulary=` judges the records and the changes together (`conforms` from the proved kernel, law V): a change off its table is a witness, so the word is `misfit` even when every record fits now; a change whose kind, relation or lifecycle did not read, and history that is not local, make it `unknown`. The numbers `fits`, `misfit` and `untyped` stay those of the records (since v0.6.0-dev.43, [#288](https://github.com/writfold-dev/writfold/issues/288); before, the word could read `conforms` beside `off-table=1`).

## Keeping the KB conforming: a gate

A gate whose command is `kb vocab check` and whose `scope` covers the vocabulary and the inventory reads `stale` as soon as either moves, so the receipt is never about files that have since changed ([gates](gates.md)). [`recipes/vocabulary-gate.sh`](recipes/vocabulary-gate.sh) rehearses it end to end and is run by `apps/writfold/tests/kb_vocabulary_gate_recipe.rs`:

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
## a conforming KB
$ writfold kb gate run vocabulary --run RUN --repo DIR/kb
gate vocabulary [satisfied] mechanical pass exit=0 at kb@cbbbed4ce804 scope=417cf61bff05 paths=11 @runs/…/gates/vocabulary-….json:1

## an asset of a kind nobody declared
$ writfold kb gate run vocabulary --run RUN --repo DIR/kb
gate vocabulary [failed] mechanical fail exit=2 at kb@cbbbed4ce804+dirty:1 scope=daca324186fc paths=12 @runs/…/gates/vocabulary-….json:1 !failed

## the vocabulary edited after a pass
$ writfold kb gate status --run RUN --repo DIR/kb
gate vocabulary [stale] mechanical pass exit=0 at kb@cbbbed4ce804 scope=417cf61bff05 paths=11 @runs/…/gates/vocabulary-….json:1 !stale
  why: changed in scope: .writfold/vocabulary/kinds/dashboard.toml
```

A gate needs `timeout_seconds` (it is a mechanical gate). `vocab check` exits 2 for a misfit and for `unknown`, and a gate reads any non-zero exit as a failure unless it lists `unknown_exit`.

A rule in the vocabulary's own words is the same shape with a different command: [a query as a gate](ontology-ladder.md#rung-4-guardrails) runs `kb find --where EXPR --expect none` (and `@record` for one record) as a mechanical gate with the same scope.

## A kind that is being phased out

There is no `deprecated` key. During a migration, declare the kind you are leaving, so that `kb vocab check` stays about what is wrong, and keep the records still to move as a query gate of their own ([a query as a gate](ontology-ladder.md#rung-4-guardrails)). With a catch-all kind `other`:

```text
$ writfold kb vocab check
# coverage=complete records=4/4 shown=0 omitted=0 vocabulary=conforms judged=4 fits=4 misfit=0 untyped=0 free=0 ...
$ writfold kb find --where 'is:other' --expect none
asset misc-1 [active] Misc @inventory/assets/misc-1.json:5
  via: kind other @.writfold/vocabulary/kinds/other.toml:2
# coverage=complete records=4/4 shown=1 omitted=0 matched=1 undecided=0 expect=violated ...
```

The second command exits 2 while any such asset is left, and its rows are the worklist. As a gate (`argv = ["writfold", "kb", "find", "--where", "is:other", "--expect", "none"]`, the scope of the vocabulary gate above) it is yours to require or not in a plan or a guard rule. Say what to use instead in the kind's `description`.

## What a kind file does not hold: freshness

How long a source stays fresh, and how to tell whether a copy is still current, is declared per **citation kind**, not per asset kind: `.writfold/sources/<kind>.toml` with `freshness = "ttl"` and a `default_ttl`, or `freshness = "checked"` with a `checker` ([KB layout](kb-layout.md#a-citation-token), [checkers](checkers.md)). A token's own `ttl=` wins over its kind's default. An asset record has its own `verified_at` and `ttl` (`<N>d`, `<N>h` or `none`), which `kb stale` reads.

## Rolling it out

- **Opt in by adding a file.** Until `.writfold/vocabulary/` holds one `.toml`, ordinary records are not judged against a vocabulary; `record asset --field` needs a declared field. Delete the directory to go back: records keep their words, and `writfold_change` keys stay as unknown keys that are kept and shown.
- **Start with one kind.** One file under `kinds/` closes the place: every asset whose kind is not declared becomes a misfit. Run `kb vocab check` first, declare the kinds you already have, then add relations and lifecycles.
- **Reads before writes.** Flags cost nobody anything; refusals only apply to the verbs that write. A team can run with flags for a while before it adds the gate.
- **Roll the binary out first.** An older binary does not read `.writfold/vocabulary/`: it flags nothing and `record link` takes its ten types. A later key added to a `/1` file would make that file unread, and its places `untyped`, for a binary that predates it.
- **Two clones that add the same file** meet as a Git conflict; the file name is the name, so a word has one declaration.

## Names from standards

A mapping for people who know the standards, **read by no verb**. Nothing exports to or imports from them.

| Writfold | Name taken | Not taken |
|---|---|---|
| the files under `.writfold/vocabulary/` | `skos:ConceptScheme` | concept scheme files |
| a kind; its `description` | `skos:Concept`; `skos:definition` | `rdfs:Class` with inference; `skos:broader` (`is_a` names a parent kind) |
| an asset's `name`, `aliases` | `skos:prefLabel`, `skos:altLabel` | |
| an asset of any kind | `prov:Entity` | a second sort |
| a relation's `from`, `to` | the names `rdfs:domain`, `rdfs:range` | their meaning: RDFS infers a type from them, Writfold checks one |
| a relationship record with `evidence` | a qualified relation (`prov:Influence`'s pattern) | |
| `owned-by`; `produces`, `consumes` | `prov:wasAttributedTo`; the inverses of `prov:wasGeneratedBy`, `prov:used` | the other built-in types have no PROV term |
| a lifecycle's states | `skos:Concept`s of a scheme of their own | no standard supplies the transitions |

## Gated edges

Built in v0.6.0-dev.46 ([#285](https://github.com/writfold-dev/writfold/issues/285), [#295](https://github.com/writfold-dev/writfold/issues/295)). An edge named in a lifecycle's `[needs]` table is taken by `kb status ID --set WORD` only when each gate it names has a **current passing receipt whose subject is that record**. A pass taken for another service, or for the same service before its file changed, is not one. The value is `gate:<id>` and nothing else yet; the key is matched by the edge it spells, so `"deprecated->retired"` matches `"deprecated -> retired"` (the change says so in a note; write it with the spaces).

```text
$ writfold kb status harbor-api --set retired
writfold kb: refused: deprecated -> retired of harbor-api needs gate decommission passed for it: no receipt of this run is about it; next: writfold kb gate run decommission --record harbor-api
$ writfold kb gate run decommission --record harbor-api
gate decommission [pass] mechanical pass exit=0 record=harbor-api@39b7f6933ab1 @runs/run-…/gates/decommission-20261202T091500Z-0d5b48.json:1
# note: recorded runs/run-…/gates/decommission-20261202T091500Z-0d5b48.json (pass in 5 ms)
# note: written to the KB work tree; commit it to share it
$ writfold kb status harbor-api --set retired
asset harbor-api [retired] Harbor billing API @inventory/assets/harbor-api.json:6
# note: written to the work tree; commit it to share it
```

- **Which run and repository.** The receipts are the run's: `--run ID`, else the current run, and the repository is `--repo DIR`, else the one around the working directory, as for [`gate run`](gates.md#running-and-the-receipt). The refusal's `next:` line repeats `--run` when you passed it.
- **What counts as current.** The newest receipt of that gate in the run that names this record and the digest of its file's bytes, taken under the gate's present definition, over the present content of its `scope`, and that passed. The record's bytes change when anyone edits the file, so a state change, a rename or a new key all make an earlier pass about another record. A failed, unknown, stale or absent receipt refuses the edge (`unknown` also when the run or repository could not be found). An attestation or a waiver is not a pass here, and only a gate that runs a command can be about a record.
- **No `past` edge is made clean.** An edge listed in `past` that is also in `[needs]` is still taken only with `--note`; the note puts it on the record whether or not the gate passed, and nothing leaves a final state. On a clean-only edge a note does not help: `… needs gate decommission passed for it …(a note is not a way past a clean change)`.
- **What is written.** A change across a gated edge writes `writfold_change` even when it is clean, with the receipts it stood on (those of a `past` edge are the ones that were met, possibly none):

```json
  "lifecycle": "retired",
  "writfold_change": {
    "from": "deprecated",
    "to": "retired",
    "at": "2026-12-02T09:16:02Z",
    "receipts": ["runs/run-20261202T090000Z-a1b2c3/gates/decommission-20261202T091500Z-0d5b48.json"]
  },
```

`kb vocab check --since REV` judges the edge off the table when the record has no such `writfold_change` (a hand edit across a gated edge), unless the edge is a `past` one with its note. From v0.6.0-dev.50 it also reads the receipts the list names, whoever wrote it ([#322](https://github.com/writfold-dev/writfold/issues/322)): each gate the edge needs must have a listed receipt that exists as `runs/<run>/gates/<name>.json`, parses, passed and is about this record in the bytes the change started from (its file at REV). A list of names no receipt stands behind, or a receipt for another record, is off the table:

```text
asset svc-2 [retired] svc-2 @inventory/assets/svc-2.json:… !vocab=off-table
  vocab: deprecated -> retired since HEAD; lifecycle svc needs gate decommission for it, and no listed receipt passed for svc-2 in the bytes the change started from (runs/x/gates/decommission-fake.json cannot be read (No such file or directory (os error 2)))
```

A change that `status --set` wrote stands on its receipts and is not flagged. A record that was edited by another hand between REV and the change is judged against its bytes at REV, so the receipt no longer binds: take REV to be the commit just before the change, or run the gate again. Like the rest of `--since`, it compares two states and does not rebuild what happened between them; Git history is the evidence, and a list is a pointer, never a pass: nothing here widens what a write allows.

The decision is the proved law T over law L's requirement list (`Life.gated`, `passage::pass_named`): a requirement that is named and not read is never a clean pass, and a receipt binds to a record by `gate::bound_record` ([laws](../writfold/laws.md)). Reading the run, the record and the receipts is tested.

## Invariants of a lifecycle (from v0.6.0-dev.50)

Built in v0.6.0-dev.50 ([#297](https://github.com/writfold-dev/writfold/issues/297)). A lifecycle file may end with an `[invariants]` table: what must stay true of the changes the lifecycle writes (`edges` and `past` together). A lifecycle is finite, so each is decided by searching every sequence of changes, with no tool on your side but `kb lint` and `kb vocab check`. Three forms, each an array of strings:

```toml
schema = "writfold-lifecycle/1"
lifecycle = "service"
states = ["planned", "active", "deprecated", "retired"]
edges = ["planned -> active", "active -> deprecated", "deprecated -> active", "deprecated -> retired"]
past = ["active -> retired"]
final = ["retired"]

[invariants]
never = ["retired -> active"]                    # no sequence of changes leads from retired to active
reaches_final = ["*"]                            # a final state can be reached from every state ("*"), or from the states named
through = ["active -> retired via deprecated"]   # every sequence from active to retired visits deprecated
```

The example lifecycle, with the first two lines added, is clean. Adding the third breaks it, because the example lets `active -> retired` happen directly, on the record:

```text
$ writfold kb lint
error[value.conflict]: active -> retired breaks through "active -> retired" via "deprecated"
  --> .writfold/vocabulary/lifecycles/service.toml:11:12
   |
11 | through = ["active -> retired via deprecated"]
   |            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ broken by the lifecycle's edges
   |
   = help: remove an edge of that path, or take the invariant out

# coverage=complete files=6 clean=5 invalid=1 errors=1 warnings=0
```

- **A broken invariant is an error at its line** (`value.conflict`), and prints a path of written changes as the proof: `retired -> archived -> active breaks never "retired -> active"`. The path is a shortest one, and it is checked as a path of the lifecycle's changes before it is printed. `reaches_final` prints the states that cannot reach a final state and what they can reach.
- **It judges the changes that are written**, so `past` edges count: they are taken on the record, but they are changes. An edge that no table lists is not one. A state cannot leave a final state, so a final state reaches itself and no other.
- **A name the lifecycle lacks is `ref.undefined`**, with the nearest state, and that invariant is not judged. A lifecycle file that did not read is not judged at all: its own faults are shown, and no invariant is said to hold or break.
- **Both ends of `never` and `through` are two states** (`value.form`); `through` holds trivially when `z` is one of the two ends. Writing the same invariant twice is `value.twice`.
- `kb lint` and `kb vocab check` run it; nothing else does, and records are not judged by it.

The decision is the proved law T over the table (`Calculus.Invariant`: the check holds exactly when no sequence of changes breaks the invariant, and a broken one has a path; `writfold_core::invariant`, [laws](../writfold/laws.md)). Reading the table, finding the printed path and the rendering are tested. The grammar is in [the vocabulary grammar](../writfold/vocabulary-grammar.md).

## Paths and next steps (from v0.6.0-dev.49)

Three reads ask the KB in the vocabulary's terms ([#312](https://github.com/writfold-dev/writfold/issues/312), [#313](https://github.com/writfold-dev/writfold/issues/313); [RFC](../rfcs/2026-12-02-kb-queries-in-ontology-terms.md)). The output below is from the built binary on a scratch KB where `quay-worker` depends on `quay-api`, which depends on `quay-db` and is owned by it.

**Follow one relation.** `context ID --rel R[,R]` and `impact ID --rel R[,R]` walk only links of the named relations. A relation is matched by its exact name, so a subrelation is not applicable. A name no link in the KB has is said in a note, so a typo does not read as an empty graph.

```text
$ writfold kb impact quay-api --direction in --rel depends-on
asset quay-worker [planned] depth=1 quay-worker depends-on quay-api (authored) @inventory/relationships/depends-on__quay-worker__quay-api.json:1
# note: walked from quay-api: depth 2, direction in; project records are homes and are not walked through
# note: only the relations depends-on are followed (exact names; subrelations are not applicable)
# coverage=complete records=8/8 shown=1 omitted=0 frontier=0 skipped_retired=0 skipped_disputed=0 skipped_inferred=0 examined=1 kb=25a89cf5de1b index=fresh cursor=none q=583f23b87863
```

**A path.** `kb path A B [--rel R,...] [--direction in|out|both] [--depth N]` prints a shortest path of authored links as `hop` rows (direction defaults to `out`, depth to 6), each citing the link that made it. A hop walked against its link's direction carries `!against`. A path is printed only after the proved `chain` check accepts it against the links the search read.

```text
$ writfold kb path quay-worker quay-db --rel depends-on
hop quay-worker depends-on quay-api @inventory/relationships/depends-on__quay-worker__quay-api.json:1
hop quay-api depends-on quay-db @inventory/relationships/depends-on__quay-api__quay-db.json:1
# note: a shortest path of 2 hop(s) from quay-worker to quay-db
# coverage=complete records=8/8 shown=2 omitted=0 hops=2 frontier=0 skipped_retired=0 skipped_disputed=0 skipped_inferred=0 examined=2 path=found kb=25a89cf5de1b index=rebuilt cursor=none q=85aa4a383b62
```

"No path" is said only when the walk was complete within its depth and work limit (`frontier=0`, nothing skipped, not truncated). Otherwise the answer is unknown (exit 2), and a walk that was cut by `WRITFOLD_KB_WORK` says `reason=work-limit`:

```text
$ writfold kb path quay-db quay-worker --rel depends-on
# note: no path from quay-db to quay-worker within depth 6, direction out
# coverage=complete records=8/8 shown=0 omitted=0 frontier=0 skipped_retired=0 skipped_disputed=0 skipped_inferred=0 examined=0 path=none kb=25a89cf5de1b index=fresh cursor=none q=0f29237a8772
$ writfold kb path quay-worker quay-db --rel depends-on --depth 1
# note: no path was found from quay-worker to quay-db, but the walk did not cover everything reachable (frontier or skipped links left, or the work limit hit): this is not a no
# coverage=partial records=8/8 shown=0 omitted=0 answer=unknown reason=walk-incomplete frontier=1 skipped_retired=0 skipped_disputed=0 skipped_inferred=0 examined=2 path=unknown kb=25a89cf5de1b index=fresh cursor=none q=b39126c8e0aa
```

**What may I do next.** `kb vocab next ID [--run ID] [--repo DIR]` prints one `step` row for each change `status --set` would take from the record's state, in the lifecycle's order, found through `is_a` as for any record. The status word is `clean`, `on-record` (needs `--note`) or `either`. Each step shows the gates the edge needs and whether each has a current receipt for this record, then the commands: the `gate run` for an open gate and the `status --set` that takes it. A record in a final state has no step, and says so.

```text
$ writfold kb vocab next quay-api
step quay-api [clean] active -> deprecated @.writfold/vocabulary/lifecycles/service.toml:4
  next: writfold kb status quay-api --set deprecated
step quay-api [on-record] active -> retired @.writfold/vocabulary/lifecycles/service.toml:5
  needs: a note: --note TEXT [--by WHO], taken on the record
  next: writfold kb status quay-api --set retired --note TEXT
# note: quay-api is active in lifecycle service (.writfold/vocabulary/lifecycles/service.toml)
# coverage=complete records=8/8 shown=2 omitted=0 steps=2 kb=25a89cf5de1b index=fresh cursor=none q=f62ac785f2fa
$ writfold kb vocab next old-api --repo .
step old-api [clean] deprecated -> retired @.writfold/vocabulary/lifecycles/service.toml:4
  needs: gate:decommission [open] for old-api
  next: writfold kb gate run decommission --record old-api
  next: writfold kb status old-api --set retired
$ writfold kb gate run decommission --record old-api --repo .
gate decommission [pass] mechanical pass exit=0 record=old-api@a616b6c85104 @runs/run-20261202T090050Z-01f438/gates/decommission-20261202T090054Z-d5b6eb.json:1
$ writfold kb vocab next old-api --repo .
step old-api [clean] deprecated -> retired @.writfold/vocabulary/lifecycles/service.toml:4
  needs: gate:decommission [met] for old-api
  next: writfold kb status old-api --set retired
$ writfold kb vocab next gone-api
# note: retired is final: nothing leaves it
# coverage=complete records=8/8 shown=0 omitted=0 steps=0 kb=25a89cf5de1b index=fresh cursor=none q=40d9d9bbb922
```

A gate is `[unknown]`, with the reason, when it cannot be judged (no run to judge in, no subject repository); pass `--run` and `--repo` as for `status --set`. A record whose kind names no lifecycle, a lifecycle that did not read, or a state the lifecycle does not list is `answer=unknown` (`reason=no-lifecycle`, `lifecycle-unread` or `state-off-table`; exit 2), never an empty list:

```text
$ writfold kb vocab next quay-db
# note: quay-db has no lifecycle: its kind or relation names none, or did not read, so what it may become cannot be told
# coverage=partial records=8/8 shown=0 omitted=0 answer=unknown reason=no-lifecycle kb=25a89cf5de1b index=fresh cursor=none q=cfb0b5471590
```

Which steps are listed is the proved `life::takes` over `life::way_of`, the same table `status --set` reads: every step printed is one `status --set` then takes, and no other is ([laws](../writfold/laws.md)). A test runs `status --set` for each state and compares. Listing the steps is not taking one: nothing is written. The [JSON shapes](json.md#paths-and-next-steps-from-v0600-dev49) are in the JSON guide.

## Asking in these words

Built in v0.6.0-dev.49 ([#311](https://github.com/writfold-dev/writfold/issues/311), [#314](https://github.com/writfold-dev/writfold/issues/314)). `find --where EXPR` lists the asset records an expression holds of, and `delta --since REV --where EXPR` limits what changed to them. `kb find --where 'is:database'` lists every asset of the kind `database` or a kind below it, each with a `via:` line citing the declaration; `'is:service !out:owned-by'` lists the services with no owner link, and says `undecided=N` for those it cannot tell. Every kind, relation and field you write must be declared (an undeclared one is an error with a did-you-mean), values are compared with no coercion (`"250"` is not `250`), and `answer=none` is printed only when every file read. From v0.6.0-dev.50 (#317) `find --where EXPR --expect none|some` judges the scan as a guardrail instead of listing it: `expect=holds` exits 0; `expect=violated` (for `none`, the matched rows are the witnesses) and `expect=unknown` (a record that did not read, so `none` is not told) exit 2. `@record` as a target (`in:depends-on=@record`) is the record a gate run is bound to, handed to the command as `WRITFOLD_RECORD`; outside `gate run NAME --record ID` it is a usage error. The gate recipe, with real output, is [a query as a gate](ontology-ladder.md#rung-4-guardrails). The atoms, with real output, are in [the ontology ladder](ontology-ladder.md#asking-in-these-words); the grammar is [on the reference page](../writfold/vocabulary-grammar.md#queries).

## The harness's tool results

The terminal harness ends every tool result with one line in these words, written by the host after the tool returned ([the grammar](harness.md#the-trailer)):

```
# coverage=complete|partial left=N|unknown source=SOURCE record=RECORD
```

`coverage` is Core's own word: `complete` is the whole subject, `partial` names how much was left (`left=N`), and `unknown` is a gap that is not hidden (a reply that is not exactly the selected bytes, a failed call, Core's answer when required information was missing). `source` is the citation the result stands on, `record` the ledger line the host wrote for the call. A result whose coverage is `unknown`, or that has no `record`, never meets a `saw:` requirement, and a `search` result never does whatever it covers.

## What is not built

Planned, each with the law it would use ([#280](https://github.com/writfold-dev/writfold/issues/280); the accepted designs are the [vocabulary expressiveness](../rfcs/2026-12-01-vocabulary-expressiveness.md) and [ontology ladder](../rfcs/2026-12-02-ontology-ladder.md) RFCs); none of it acts today, and a key for anything not listed above is an unknown key that `kb lint` refuses:

- a `[needs]` value other than `gate:<id>` (a value that is not one is read, and refuses the edge: it cannot be met);
- counts above one (`min` and `max N`), incoming direction and a filter on a link's status in a relation file (a count takes every status but the [closed ones](#counted-relations));
- kind aliases and labels in `find`;
- `nullable` and `format` on a field, `type = "list"` and `type = "ref"`, and a relation's `pairs` in place of `from` and `to`: accepted in the [vocabulary from adoption](../rfcs/2026-12-22-vocabulary-from-adoption.md) RFC ([#934](https://github.com/writfold-dev/writfold/issues/934)), not built;
- new record kinds (not planned);
- import from a standard, and export to JSON Schema, LinkML or JSON-LD, were declined on 18 December 2026 ([#337](https://github.com/writfold-dev/writfold/issues/337)); the RDFS and SHACL Core export was removed ([#488](https://github.com/writfold-dev/writfold/issues/488)), and no verb reads the table of names above. Each item of this list that is built goes through the [growth rule](../writfold/vocabulary-grammar.md#the-growth-rule);
- the website describes none of this until the verbs are exercised on `main`.
