---
rfc: "2026-12-02-vocabulary-standards-profile"
title: "Vocabulary standards profile: reproducible comparison and a derived interchange view"
status: draft
implementation: not-started
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-02
issue: "https://github.com/writfold-dev/writfold/issues/329"
milestone: "Later"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Vocabulary standards profile

## Summary

Keep the native structural TOML source selected by #282 while completing
the comparison that decision requested. #329 owns the reproducible
experiment and the resulting profile decision; #330 owns the derived
projection that the experiment consumes. A public export or an alternative
authoring frontend follows a recorded result, not an assumption about a
standard's limitations.

The product remains Git text plus a rebuildable SQLite index and a static
binary. This RFC proposes no full OWL reasoner, general SPARQL runtime,
ODRL evaluator, remote imports or production Python dependency. A pinned
external validator may run in the developer fixture. Its execution and
deployment costs must be measured and reported before runtime adoption.

## Proof obligations

The comparison itself changes no product decision. The following are
obligations for #330's finite abstract projection, before its results
can be used by any admission path. The theorem names are proposed work,
not claims that proofs exist.

| Operation | Proposed theorem | Meaning |
|---|---|---|
| `project(profile, vocabulary, records)` | `project_supported_or_refused` | Every constraint selected by the profile is represented, or the result names what it cannot represent |
| Target and identifier mapping | `project_targets_exact`, `project_identity_injective` | Each selected record has exactly its intended target and distinct resolved identities remain distinct |
| Bounded structural interpretation | `structural_projection_iff` | For well-formed, complete, supported inputs, native structural satisfaction equals the formal interpretation of the projected constraints |
| Relationship projection | `project_distinct_targets` | Duplicate links to one resolved target count once; two distinct targets remain two |
| Input accounting | `project_remainder_preserved` | Unread or unresolved in-scope input never yields a whole projection |
| Evidence adapter, if later added | `structural_pass_not_admission` | A structural report alone does not establish scope, currency, provenance or permission |

The abstract structural interpretation covers the exact SHACL components
selected below. It must be defined against their normative semantics;
calling a bespoke predicate "SHACL" does not prove agreement with SHACL.
The result is not a proof of an external engine or serializer.

Reuse laws R, U and V, the existing scope accounting and the pin/gate
kernels. Add conformance links or explicit out-of-scope register entries
before wiring. Mutants: discard an unsupported constraint; mark an unread
parent whole; merge two identifiers; count duplicate relationship records
as two owners; discard an inherited bound; turn an engine error into a
pass. Each must fail its named property or boundary test.

Tested boundaries: reading TOML and JSON, resolving source paths, interning
names, escaping RDF terms, serializing the graph, launching the pinned
validator and interpreting its report. The external implementation is
trusted for its reported structural result and checked by differential
fixtures; it is never described as Lean-verified.

**Referent:** selected structural constraints of named vocabulary
declarations and identified records at one captured snapshot.
**Universe:** those declarations and records plus the relationships needed
for counts; the manifest lists excluded classes of obligation and unread
or unresolved inputs separately.
**Site:** comparison/export first, with no admission effect. A later gate
adapter must retain the existing unknown/refusal posture.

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

The first deliverable is a repository fixture and offline replay command,
not a new public CLI flag. Suggested layout:

- `fixtures/vocabulary-interop/cases/`: native declarations, input records,
  an independently authored reference shapes graph and expected outcomes.
- `fixtures/vocabulary-interop/profile.json`: exact supported constructs,
  target selection, numeric limits, status filtering and intentional gaps.
- `scripts/vocabulary-interop`: replay a named Writfold binary and the
  checker version recorded by the fixture lock.
- A retained report per case: native structural result, raw validator
  result, Writfold scope verdict, diagnostics and source mappings.

These paths are proposals and do not exist merely because this RFC does.
The implementation must select and record actual checker versions,
dependency hashes and invocation flags. Do not use "latest". Installation
may fetch dependencies during setup; the replay must then work offline.
An unsupported construct, invocation failure or malformed report has its
own result and never appears as conforming.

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

Native-only authoring plus a derived export is the default to evaluate.
A bounded standards importer may be useful if it reduces real authoring or
integration work; a continuously interpreted second frontend costs more
and needs its own lowering contract. A full reasoner is outside this
problem. LinkML is an alternative generator to measure if a consumer needs
it, not an assumed replacement or mandatory Python runtime.

## Evidence and tests

Run the matrix on the actual released/native implementation, not only a
Python reimplementation. Retain expected/actual reports and minimal
counterexamples. A table of costs records setup, offline replay, runtime
dependencies, diagnostics, supported semantics and maintenance burden.
Run quality/unit and proof gates for any new product kernels; a
developer-only fixture runs its own validation and the relevant repository
checks. This is a correctness experiment, not a new benchmark programme.

## Rollout

1. #329 (M, Later): define and replay the common subset, using a small
   prototype projector as needed. Amend the source-choice rationale.
2. #330 (L, Later): harden the projection and its formal mapping after the
   profile is established. The fixture is its initial named consumer.
3. #286: include the comparison artifact in the complete journey.
4. Public export/import exposure needs a follow-up RFC amendment recording
   the consumer and exact CLI. #273 continues to own PROV provenance export.

The prototype in step 1 prevents a circular dependency between comparison
and production-quality projection.

## Unresolved questions

Before a public interface is accepted: exact supported-profile version,
checker/version pin demonstrated by #329, and whether its evidence warrants
an importer. None prevents executing the comparison or continuing native
features.

## Decision log

- 2026-12-02: drafted at the owner's request after review of dev.52. Preserve
  #282 as the historical native-source choice; track missing comparative
  evidence in #329 and projection work in #330. No equivalence experiment
  or new proof was executed while authoring this proposal.
