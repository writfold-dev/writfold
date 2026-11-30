---
rfc: "2026-11-30-project-ontology"
title: "Versioned project ontology over Git records"
status: draft
implementation: not-started
authors:
  - tknawara
  - codex
created: 2026-11-30
updated: 2026-11-30
issue: "https://github.com/writfold-dev/writfold/issues/255"
milestone: "Later"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Versioned project ontology over Git records

## Proof obligations

Proposed boundary: small pure kernels resolve the semantic input closure,
account for its universe, and judge a pinned external checker's report. The
checker implements the domain validation language. Writfold's kernel decides
whether that result is usable evidence for a configured operation.

State each new operation's laws in proofs/Calculus, link its Aeneas translation
in proofs/laws.toml, and regenerate laws.md before wiring. Reuse the resolved
referent, accounted universe, evidence and admission laws and the shipped Vale
adapter pattern. Proposed obligations, not existing theorems:

- ontology_same_facts_same_result: the same classified checker result, pins,
  coverage and policy give the same admission and diagnostic classification.
- ontology_complete_conformance: Conforms requires a usable report and the
  complete declared data/shape/target universe, with no unsupported semantics,
  unread input or work remainder. An explicitly allowed empty universe is
  distinct from a missing required target.
- ontology_violation_has_witness: Violates identifies the constraint, subject
  and supported report finding; missing input alone is not a domain violation.
- ontology_unknown_never_admits: missing/wrong checker, exit/report mismatch,
  errors, unsupported features, cut output and incomplete coverage cannot meet
  a configured conformance gate.
- ontology_identity_is_explicit: labels, SKOS hierarchy and lexical similarity
  cannot merge entity identities or establish logical subclassing.
- ontology_projection_preserves_origin: RDF/SQLite projection cannot promote
  a mention, candidate or reported assertion to accepted or checked evidence.
- ontology_binding_exact: data, shape, vocabulary, profile, exporter, checker
  environment and policy revisions are all part of the result's binding.
- ontology_order_independent: file enumeration and report-row/blank-node order
  cannot choose between conflicting declarations or change admission.

Mutants: drop a required input/target; accept an unknown predicate as implemented;
accept a wrong checker or a truncated report; trust exit 0 without the report;
promote an alias/mention; reuse a result after shape/profile drift; count an
empty report as complete coverage; choose the first conflicting mapping.

Tested and unproved: RDF/Turtle and report parsing, raw source decoding,
snapshots and inventory gathering, process isolation, Git/file IO, SQLite writes
and rendering. Pure profile, identity and projection decisions introduced by
Writfold follow the proof plan below; the source-to-fact link remains explicit. The external SHACL algorithm is
trusted and tested, not covered by Writfold's Lean proofs. Structural conformance
does not prove domain assertions true. Reproducibility of the external engine
must be checked under its pinned environment; the pure-kernel law is conditional
on the classified facts it receives.

Referent: a declared semantic dataset at one exact KB snapshot and definition/
checker closure. Universe: all declared inputs, selected subjects and applicable
shapes; unsupported, unreadable and omitted members are named. Site: explicit
lint/check and configured gates. Passive reading runs no external checker.


The owner additionally requested Lean coverage for every decision-bearing notion.
Apply the [cross-cutting proof plan](2026-11-30-knowledge-cycle/proof-plan.md):
every new Writfold-owned semantic interpretation, projection/normalization and
admission decision needs a Calculus law and a link to its actual extracted Rust
operation before wiring. Existing proof-backed decisions are reused. The RDF
parser, third-party engine, SQLite and IO are not thereby proved. The
[worked notions](2026-11-30-knowledge-cycle/worked-notions.md) distinguish
structural examples, existing decisions and new proof obligations.

## Summary

Make domain meaning explicit with existing semantic languages, retained as Git
text alongside ordinary records, and keep SQLite a disposable projection.

The amended first slice uses SKOS/RDFS for vocabulary/classes and SHACL Core
for structural checks, expressed in Turtle. Prefer a pinned external checker
adapter to building another ontology/constraint interpreter. TOML configures
files, pins and use sites; it is not the domain language.

The [authoring walkthrough](2026-11-30-knowledge-cycle/authoring.md) shows a user
defining Package/Contract, creating two entities, asserting a relationship and
checking endpoint/property requirements. The [semantic tools comparison](
2026-11-30-knowledge-cycle/semantic-tools.md) covers SHACL engines, PROV-O, ODRL,
SWRL and Omnigraph. These remain draft choices for grooming.

Reuse canonical tools, skills, gates, plans and run identities. A semantic
projection must not create a second operational authority.

## Motivation

The initial snapshot 611cc1b4c8ac4e524dfb4e6158d75a710b59e179 already had
assets, relationships, aliases, provenance and bounded graph reads. Those do
not constitute a project-authored domain vocabulary or relation contract.

The follow-up review at df4a4629dbf5cedb1092079b4e2898054cc266e6 establishes
that execution transitions already have substantial formalization. The missing
work is connecting shared domain semantics and exact knowledge premises to
those transitions.

The owner's subsequent messages explicitly ask how users author entities and
relationships, whether Omnigraph supplies that surface, and whether SHACL,
SWRL, PROV-O and ODRL could be integrated like Vale. This amendment treats
standard language reuse as the preferred direction rather than assuming a
new all-TOML ontology schema.

## Behaviour

A maintainer authors a small local vocabulary and shape set once. Users or
agents add records using those definitions, with stable identities and exact
source evidence when claims need to support an operation.

The worked example proposes:
- .writfold/ontology/build/ontology.ttl: concepts, classes and properties;
- .writfold/ontology/build/shapes.ttl: supported SHACL constraints;
- knowledge/build/*.ttl: domain entities and individually identified assertions;
- .writfold/ontology/build.toml: local input inventory and checker/profile pins.

These are new optional formats, not supported behavior today. The implementation
must add explicit readers, indexing and source/citation-coverage accounting for
the declared Turtle roots. Existing JSON/Markdown records remain useful and may
be projected through explicit mappings. Each fact has one editable authority;
do not keep independently editable copies in two formats.

A proposed knowledge.shacl adapter reports conformance, witnessed violations,
or Unknown with reasons and coverage. Its precise invocation/configuration
format is a grooming decision. Neither a raw checker pass nor an empty report
proves that every required record was supplied. Conformance never assigns a
claim's accepted/verified state.

## Design

### Vocabulary and identity

Use named concepts and explicit preferred/alternative labels. Keep SKOS broader/
narrower relationships distinct from RDFS subclassing, containment, dependency,
support, replacement and identity. Mapping an existing Writfold ID to an RDF URI
must be explicit and unambiguous; aliases are discovery aids.

The first profile supports explicit types/properties and documented SHACL class
handling of declared subclass paths. It provides no generic OWL/SWRL reasoning,
identity merging or natural-language applicability evaluator. Unsupported
semantics cannot be silently ignored. Exact extension/profile versions make
the distinction between retained annotations and interpreted constructs visible.

### External checker and evidence

Start by qualifying one SHACL checker against one profile. For the Rust-native path,
qualify Rudof's focused shacl crate; pySHACL is the already exercised reference
for the examples. The [Rust review](2026-11-30-knowledge-cycle/rust-stack.md)
compares parser/model/query components and the dependency qualification needed. Reuse the Vale contract:
pinned executable and environment, complete input/profile binding, a bounded
structured report, a known failing canary and a small proved result kernel.

Require coherent input snapshots, matching process/report outcomes and complete
declared coverage. A checker error, missing dependency, wrong version, timeout,
unsupported feature or missing input is Unknown. Report location/shape IDs map
back to exact source records. Retain the raw report alongside normalized results.
A changed ontology, shape, source, adapter or runtime pin invalidates current
admission.

No network imports, arbitrary SPARQL constraints, SHACL-JS or iterative advanced
rules in the initial profile. Readers do not install tools, fetch schemas or run
validators. A project that has no semantic check never needs the executable.

### Projection and claim qualification

SQLite remains derived from the retained source inventory and extractor/profile
versions. Rebuild equality is equality of canonical semantic rows, not SQLite
file bytes or arbitrary RDF serialization. Preserve assertion IDs and a reverse
map from projected triples to all source assertions. Distinct scopes and origins
must survive; duplicate restatements are not independent evidence.

#256 owns claim lifecycle, applicability and PROV-O mapping. #257 owns knowledge
premises and any narrow ODRL-to-admission profile. General rule inference remains
a separately groomed extension with explicit premise/rule revisions. A graph
path alone establishes neither implication, causation nor authorization.

### Protocol boundaries

Reuse KB write and index-publication protocols. If installation of a closure or
publication of check evidence adds a real multi-file atomic operation, extend
KbWrite and its crash tests. Do not introduce a persistent service or a second
worker-phase machine to run a one-shot validator.

## Compatibility and reversibility

No existing record is silently reinterpreted or automatically rewritten into
RDF. Ordinary knowledge-base reading remains available without an ontology.
Unknown semantic inputs can remain inspectable as text but cannot meet a
configured semantic obligation. Removing an adapter leaves source data and
historical receipts reviewable; it does not make an owed check pass.

Writfold is pre-alpha (#105/#107); choose the simpler representation after
grooming without maintaining needless experimental compatibility. Preserve
history and do not relabel old receipts.

## Alternatives

| Option | Assessment |
|---|---|
| Existing conventions only | Least work, but domain meaning remains reconstructed from prose |
| A custom TOML ontology DSL and internal validator | Familiar syntax, but Writfold would own language/inheritance/constraint semantics; not the preferred first slice |
| RDF/Turtle + SKOS/RDFS + pinned SHACL checker | Preferred: standard authoring and checks over Git data, with a bounded Writfold adapter |
| Full RDF/OWL/SWRL runtime immediately | More expressiveness and engine/termination/profile obligations than the first case requires |
| Omnigraph | Valuable typed schema, query and storage implementation; a separate authority/runtime decision with a still-open relocation requirement |
| Optional derived Omnigraph projection later | Possible without changing Git authority, provided it is disposable and preserves exact record mapping |

See the dated [tool/storage review](2026-11-30-knowledge-cycle/semantic-tools.md).
It records the open relocation RFC and implementation PR, not a claim that the
maintainers ignored the report or that a current binary was retested.

## Evidence and tests

Check the authoring example with a pinned real engine: valid records, missing
required property and wrong endpoint type. Separately test the adapter contract:
missing file, unknown mapping, wrong engine/profile, unsupported constructs,
zero targets, truncated/malformed report, exit/report disagreement and drift.

Compare incremental projection with a rebuild and preserve source/assertion
mapping. Pure admission decisions need calculus laws and Lean proofs before
wiring; the parser, engine correctness and IO remain tested boundaries.
No benchmark, paid model or comparative retrieval trial is requested.

## Rollout

All work remains Later, pending owner grooming:
1. Agree the standard language/profile and validate the small authored example.
2. Prove the adapter's binding/coverage/result decisions.
3. Add readers/projection and explicit checker integration.
4. Connect exact claim revisions to #257 and the cycle contracts.
5. Consider provenance/policy/rule extensions as separately selected slices.

## Unresolved questions

- Confirm the smallest standard profile and one pinned checker/runtime.
- Choose authoritative RDF roots versus projected existing records per use case.
- Fix URI mapping, input inventory, report limits and the CLI/JSON contract.
- Decide whether any required task needs a richer property or policy expression.
- Split #255 into independent implementation slices during grooming.

## Decision log

- 2026-11-30: Added the owner's Rust-library review, worked examples across
  Writfold notions and proof-first semantic/refinement requirements. New
  language examples do not claim new product code or Lean proofs are shipped.

- 2026-11-30: Drafted at the owner's request for RFCs/issues to groom later.
- 2026-11-30: Amended on the owner's taxonomy/transition and authoring follow-up.
  Preferred standard vocabularies and a SHACL adapter over a bespoke ontology
  language; added PROV-O/ODRL/SWRL and a source-checked Omnigraph comparison.
  This updates planning only. Status remains draft/not-started.
