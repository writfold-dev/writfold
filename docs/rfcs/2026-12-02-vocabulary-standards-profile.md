---
rfc: "2026-12-02-vocabulary-standards-profile"
title: "Vocabulary standards profile: reproducible comparison and a derived interchange view"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-02
issue: "https://github.com/writfold-dev/writfold/issues/329"
milestone: "v0.6.0-dev.53"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Vocabulary standards profile

## Summary

This is the design of the two pieces of work the
[standards decision](2026-12-02-ontology-standards-decision.md) keeps:
the replayable comparison (#329, v0.6.0-dev.53) and the derived projection
(#330, v0.6.0-dev.54). The decision itself, its measurements and the
options it declined are in that RFC and are not repeated here. Native
structural TOML stays the only source (#282).

The product remains Git text plus a rebuildable SQLite index and a static
binary. Nothing here adds an OWL reasoner, a SPARQL runtime, an ODRL
evaluator, remote imports, an RDF crate or a Python dependency to the
product. A pinned external validator runs in the developer fixture only.

## Proof obligations

No new kernel and no new theorem. The comparison changes no product
decision, and the projection is rendering: it admits and refuses nothing.

| Operation | Law | Kernel | Link |
|---|---|---|---|
| Whether an export is whole | U | `account::remainder`, `account::whole` (shipped, proved in `proofs/Writfold/Account.lean`) | to `Calculus.remainder` and `Calculus.whole`, as shipped |

Each entity of the normal form (`kb vocab --json`) and each selected record
is classed by the caller as carried (`Judged`), set out by a named rule of
the profile (`DeclaredOut`: lifecycle changes, gated edges, invariants,
citations, the query surface), or left over (`Remainder`: unread, an end
that does not resolve, a construct the profile does not name). The export
says `whole` only when nothing is left over. The classing is tested; a test
removes a profile row and expects `partial`.

**Withdrawn on 2 December 2026** (see the decision RFC): the seven theorems
this section first proposed for the projection
(`project_supported_or_refused`, `project_targets_exact`,
`project_identity_injective`, `structural_projection_iff`,
`project_distinct_targets`, `project_remainder_preserved`,
`structural_pass_not_admission`). The remainder property is law U as
shipped. The equivalence would need a Lean model of SHACL's components that
nothing else in the product uses; it becomes an obligation again only if a
projection result is ever read by an admission path or a standard becomes a
source. The mutants listed with them stay as test cases of the fixture:
discard an unsupported constraint, mark an unread parent whole, merge two
identifiers, count two records to one target as two owners, discard an
inherited bound, turn an engine error into a pass.

Tested, not proved: reading TOML and JSON, resolving source paths, minting
IRIs, escaping RDF terms, writing N-Triples, starting the pinned validator
and reading its report. The external validator is trusted for its reported
result and checked by the fixture; it is never described as Lean-verified.

**Referent:** the declarations of one vocabulary identity and the asset and
relationship records of one snapshot. **Universe:** those entities; the
manifest lists what the profile sets out and what is left over, separately.
**Site:** export and comparison. No admission effect.

## Motivation and evidence

At main `7a0305ecc2ca` (v0.6.0-dev.52), the
[expressiveness RFC](2026-12-01-vocabulary-expressiveness.md) records the
native source choice, but its external-toolchain scorecard is explicitly
from memory. [#282](https://github.com/writfold-dev/writfold/issues/282)
asked for shared authored examples and reproducible results.
[#286's follow-up](https://github.com/writfold-dev/writfold/issues/286#issuecomment-7343409377)
says the common-subset standards run remains undone.

The earlier seven-case pySHACL report is historical evidence, not a
reproducible current fixture. This RFC supplies that missing evidence
without treating the source choice as proof that interoperability has no
value.

## Behaviour

### The fixture (#329, v0.6.0-dev.53)

A repository fixture and an offline replay command. No product flag.

- `fixtures/vocabulary-interop/cases/<case>/`: the native declarations and
  records, a reference shapes graph and data graph written by hand, and the
  expected outcome of each side.
- `fixtures/vocabulary-interop/lock.txt`: the validator and its
  dependencies by version and hash. The seed is what the decision RFC ran:
  pySHACL 0.40.2 on rdflib 7.6.0. Never "latest".
- `scripts/vocabulary-interop`: replays a named `writfold` binary and the
  locked validator, offline after setup, and keeps a report per case: the
  native verdict and diagnostics, the raw validation report, and whether
  the pair is expected to agree.

The thirteen cases the decision RFC ran are the seed: `c01` to `c11`, `l1`,
`l2`. The matrix below adds the rest. An unsupported construct, a failed
start and a malformed report each have their own result and never read as
conforming. A hand-written shapes graph is a test oracle and never a second
production schema.

In the same milestone, with no code: the grammar reference gains the
**standards map** (one row per construct: the standard term it is the
checked reading of, or "Writfold only" with the reason) and the **growth
rule** of the decision RFC.

### The projection (#330, v0.6.0-dev.54)

```text
writfold kb export --shapes [--base IRI]
writfold kb export --graph  [--base IRI]
writfold kb export --manifest
```

- `--shapes` prints the vocabulary: each kind as an `rdfs:Class` that is
  also a `sh:NodeShape` (an implicit class target), `is_a` as
  `rdfs:subClassOf`, and the constraints of the table below.
- `--graph` prints the asset and relationship records. A relationship
  record is a node with its type, ends, status and evidence. For a relation
  with `each_from`, a direct edge is added per distinct live target, as the
  shipped count reader computes them, each with a trace to its records.
- `--manifest` prints, as JSON, the profile name, the vocabulary identity,
  what was carried, what the profile sets out and what is left over.
- Output is N-Triples in sorted order, one triple per line, with
  deterministic blank-node labels, so that two runs are byte-equal and a
  diff is a diff of facts. It is written by hand: IRIs are built from names
  the grammar already restricts, and only string literals need escaping.
- The last line is a `#` comment (legal in N-Triples) with the usual
  trailer and `export=whole|partial carried=N set_out=N left=N`. Exit 0
  when whole and 2 otherwise, as `kb vocab check` exits on an unknown.
- `--base` defaults to `urn:writfold:`. Nothing is minted under a web
  domain (owner question 2 of the decision RFC).

`kb export --prov` (#273) joins the same verb when it has a consumer and
reuses these names. If the manifest is given a schema name
(`writfold-export/1`), its `[[sort]]` row lands in the same commit and one
claims run records it.

## Design

### One authority and a bounded profile

Production TOML and record files remain authoritative. The normal form
from `kb vocab --json` is a derived input to the projection, not another
file users must keep synchronized. Independently authored shapes exist
only as test oracles for the small comparison corpus.

| Native concept | Candidate standard representation | Condition for parity |
|---|---|---|
| Qualified kind / `is_a` | RDFS class / `rdfs:subClassOf` | Exact name map and ancestor closure; no domain/range inference substituted for validation |
| Scalar field | SHACL datatype and range components | Exact string/boolean representation; signed 64-bit integer limits and no coercion |
| String enum | `sh:in` | Same literals, with inherited constraints conjoined |
| Required typed scalar | Minimum count plus its value constraint | Preserve non-empty semantics; presence alone is insufficient for strings |
| Relation endpoints | SHACL class/node constraints | Same resolved endpoint identities and kind membership |
| `one`, `some`, `at-most-one` | SHACL min/max count | Same subject set, live-status filter and distinct-target policy |
| Lifecycle / gate / current evidence | Writfold execution semantics | Explicitly outside structural equivalence |
| Unread scope / unresolved name | Coverage manifest and Writfold verdict | Never inferred from SHACL conformance |

The first profile rejects nested values, unsupported field constraints and
unresolved mappings within its claimed structural scope. Required fields
without a supported value interpretation need an explicit refusal or a
profile extension, not a guessed translation. Missing optional fields,
present nulls, wrong types and out-of-range numbers need separate fixtures;
the projector must not turn an invalid present value into absence.

An illustrative comparison, not a new authoring requirement:

~~~toml
schema = "writfold-asset-kind/1"
kind = "service"
description = "A service with a bounded latency budget"
required = ["latency_budget_ms"]

[field.latency_budget_ms]
type = "integer"
minimum = 0
~~~

Its structural field shape uses `sh:minCount 1`, `sh:maxCount 1`,
`sh:datatype xsd:integer`, `sh:minInclusive 0` and the signed-i64 upper
limit. The mapping must also define which nodes are targeted and how JSON
integers become RDF literals. A shape fragment without those decisions is
not a complete comparison.

### Preserve relationship records and coverage

Represent every authored relationship as an identified resource carrying
its source, relation type, endpoints, status and evidence references.
A direct edge used for cardinality is a derived convenience with trace
links to those resources. Reuse the current count reader's status rules;
do not introduce a different meaning of an active link in the exporter.

Emit a manifest containing the profile version, vocabulary identity,
snapshot identity, selected targets, source map and in-scope remainder.
Execution obligations outside the structural profile are listed as
deliberate exclusions. Unsupported structural obligations are failures of
that profile and cannot be put in the exclusion list to manufacture parity.

### The comparison matrix

| Case | Required observation |
|---|---|
| Postgres subtype used where Database is expected | Same positive membership |
| Child inherits a required field or stronger bound | No ancestor constraint is dropped |
| Text instead of integer; negative budget; bad enum | Both structural paths reject |
| Missing required value; null; zero; false | Each follows its documented type/presence semantics |
| Zero, one, two distinct owning teams | Matching cardinality verdicts on complete input |
| Two links to the same resolved team | One distinct owner |
| Closed link mixed with live links | Same shipped status policy |
| Unread parent or unresolved endpoint | Incomplete/refused projection; no clean equivalence claim |
| One relationship file unread | Structural graph result and Writfold unknown retained separately |
| Empty target set or no vocabulary | Vacuous structural success is not Writfold conformance |
| Conflicting inherited constraints | Unsatisfiable instances; preserve existing warning severity |
| Same short name in two namespaces | Exact qualified resolution, no guessed merge |
| Unsupported shape/native key | Named refusal, never silent omission |
| Checker missing, crashes or malformed output | Engine error/unknown, never pass |
| Stale receipt or a receipt for another service | Writfold refuses regardless of structural result |

### Standards rationale

RDFS supplies vocabulary and subclass relations; SHACL validates a supplied
graph against constraints. SHACL has datatype and cardinality components.
Writfold's responsibility for accounting for the requested universe
therefore belongs alongside structural validation. It is not evidence
that SHACL cannot express an ownership constraint. OWL's identity and
inference semantics should not be used as a proxy for SHACL's validation
semantics. SKOS concept hierarchy, if later needed for labels, must not
silently become class inheritance.

Primary references, checked 2 December 2026:
[RDFS](https://www.w3.org/TR/rdf-schema/),
[SHACL](https://www.w3.org/TR/shacl/),
[RDF concepts](https://www.w3.org/TR/rdf11-concepts/).
This RFC makes no claim that a particular Rust crate or external tool
currently satisfies Writfold's deployment requirements.

## Compatibility and reversibility

No source format changes are required for the experiment. Removing its
projection leaves native records and decisions intact. A later importer
must reject constructs outside the accepted profile and produce a
reviewable native diff; it cannot install a second live authority.
The owner permits pre-alpha format changes; no compatibility layer is
required by this proposal.

## Alternatives

Native authoring with a derived export is the decision; the
[decision RFC](2026-12-02-ontology-standards-decision.md) weighs the others
with measurements. A bounded importer and further targets (JSON Schema,
LinkML, JSON-LD) wait for a named consumer in #337. A second, continuously
read frontend and a full reasoner were declined there.

## Evidence and tests

Run the matrix on the actual released/native implementation, not only a
Python reimplementation. Retain expected/actual reports and minimal
counterexamples. A table of costs records setup, offline replay, runtime
dependencies, diagnostics, supported semantics and maintenance burden.
Run quality/unit and proof gates for any new product kernels; a
developer-only fixture runs its own validation and the relevant repository
checks. This is a correctness experiment, not a new benchmark programme.

## Rollout

1. #329 (M, v0.6.0-dev.53): the fixture, the replay script, the standards
   map and the growth rule.
2. #330 (M, v0.6.0-dev.54): `kb export`, tested by the fixture with the
   generated graphs in place of the hand-written ones. The hand-written
   ones stay as the oracle.
3. #286 (v0.6.0-dev.57): the journey replays the comparison.
4. #337 (Later): an importer and further targets, on a named consumer.
   #273 continues to own PROV export.

## Unresolved questions

For the implementer, before #330 is wired: the exact trailer keys and the
manifest's JSON keys, recorded here as built. Neither needs the owner. The
namespace default is owner question 2 of the decision RFC.

## Decision log

- 2026-12-02: drafted at the owner's request after review of dev.52. Preserve
  #282 as the historical native-source choice; track missing comparative
  evidence in #329 and projection work in #330. No equivalence experiment
  or new proof was executed while authoring this proposal.
- 2026-12-02 (triage): accepted under the standing acceptance of 21
  November 2026, as amended by the
  [standards decision](2026-12-02-ontology-standards-decision.md), which
  ran thirteen of the cases and took the source decision this RFC had left
  to the experiment. Amended: the summary; the proof obligations (the seven
  proposed theorems withdrawn, the law U link in their place); the fixture
  layout with its seed pins; the exact `kb export` surface; the rollout
  into v0.6.0-dev.53 and dev.54. The design sections are unchanged.
- 2026-12-02 (#329, #333): implementation marked `partial`. The fixture
  is built: `fixtures/vocabulary-interop/` with 31 cases, the replay
  command `scripts/vocabulary-interop`, and a recorded replay on the
  v0.6.0-dev.52 release (31 of 31 met their expectations). The standards
  map and the growth rule are in the
  [grammar reference](../writfold/vocabulary-grammar.md#the-standards-map).
  Open: the projection, `kb export` (#330, dev.54).
