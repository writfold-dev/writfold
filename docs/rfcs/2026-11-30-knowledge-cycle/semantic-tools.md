# Semantic languages and optional checkers

Draft design companion to #255/#256/#257/#258. The owner's follow-up on
30 November asks for the talk's vocabulary, validation, reasoning, provenance
and policy languages to be considered as integrations, like the existing Vale
adapter. No engine or policy language is installed in the product by this draft.

## Proposed division of responsibility

| Need | Language/model | Initial decision |
|---|---|---|
| Shared names and categories | SKOS | Use terms and explicit concept mappings |
| Classes and relationships | RDF/RDFS, serialized as Turtle | Use a documented small profile; keep files in Git |
| Structural validation | SHACL Core | Prefer an external checker adapter over a new constraint interpreter |
| Queries over the graph | SPARQL | Optional later query adapter; a query result is not a complete-world truth oracle |
| Derived assertions | SWRL or a bounded rule profile | Separate exploration; no arbitrary rules in first admission path |
| Evidence lineage | PROV-O | Map existing record/invocation/evidence identities |
| Permissions, prohibitions and duties | ODRL profile | Specify and compare a narrow executable mapping before adoption |
| Admission, exceptions and history | Writfold calculus and existing gates | Retain the proved decision boundary and honest harness limits |

TOML remains configuration syntax. It does not prevent formal semantics, and
Writfold already has a calculus for evidence and admission. Standard domain
languages can make the semantics shared and interoperable; they do not replace
the proofs about when Writfold accepts a result.

## SHACL: the first external checker

The shipped [Vale design](../2026-11-25-vale-for-documents.md) is the pattern:
a pinned executable runs only when requested, a bounded structured report is
interpreted by a small proved kernel, and the receipt is bound to the profile
and exact subject. The external algorithm, parser and IO are not Lean-proved.

[pySHACL](https://github.com/RDFLib/pySHACL) is the exercised reference: it reads
RDF plus shapes and emits a standard SHACL validation report. Its documented
CLI statuses are 0 conformant, 1 non-conformant, 2 runtime error and 3 unsupported
feature. For a Rust-native implementation, qualify Rudof's focused
[shacl crate](https://docs.rs/shacl/0.3.42/shacl/). The [Rust stack review](rust-stack.md)
covers its current package layout, feature selection and alternatives. Supported-
profile conformance and packaging must be checked before choosing it. Do not ship
both engines by default or claim equal coverage from their feature lists.

Proposed adapter contract:

1. Declare the data inventory, vocabulary/shapes closure and supported profile.
   Resolve only retained local inputs. Pin the executable/dependency environment,
   adapter, exporter, configuration and every input digest.
2. Snapshot inputs together. Account for unreadable files, missing identities,
   unsupported semantics and omitted required subjects/shapes.
3. Run one checker process with explicit time/output/resource bounds. The first
   profile has no remote imports, network lookups, SHACL-JS, arbitrary SPARQL
   constraints, advanced rules or iterative inference. Do not silently ignore a
   construct outside the profile. Prefix URIs never trigger a fetch.
4. Parse the structured report and require exit/report agreement. Missing/wrong
   tool, truncated/malformed output, timeout, error, unsupported feature or
   incomplete coverage yields Unknown, never an inferred pass or semantic failure.
5. A usable non-conformance report identifies its constraint, focus node and
   source record. A usable conformance report still needs Writfold's declared
   coverage, target selection and an explicit policy for an empty universe.
6. Retain the raw report and a normalized explanation. Sort semantic result
   fields; generated blank-node identifiers or report order cannot decide
   admission. Hash the sorted source inventory and exact source bytes; no claim
   of byte-identical RDF serialization across engines is required.
7. Recheck pins at the use site. Data, shape, ontology, engine/profile or policy
   drift invalidates current admission. Rebuilding SQLite does not create a
   checker receipt or upgrade an assertion.

An exit code alone is insufficient. A checker can truthfully validate an empty
or wrong graph; Writfold must establish that the intended universe reached it.
A stand-in adapter suite checks malformed reports and process failures; a pinned
real-engine fixture checks conformance and a known failing canary. These are
correctness checks, not a new retrieval/performance evaluation programme.

The resulting knowledge.shacl identifier is proposed, not shipped. Reuse gate
receipt, scope and retained-evidence machinery where it actually binds every
input. A built-in adapter may be needed for whole profile closure and report
coverage, as it was for Vale. A recipe must not claim those guarantees early.

## PROV-O: lineage, with evidence strength preserved

PROV-O supplies Entity, Activity and Agent plus relationships such as used,
wasGeneratedBy and wasDerivedFrom. Map an exact claim or report revision to an
Entity, a recorded execution/check to an Activity, and a reported actor to an
Agent. A workflow plan or prepared invocation does not prove execution occurred.

Illustrative projection using existing canonical IDs:

~~~turtle
@prefix prov: <http://www.w3.org/ns/prov#> .
@prefix ex: <urn:writfold:example:> .

ex:source-revision a prov:Entity .
ex:check-execution a prov:Activity ;
    prov:used ex:source-revision .
ex:check-report-revision a prov:Entity ;
    prov:wasGeneratedBy ex:check-execution ;
    prov:wasDerivedFrom ex:source-revision .
~~~

These terms describe lineage; they do not authenticate an actor, prove that a
model read a file or promote reported evidence to a first-hand check. #256
must preserve Writfold's evidence class, exact bindings and recorded disposition
alongside PROV-O. Missing associations remain missing. PROV validation is an
additional declared check, not an implication of serializing these triples.

## ODRL: policy expression requires an execution contract

ODRL describes permissions, prohibitions, duties, targets, parties and
constraints. It is a policy model/vocabulary, not a drop-in guard process.

A possible Writfold-specific profile could express this policy shape:

~~~turtle
@prefix odrl: <http://www.w3.org/ns/odrl/2/> .
@prefix wf: <urn:writfold:policy-profile:> .
@prefix ex: <urn:writfold:example:> .

ex:advance-policy a odrl:Set ;
    odrl:profile wf:v1 ;
    odrl:permission [
        odrl:target ex:diagnose-step ;
        odrl:action wf:advanceStep ;
        odrl:duty [
            odrl:action wf:obtainCurrentGateEvidence ;
            odrl:target ex:compatibility-gate
        ]
    ] .
~~~

The wf terms are proposed profile terms with no standard executable meaning.
Before they can admit anything, define:
- The exact action/target/party mapping and who supplies trustworthy facts.
- How a duty is fulfilled by existing gate evidence for this run, step, subject
  and policy revision. Merely describing a duty does not fulfill it.
- Permission/prohibition conflict handling, no-match/default behavior, explicit
  exceptions and unsupported terms. An unresolved constraint never becomes
  permission; a deny decision cannot be relaxed by an unrelated permission.
- The evaluation time and environment as explicit bound inputs; no hidden clock
  or network reads in a supposedly reproducible judgment.
- Which part is policy data and which existing admission site enforces it.
  A Writfold hook cannot intercept an action its harness does not report.

Groom a small ODRL profile mapping onto existing requirement/admission decisions
before considering a general rights engine. If richer executable policy is
needed, compare a pinned evaluator such as OPA/Rego with that restricted mapping.
OPA evaluates Rego, not ODRL: translating between them is additional semantic
work requiring conformance cases, not a free adapter. The [Rust review](
rust-stack.md) adds regorus for embedded Rego and cedar-policy as another
executable-policy candidate; Cedar's Lean specification makes it particularly
relevant, with a tested rather than proved Rust correspondence. Choose one
scoped approach after comparing its semantics and integration obligations.

This owner-requested exploration revisits the earlier decision to keep only
fixed built-in evidence predicates; it does not silently reinstate the removed
assessed gate. #257 owns the admission boundary. A language that can express
more rules must still have explicit unknowns, coverage and evidence classes.
No ODRL policy automatically becomes an operative Writfold policy merely by
appearing in retrieved knowledge.

## SWRL: inference is a separate operation

SWRL expresses Horn-like rules over OWL. It is a W3C Member Submission;
unrestricted combination with OWL DL is undecidable. An off-the-shelf engine
therefore still needs a declared supported fragment and operational limits.

Do not make it an initial mandatory gate dependency. First identify one useful
derivation, select an engine and a bounded/range-restricted fragment, and retain
every rule and premise revision. Derived assertions keep lineage and remain
separate from accepted facts and authorization. Exhausted work, unsupported
built-ins and unavailable premises remain Unknown. Retraction/invalidation
after a premise changes is part of the contract. A future finite Datalog-style
profile is an alternative to examine, not another engine committed here.

## Omnigraph: useful capabilities, a separate storage decision

Omnigraph's .pg schema already provides typed nodes/edges, interfaces, properties,
keys and constraints, enforced on writes/loads/merges. It would save substantial
schema/query/storage work. It would not by itself define Writfold's evidence
eligibility, exact premise binding or reviewed lesson admission.

Reviewed on 30 November 2026:
- Main schema documentation at 38ca41a9bbd53ef6a947d149a8ce0664a0337851.
- Latest published release reported by GitHub: v0.17.1 (26 November).
- [Relocation issue #1233](https://github.com/ModernRelay/omnigraph/issues/1233)
  remains open. The maintainer accepted it as a size-L storage bug on 3 November.
- [Design PR #1234](https://github.com/ModernRelay/omnigraph/pull/1234) and
  [implementation PR #1235](https://github.com/ModernRelay/omnigraph/pull/1235)
  are open and unmerged; the implementation is a draft. They contain a concrete
  proposed fix and reported tests. This review did not rerun a current binary.
- [Restore issue #1451](https://github.com/ModernRelay/omnigraph/issues/1451)
  separately covers registration in a fresh cluster.

This is evidence of an unresolved adoption requirement, not evidence about how
the authors wrote the software. Preserve the relocation/no-cross-tree-read
acceptance case if reconsidering it as an authoritative store.

| Option | Benefits | Costs / decision |
|---|---|---|
| Git + SQLite + pinned semantic checkers | Shared languages; existing portable record authority; incrementally optional | Need RDF projection, coverage and checker adapters; recommended first slice |
| Omnigraph as a derived query projection | Reuse typed graph/query capabilities; rebuild from Git | Another runtime/projection contract; optional later study |
| Omnigraph as authoritative history | Native graph schema and branching in one engine | Changes Writfold's storage contract; requires relocation/history qualification and explicit owner decision |

A derived Omnigraph projection must contain no unique facts/history unavailable
from Git and must be disposable. That changes the backup dependency but does not
remove query correctness, version-pinning or projection-completeness obligations.
No Omnigraph deployment or restoration is authorized by this planning amendment.

## Primary references

- [SKOS primer](https://www.w3.org/TR/skos-primer/), [RDF Schema](https://www.w3.org/TR/rdf-schema/), [Turtle](https://www.w3.org/TR/turtle/)
- [SHACL](https://www.w3.org/TR/shacl/), [pySHACL](https://github.com/RDFLib/pySHACL), [rudof](https://rudof-project.github.io/rudof/)
- [PROV-O](https://www.w3.org/TR/prov-o/), [ODRL model](https://www.w3.org/TR/odrl-model/), [ODRL vocabulary](https://www.w3.org/TR/odrl-vocab/)
- [SWRL](https://www.w3.org/submissions/SWRL/), [OPA/Rego](https://www.openpolicyagent.org/docs/policy-language)
- [Omnigraph schema at the reviewed commit](https://github.com/ModernRelay/omnigraph/blob/38ca41a9bbd53ef6a947d149a8ce0664a0337851/docs/user/schema/index.md)

## Worked notions and proof coverage

The [worked examples](worked-notions.md) project tools, skills, profiles, gates,
guards, plans, steps, invocations, receipts, knowledge and lesson concepts into
one illustrative RDF graph, with SHACL shapes and a query. The [proof plan](
proof-plan.md) requires executable Lean links for every new Writfold-owned
semantic decision and names the external algorithms/IO that remain trusted.
