---
rfc: "2026-12-02-ontology-ladder"
title: "The ontology ladder: taxonomy, ontology, knowledge base and guardrails as one formal model"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-02
issue: "https://github.com/writfold-dev/writfold/issues/299"
milestone: "v0.6.0-dev.47"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The ontology ladder

On 2 December 2026 the owner asked for the vocabulary to be written down
as a ladder (taxonomy, then ontology, then knowledge base, then
guardrails), each rung formal, with reference documents and tracked work.
This is the umbrella. It sets the frame, carries one worked example
through all four rungs, and maps the work to issues and milestones. The
substance is in four RFCs and one reference page:

| Rung | Holds | Where it is specified |
|---|---|---|
| 1 Taxonomy | kinds, `is_a`, namespaces, fields | [grammar and well-formedness](2026-12-02-vocabulary-grammar-and-well-formedness.md) |
| 2 Ontology | relations, ends, counts, lifecycles, `[needs]` | the same |
| 3 Knowledge base | records as instances; queries; citations | the same (instances); [queries](2026-12-02-kb-queries-in-ontology-terms.md); [citations](2026-12-02-ontology-citations.md) |
| 4 Guardrails | gates and guard rules in ontology terms | [guardrails](2026-12-02-ontology-guardrails.md) |
| all | the grammar of every string and file | [`docs/writfold/vocabulary-grammar.md`](../writfold/vocabulary-grammar.md) |

It extends [vocabulary expressiveness](2026-12-01-vocabulary-expressiveness.md)
([#289](https://github.com/writfold-dev/writfold/issues/289)), which adds
the keys of rungs 1 and 2 and their kernels in dev.44 to dev.46, and the
[user vocabulary](2026-11-30-user-vocabulary.md) RFC under it. Neither is
restated, and nothing they decided is changed.

One principle runs up the ladder: **each rung only withholds, and "none"
needs a whole universe while a witness needs nothing.** A declaration
takes admissions away and never makes one; a table refuses changes and
never invents one; a query shows witnesses and says "none" only of a scan
it finished; a guardrail fails on what it cannot tell.

## Proof obligations (calculus first)

This RFC adds no decision logic of its own. It is the index of the
obligations the four RFCs carry, beside the theorems they stand on. New
Lean is a sketch until its issue's claims run records it.

| Rung | Shipped (proved, under `proofs/`) | Accepted, in flight | New, with its issue |
|---|---|---|---|
| 1 Taxonomy | `declaring_only_withholds`, `untyped_never_misfit`, `absence_needs_whole` | `isA_witness`, `isA_no_needs_whole`, `cycle_never_no`, `typed_no_coercion`, `scoped_own_first`, `scoped_ambiguous_never_one` (#292, #298) | `check_sound`, `check_complete`, `check_witness`, `subkind_accepted` ([#300](https://github.com/writfold-dev/writfold/issues/300), [#301](https://github.com/writfold-dev/writfold/issues/301)) |
| 2 Ontology | `change_only_withholds`, `Life.ofTable_final`, `Life.ofTable_same` | `excess_is_witness`, `missing_needs_whole`, `gated_clean_iff`, `asking_only_withholds`, `miscounted_never_clean` (#293, #294) | the `WF` clauses `one_lifecycle` and `lives_sound` (#300) |
| 3 Knowledge base | `Fit.misfit_is_witness`, `Fit.free_iff_silent`, `conforms_table`, `conforms_needs_whole`, `silent_never_conforms`, `whole_iff_no_remainder`, `answers_needs_ground`; for walks, `complete_within_iff`, `truncated_never_complete` | `counted` in `vocab check` and `context` (#284) | `Fit.fits_iff`, `wf_decides`, `ancestor_speaks` (#301); `cited_gone_needs_whole`, `cited_fresh_iff` ([#305](https://github.com/writfold-dev/writfold/issues/305)); `shown_is_witness`, `none_needs_whole`, `lacks_needs_whole`, `chain_spec`, `next_complete` ([#309](https://github.com/writfold-dev/writfold/issues/309)) |
| 4 Guardrails | `unknown_never_passes`, `settle_only_withholds` | record-bound receipts (#295) | `expect_none_needs_whole`, `expect_none_refuted_by_witness`, `expect_unknown_never_passes` ([#316](https://github.com/writfold-dev/writfold/issues/316)) |

- **Kernels, new:** `verdict::declared` (#305); `query::holds`, `matched`,
  `any`, `walk::chain`, `life::takes`
  ([#310](https://github.com/writfold-dev/writfold/issues/310));
  `query::expect` (#316). Each is extracted, linked in `proofs/laws.toml`
  in the same commit, and passes `scripts/release claims` before any
  wiring.
- **Specification only, no kernel:** `Ontology.Vocabulary`, `WF`, `check`
  and the instance semantics (#300, #301).
- **Tested and unproved:** every parser, the SQL, Git reads, digests,
  rendering and the sema passes. Each RFC says how each is tested; the
  sema passes are held to Lean's `check` by case parity
  ([#302](https://github.com/writfold-dev/writfold/issues/302)), and the
  reference page to the reader by a corpus and a differential test
  ([#303](https://github.com/writfold-dev/writfold/issues/303)).
- **Referent, universe, site:** stated in each RFC for the words it
  prints.

## Motivation

The vocabulary shipped in dev.42 as three files and a handful of kernels,
and dev.44 to dev.46 add five more capabilities. Each piece was designed
against its own motivating case. Nothing yet says how the pieces are one
thing: what a whole vocabulary is, what it means for a record to be an
instance of it, how the KB is asked in its terms, how a document cites
it, and how a rule is written over it. Without that, each later feature
would restate "the records of kind K" its own way.

Writing it down found faults that tests had not. Each was checked against
`main` at `0e069a97`:

1. **The definition reader accepts four inputs TOML 1.0 refuses**,
   against its own header: a lone carriage return, a control character in
   a comment, a sign in a unicode escape (`"\u+041"` reads as `A`), and a
   block string closed by one or two quotes at the end of the file.
2. **A state twice in `final` is not reported** (`vocab/decl_life.rs`,
   `finals`).
3. **The loader is not namespace-ready**: one directory listed, identity
   lines keyed by the stem, references checked with `is_slug`. #298 must
   change all three.
4. **The accepted RFC's sketch of `scoped`** (levels over every
   namespace) predates the root-only decision of commit `42d3be69`; the
   two-list form `scoped own root` matches it.
5. **An ambiguity cannot come from one whole listing** under "own
   namespace, then root only" with one file per name, so the sema fixture
   for it needs an unread candidate.
6. **Whether a child inherits its parent's `lifecycle`** is not said.
7. **#290's body mentions booleans in tables**; the accepted RFC avoids
   them, and no key through dev.46 takes one.
8. **`find --kind` already means the record kind**, so the vocabulary
   kind needs another spelling.
9. **`0` already counts as present** for a required key (any number does);
   only booleans change when a key gains a `type`.
10. **A link to something that is not an asset is untyped whatever the
    vocabulary says**, so "a well-formed vocabulary decides every record"
    is false without a closure hypothesis.
11. **`vocab` may be declared as a citation kind today**
    (`.writfold/sources/vocab.toml`), which a built-in `vocab` kind would
    then refuse.

## Behaviour

Nothing ships with this RFC. Each rung's behaviour is in its RFC, and
every new output there is labelled planned. The status of each rung:

| Rung | Shipped (v0.6.0-dev.43) | Accepted, in flight (dev.44 to dev.46) | New in these RFCs (dev.47 to dev.50) |
|---|---|---|---|
| 1 Taxonomy | kinds, `required`, `lifecycle` | `is_a`, `[field.*]`, namespaces, reader tables, sema (#290, #291, #292, #298, #283) | the core model, `WF`, the grammar page |
| 2 Ontology | relations, lifecycles, `past`, `final` | `each_from`, `[needs]` (#293, #284, #294, #285) | `check`, sema parity |
| 3 Knowledge base | law V's places; `kb vocab`; `vocab check [--since]`; `context`, `impact`, `uses`, `delta`; record citations | counts in `vocab check` and `context` | `find --where`, `kb path`, `kb vocab next`, `kind=vocab` citations, the normal form (#296) |
| 4 Guardrails | gates; guard `require = ["gate:<id>"]`; the vocabulary gate recipe | record-bound receipts, gates on an edge (#295, #285) | query gates (`--expect`), `@record`, sema over gate names |

### A worked example

The harbor estate, through all four rungs. **Shipped today:** the three
files with the keys `kind`, `description`, `lifecycle`, `required`,
`from`, `to`, `states`, `edges`, `past` and `final`; `kb lint`; `kb
vocab`; `kb status --set` along a lifecycle. **Everything else below is
planned**, and each output is an illustrative shape that no binary has
printed.

Rung 1, the taxonomy:

```toml
# .writfold/vocabulary/kinds/workload.toml
schema = "writfold-asset-kind/1"
kind = "workload"
description = "Anything that runs"
required = ["locator"]
```

```toml
# .writfold/vocabulary/kinds/service.toml        (is_a and [field.*]: planned, #283)
schema = "writfold-asset-kind/1"
kind = "service"
description = "A deployed process with an API"
is_a = "workload"
lifecycle = "service"
required = ["criticality"]

[field.latency_budget_ms]
type = "integer"
minimum = 0

[field.criticality]
enum = ["low", "medium", "high"]
```

```toml
# .writfold/vocabulary/kinds/database.toml
schema = "writfold-asset-kind/1"
kind = "database"
description = "A store of records"
```

```toml
# .writfold/vocabulary/kinds/postgres-database.toml        (is_a: planned)
schema = "writfold-asset-kind/1"
kind = "postgres-database"
description = "A PostgreSQL database"
is_a = "database"
```

```toml
# .writfold/vocabulary/kinds/org/team.toml        (a namespace: planned, #298)
schema = "writfold-asset-kind/1"
kind = "team"
description = "A group answerable for workloads"
```

Rung 2, the ontology:

```toml
# .writfold/vocabulary/relations/owned-by.toml        (each_from and a qualified name: planned)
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
# .writfold/vocabulary/lifecycles/service.toml        ([needs]: planned, #285)
schema = "writfold-lifecycle/1"
lifecycle = "service"
states = ["planned", "active", "deprecated", "retired"]
edges = ["planned -> active", "active -> deprecated", "deprecated -> retired"]
past = ["active -> retired"]
final = ["retired"]

[needs]
"deprecated -> retired" = ["gate:decommission"]
```

Rung 3, the knowledge base. One asset:

```json
{"id": "harbor-api", "kind": "service", "name": "Harbor billing API",
 "locator": "https://harbor.example/api", "criticality": "high",
 "latency_budget_ms": 250, "lifecycle": "deprecated"}
```

Also `harbor-db` (a `postgres-database`), `team-harbor` (`"kind":
"org/team"`), `quay-worker` (a `service`, `active`), and the relationships
`owned-by__harbor-api__team-harbor`, `depends-on__harbor-api__harbor-db`
and `depends-on__quay-worker__harbor-api`.

```text
$ writfold kb lint                                   # a mistake, reported where it was made
error[ref.undefined]: kind "workloads" is not defined
 --> .writfold/vocabulary/kinds/service.toml:4:8
  |
4 | is_a = "workloads"
  |        ^^^^^^^^^^^ no .writfold/vocabulary/kinds/workloads.toml
  = help: did you mean `workload`?

$ writfold kb find --where 'is:database'
asset harbor-db [active] Harbor ledger database @inventory/assets/harbor-db.json:6
  via: postgres-database is a database @.writfold/vocabulary/kinds/postgres-database.toml:4
# coverage=complete records=7/7 matched=1 undecided=0 …

$ writfold kb find --where 'in:owned-by=harbor-api'
asset team-harbor [active] Harbor team @inventory/assets/team-harbor.json:4
  via: harbor-api owned-by team-harbor @inventory/relationships/owned-by__harbor-api__team-harbor.json:2
# coverage=complete matched=1 undecided=0 count=one …

$ writfold kb find --where 'is:service !out:owned-by'        # the owned-by file is broken
# note: 1 relationship file did not read, so "no owner" cannot be told for 2 services
# coverage=partial matched=0 undecided=2 answer=unknown reason=undecided …        (exit 2)

$ writfold kb path quay-worker harbor-db --rel depends-on
hop quay-worker depends-on harbor-api @inventory/relationships/depends-on__quay-worker__harbor-api.json:2
hop harbor-api depends-on harbor-db @inventory/relationships/depends-on__harbor-api__harbor-db.json:2
# coverage=complete hops=2 frontier=0 skipped=0 …

$ writfold kb vocab next harbor-api
step harbor-api deprecated -> retired [clean] @.writfold/vocabulary/lifecycles/service.toml:9
  needs: gate:decommission [open] for harbor-api
  next: writfold kb gate run decommission --record harbor-api
```

A decision cites the edge and an instance. The second token is shipped;
the first is planned:

```markdown
We retire harbor-api along ⟦cite kind=vocab id=lifecycle:service#edge:deprecated->retired def=9a41c0e2b7d35f10 seen=2026-12-02T10:00Z⟧
once ⟦cite kind=record path=inventory/assets/quay-worker.json state=active⟧ has moved off it.
```

```text
$ writfold kb stale                                  # later, someone removes the [needs] line
cite lifecycle:service#edge:deprecated->retired [changed] at kb@4ba5227faf95 needs gate:decommission → none @proposals/decision/2026-12-02-retire-harbor-api/proposal.md:14 !changed
```

Rung 4, the guardrail. The gate is a query with an expectation, bound to
the record it is run for:

```toml
# .writfold/gates/decommission.toml        (planned; the subject key is #295's to name)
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
$ writfold kb status harbor-api --set retired
writfold kb: refused: deprecated -> retired needs gate:decommission, which is open for harbor-api; next: writfold kb gate run decommission --record harbor-api (.writfold/vocabulary/lifecycles/service.toml:9)

$ writfold kb gate run decommission --record harbor-api
gate decommission [failed] mechanical fail exit=2 record=harbor-api … !failed
  asset quay-worker [active] Quay worker @inventory/assets/quay-worker.json:6
    via: quay-worker depends-on harbor-api @inventory/relationships/depends-on__quay-worker__harbor-api.json:2

$ writfold kb gate run decommission --record harbor-db      # a pass for another record
$ writfold kb status harbor-api --set retired               # still refused: that receipt is not about harbor-api
```

After `quay-worker` is retired, the gate passes for `harbor-api` and the
change is clean. The decision's first citation is fresh again only if the
edge still carries its need.

## Design

### Validation, end to end

| Layer | Check | Proved or tested | Issue |
|---|---|---|---|
| lexical, TOML | reader faults at `file:line:col` | tested: golden diagnostics; the grammar differential | #290; #303 |
| schema keys | closed keys, types, required keys | tested: a golden per fault; key sets pinned | shipped; #283 to #285; #303 |
| references | `scoped` and `qualified`; undefined and ambiguous, at the reference | resolution proved (`scoped_own_first`, `scoped_ambiguous_never_one`, `scoped_one_from`); reporting tested | #298, #291 |
| well-formedness | `WF` | Lean `check ↔ WF` proved; the Rust sema tested, with case parity | #300, #302, #291 |
| records | places, `Fit.all`, `conforms` | proved (law V; `isA`, `typed`, `counted`; `Fit.fits_iff`, `wf_decides`); finding the words tested | shipped; #292, #293, #283, #284; #301 |
| transitions | `way_of`, `change`, `pass_named`, record-bound receipts | proved (law T, law L; `gated_clean_iff`, `miscounted_never_clean`; `bound`); the JSON edit and Git reads tested | shipped; #294, #295, #285 |
| citations | resolve, pin, verdict | `cited` and `verdict::declared` proved; digests, token IO and lint tested | #305 to #307 |
| queries | match, none, path, next | `holds`, `matched`, `any`, `chain`, `takes` proved; parsing, SQL and the search tested | #309 to #314 |
| guardrails | `expect`; guard `decide` | proved (`expect_none_needs_whole`; the shipped `unknown_never_passes`); argv and substitution tested | #316 to #318 |

### Lean modules

In progress for dev.44 to dev.46: `Calculus/Kinds.lean` (#292),
`Calculus/Namespaces.lean` (#298), `counted` in `Calculus/Vocabulary.lean`
(#293), `gated` and `owed` in `Calculus/Life.lean` (#294). New here:
`Calculus/Ontology.lean` (#300), `Calculus/Instance.lean` (#301),
`Calculus/Query.lean` (#309, #316), `cited` in `Calculus/Referent.lean`
(#305), `Life.next` in `Calculus/Life.lean` (#309). `proofs/Calculus/`
imports nothing outside itself (`mutants.py` refuses any other import), so
none of this uses Mathlib.

### Schema names

One new name: `writfold-vocabulary/1`, the normal form
([#296](https://github.com/writfold-dev/writfold/issues/296)), with its
`[[sort]]` row under `Calculus.Thing.index` in the commit that introduces
the literal. No new KB kind, no new directory, no new vocabulary file.

## Compatibility and reversibility

This RFC changes nothing on its own. Each child RFC states its own case;
in each, a newer file read by an older binary fails closed, with one
exception that is stated: an older binary reads a `kind=vocab` citation as
a time-based kind and never ages it, so the binary is rolled out first.

## Alternatives

- **One RFC for all four rungs.** It would be reviewed and amended as one
  unit, though the rungs ship three milestones apart and citations and
  queries can be rejected independently.
- **Fold it into the expressiveness RFC.** That RFC is accepted and in
  flight for dev.44 to dev.46; rewriting it under the work would move the
  ground. It is extended by reference.
- **Adopt a standard's ladder** (SKOS for the taxonomy, OWL for the
  ontology, SHACL for constraints, SPARQL for queries). The owner decided
  the source is structural TOML on 2 December, and the expressiveness RFC
  records why: none of those has a remainder, so each certifies on a
  partial scan. They stay projections of the normal form, built when a
  consumer is named.
- **Do nothing and let each feature define its own terms.** The eleven
  findings above are what that costs.

## Evidence and tests

The gates for each issue are quality, unit and, for decision logic,
`scripts/release claims`. This commit is documents only:
`python3 scripts/rfc_frontmatter.py` passes with the five new files and
their registry rows.

## Rollout

Order inside each milestone: calculus, kernel, wiring, docs. dev.43 was
releasing when this was written and is untouched; dev.44 to dev.46 are as
the expressiveness RFC set them.

| Milestone | Issues | Ships |
|---|---|---|
| dev.47, the ontology as one model | [#300](https://github.com/writfold-dev/writfold/issues/300), [#301](https://github.com/writfold-dev/writfold/issues/301), [#302](https://github.com/writfold-dev/writfold/issues/302), [#303](https://github.com/writfold-dev/writfold/issues/303), [#296](https://github.com/writfold-dev/writfold/issues/296), [#304](https://github.com/writfold-dev/writfold/issues/304) | `Ontology.lean` and `Instance.lean`; sema parity; the grammar corpus and test; `kb vocab --json`; the guide in four rungs |
| dev.48, citations | [#305](https://github.com/writfold-dev/writfold/issues/305), [#306](https://github.com/writfold-dev/writfold/issues/306), [#307](https://github.com/writfold-dev/writfold/issues/307), [#308](https://github.com/writfold-dev/writfold/issues/308) | `cited` and `verdict::declared`; `kind=vocab` tokens; `lint --records`, `uses` and `context` over references; docs |
| dev.49, the KB speaks the ontology | [#309](https://github.com/writfold-dev/writfold/issues/309), [#310](https://github.com/writfold-dev/writfold/issues/310), [#311](https://github.com/writfold-dev/writfold/issues/311), [#312](https://github.com/writfold-dev/writfold/issues/312), [#313](https://github.com/writfold-dev/writfold/issues/313), [#314](https://github.com/writfold-dev/writfold/issues/314), [#315](https://github.com/writfold-dev/writfold/issues/315) | `Query.lean` and its kernels; `find --where`; `context --rel`, `impact --rel`, `kb path`; `kb vocab next`; `delta --where`; docs |
| dev.50, guardrails | [#316](https://github.com/writfold-dev/writfold/issues/316), [#317](https://github.com/writfold-dev/writfold/issues/317), [#318](https://github.com/writfold-dev/writfold/issues/318), [#297](https://github.com/writfold-dev/writfold/issues/297), [#286](https://github.com/writfold-dev/writfold/issues/286), [#319](https://github.com/writfold-dev/writfold/issues/319) | `expect`; `--expect` and `@record`; sema over guardrails; lifecycle invariants; the worked journey; docs |
| Later | [#320](https://github.com/writfold-dev/writfold/issues/320), #280, #273 | owner questions; the parent issue; a PROV export. Not scheduled: imported namespaces, a LinkML export, an extracted sema kernel, typed mentions |

Moved by this RFC: #296 from Later to dev.47; #297 and #286 from Later to
dev.50. Cross-reference comments, with no change of scope, were left on
the in-flight #290, #291, #298 and #283.

## Unresolved questions

None before acceptance. Twelve owner questions, each with the default the
work proceeds on, are in
[#320](https://github.com/writfold-dev/writfold/issues/320): a record's
short `kind`; how a `[needs]` key matches an edge; a lifecycle through
`is_a`; the requirement names `[needs]` takes; vocabulary citations; the
query surface; booleans in the TOML subset; a field no value can satisfy;
the four reader faults; duplicates in `final`; the stem of a namespaced
relationship; and the milestones.

Not known when this was written, and not asked of the owner:

- how large the Lean proofs are, and whether `decide` settles the parity
  cases without help;
- whether a derived `asset_facts` table is needed (the latency fixture of
  #311 decides);
- the gate definition key that says "the subject is a record" (#295 names
  it);
- the names of the new warning codes (`policy.unbound-subject`, and those
  of #291's warnings), which are suggestions;
- `Calculus/Kinds.lean` and `Calculus/Namespaces.lean` were uncommitted
  work in progress when the sketches here were written against them, and
  may change before they land.

## Decision log

- 2026-12-02: the owner asked for the ontology-ladder formalization
  (taxonomy, ontology, knowledge base, guardrails) to be written into RFCs
  and formal reference documents and tracked as issues in milestones. This
  RFC and its four companions were drafted from a design report prepared
  the same day and accepted under the standing acceptance of 21 November
  2026, for the owner to review and amend afterwards. Decisions recorded:
  1. Four RFCs and one reference page, extending the vocabulary
     expressiveness RFC by reference.
  2. Milestones v0.6.0-dev.47 to dev.50, after dev.46; epic #299; #296
     moved to dev.47, #297 and #286 to dev.50; #280 and #273 stay in Later.
  3. Owner questions in one issue, #320, each with its default.
  4. Every claim about shipped behaviour was checked against `main` at
     `0e069a97`. Where the design report was wrong it was corrected, and
     each child RFC's decision log says where.
- 2026-12-02 (#333): implementation marked `partial`, checked against
  `main` at `0877962c` (v0.6.0-dev.52). dev.47 to dev.50 shipped (#296,
  #297, #300 to #319, all closed; the epic #299 closed in dev.50); the
  [ladder guide](../guide/ontology-ladder.md#where-each-claim-is-exercised)
  maps each rung to the test or recipe that exercises it. Open: the worked
  journey #286 (dev.57, under the
  [journey RFC](2026-12-02-knowledge-journey-completion.md)), the owner
  questions #320, and #280 and #273 in Later.
