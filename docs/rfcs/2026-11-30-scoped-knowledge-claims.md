---
rfc: "2026-11-30-scoped-knowledge-claims"
title: "Scoped knowledge claims with evidence and revision history"
status: draft
implementation: not-started
authors:
  - tknawara
  - codex
created: 2026-11-30
updated: 2026-11-30
issue: "https://github.com/writfold-dev/writfold/issues/256"
milestone: "Later"
supersedes: []
superseded_by: []
blocked_on: 
  - "2026-11-30-project-ontology"
---

# RFC: Scoped knowledge claims with evidence and revision history

## Proof obligations

Proposed boundary: a knowledge-claim kernel taking a resolved claim revision,
scope comparison, lifecycle, evidence judgments and conflict coverage. Its
output reports these dimensions separately and computes eligibility for a
named use policy; it never judges whether prose is true.

State laws in proofs/Calculus and link the translated kernels before wiring.
Proposed obligations:

- claim_revision_exact: a historical reference resolves only to its recorded
  revision, never silently to the newest content.
- claim_scope_unknown_not_applicable: an unresolved scope comparison cannot
  satisfy an applicability requirement.
- claim_freshness_not_acceptance: a fresh source alone changes neither
  lifecycle nor semantic support.
- claim_support_not_truth: source validation reports source standing, not
  entailment of the author's proposition.
- claim_known_conflict_preserved: an applicable declared conflict remains
  visible when either body is omitted; incomplete conflict inspection cannot
  establish a clear result.
- claim_provenance_preserved: a projection retains issuer, source revisions
  and extraction/derivation method; a candidate is never upgraded by indexing.
- claim_support_change_withholds: losing a required support input prevents
  admission under the same policy, while retaining the historical assertion.
- claim_no_circular_support: a support cycle without an independently admitted
  base cannot establish eligible evidence.
- claim_same_snapshot_same_judgment: explicit scope, policy, time if used,
  source observations and snapshot pins determine the result.

- claim_prov_class_preserved: standard lineage terms cannot strengthen evidence.
- claim_activity_requires_observation: a prepared invocation cannot be projected
  as an observed execution.
- claim_projection_keeps_scope: flattening RDF triples cannot merge scoped
  assertions or count repeated origins as independent support.

Mutants: latest-for-pinned; unknown-scope-as-match; fresh-as-true; proposed-as-
accepted; hidden-conflict-after-cut; dropped-provenance; support-cycle-as-proof;
missing-evidence-as-fresh; attribution-as-authentication; prepared-as-executed;
flatten-scopes. Map each mutant to a named property before coding.

Tested and unproved: claim/evidence parsing, snapshot and scope fact capture,
source providers, SQLite writes, IO and rendering. Pure normalization and
projection decisions added by this proposal follow the proof plan below. Authored
support/contradiction judgments and model extraction remain assertions.
Reuse the provenance calculus where applicable; do not invent a second issuer
or evidence-binding system.

Referent: a stable claim ID plus exact record digest at a KB snapshot, together
with its domain subject and scope. Universe: the declared required evidence
set, applicable replacement/conflict neighborhood and explicit traversal
remainder. Site: readers display; an explicit policy decides whether these
facts can support a premise or advisory lesson.


The owner additionally requested Lean coverage for every decision-bearing notion.
Apply the [cross-cutting proof plan](2026-11-30-knowledge-cycle/proof-plan.md):
every new Writfold-owned semantic interpretation, projection/normalization and
admission decision needs a Calculus law and a link to its actual extracted Rust
operation before wiring. Existing proof-backed decisions are reused. The RDF
parser, third-party engine, SQLite and IO are not thereby proved. The
[worked notions](2026-11-30-knowledge-cycle/worked-notions.md) distinguish
structural examples, existing decisions and new proof obligations.

## Summary

Represent important propositions as individually referencable claims, with
support, scope and history. Keep explanatory prose. Make a claim structured
when another decision, plan or lesson depends on it.

This extends #139's existing conflict/replacement proposal and supplies a
reusable substrate to #108's lesson flow. Neither issue is replaced.
The existing SQLite table named claims records files claiming record IDs;
it is not already this proposition model.

## Motivation

One decision document can contain several propositions about different versions,
environments and evidence. Document-level freshness cannot identify precisely
which assumption a changed source undermines. Retrieval also needs to
distinguish authored conclusions from a mention or extraction candidate.

The package example needs to remember that a particular rebuild failed under
particular producer/store conditions without converting one repair observation
into a universal instruction to clear a store.

## Behaviour

Proposed record location: knowledge/claims/<id>.json, subject to choosing the
smallest representation during grooming. A claim has:

| Field group | Meaning |
|---|---|
| Identity and proposition | Stable ID, domain subject, predicate and entity/value object; optional explanatory prose |
| Revision | Digest of the complete record at an exact KB snapshot; any edit makes a new revision |
| Origin | Author assertion, producer extraction or explicit rule derivation, with issuer/method/version |
| Applicability | Explicit project/repository/entity and snapshot/version/environment constraints |
| Support and challenge | Exact citations or claim revisions, with the author's declared evidence role |
| Lifecycle | Proposed, accepted, disputed, superseded or withdrawn, with the recorded disposition |
| History | Explicit replacement/refinement links and their scope |

Canonical references combine the ID, record digest and KB snapshot. Missing
historical bytes are unresolved; a path or branch name is not a revision.
Repeated independent claims about the same proposition can coexist.

Readers show source freshness, lifecycle, applicability and declared conflict
separately. Accepted describes a recorded disposition, not truth. An observation
that a source is unchanged does not establish that it entails the proposition.

A bounded response must retain mandatory applicable conflict/unknown notices,
or explicitly return incomplete with a recovery path. Ranking cannot settle
a contradiction. This behavior belongs to #139's shared resolver; this RFC
must not create a second conflict implementation.

## Design

Scope starts as a finite conjunction of explicit typed predicates: project,
repository identity, entity ID, environment and exact revision constraints.
Unsupported predicates, unresolved version comparisons and absent context
produce Unknown. No implicit wildcard for a missing field, fuzzy identity
merge or natural-language applicability evaluator. A global scope must be
declared explicitly and may still be rejected by a use policy.

Distinguish valid-in-domain conditions from when the claim was recorded.
A Git timestamp is not proof of when a fact became true; two branches can
contain conflicting current assertions. Resolve lifecycle/history by explicit
revision relationships, not last-write-wins timestamps.

Evidence retains the referenced bytes or immutable reference plus sufficient
recorded observations. Existing asset/provider judgments determine whether
the source can be checked. A missing cache or unavailable provider leaves
evidence unresolved; live checker results are not silently treated as
rebuildable Git facts. Retained external judgments must name the observed
subject, producer, policy and applicable time.

The first implementation supports authored claims and declared support links.
LLM extraction proposes claims with exact source spans and producer metadata;
acceptance remains explicit. Multiple restatements of the same origin are not
independent corroboration. No confidence score grants authority.

Future deterministic derivation must name the exact rule revision and each
premise revision, preserve origins, and invalidate when any required input
ceases to qualify. Each actual rule needs a semantics/proof decision before
being implemented. Generic entailment and automatic contradiction detection
are outside the first slice; circular support cannot bootstrap acceptance.

Keep lifecycle history and current admission separate. Superseding a claim
does not rewrite past plan uses. Ambiguous replacements, scope overlap and
cycles remain diagnostics. Reuse #139's scoped replacement rules and #108's
advisory admission; lesson content cannot modify policy by being retrieved.

Writes use the existing proposal/record path and KbWrite. A stale expected
revision refuses the write without partial changes. Extend the protocol model
only if the chosen multi-record operation adds real atomicity/crash points.

### Standard provenance projection

Use PROV-O terms for interchange while preserving existing Writfold identities
and evidence classes. An exact claim/source/report revision can be a prov:Entity;
an observed execution a prov:Activity; a recorded actor a prov:Agent. The
[semantic tools companion](2026-11-30-knowledge-cycle/semantic-tools.md) gives
the mapping and its limits. Preparation alone is not an observed execution,
and wasAttributedTo does not authenticate the actor.

The [authoring example](2026-11-30-knowledge-cycle/authoring.md) gives a domain
assertion its own RDF statement ID. Bind that identity to this RFC's one claim
contract; do not add a second RDF-only lifecycle beside JSON or lesson records.
Turtle/native records versus projected JSON is a format decision. Each claim
has one editable authority, exact revision, scope and disposition either way.

The provenance/scope obligations above must be linked before a projection is
allowed to feed admission. Parsers and projection fact gathering remain
tested-only.

SWRL or other future rule-derived claims must retain the engine/profile,
exact rule and premise revisions and an invalidation contract. A derivation is
never its own evidence source or an implicit policy update. Generic inference
is not part of this slice.

## Compatibility and reversibility

No existing record must be decomposed automatically. Ordinary prose and current
citations remain useful. Unsupported claim formats cannot count as accepted,
applicable evidence. A binary without the feature may display raw text without
claiming semantic support.

Pre-alpha simplification is allowed under #105/#107 after grooming. Keep Git
history; do not delete user data or build legacy readers solely for old
experimental formats. The index remains disposable.

## Alternatives

- Cite whole documents only: enough for many notes; weaker for precise
  dependency invalidation and conflicting claims within one document.
- Store one current value per entity/property: loses disagreement, scope and
  the exact claim a historical run relied on.
- Treat confidence, recency or majority as truth: hides correlated provenance
  and cannot establish applicability.
- Atomize every sentence: excessive authoring cost. Promote only propositions
  that need durable identity.

## Evidence and tests

Fixtures: two scopes that are disjoint; overlapping conflicting claims;
accepted claim with stale or unavailable support; body-budget truncation;
ambiguous replacement; old use after supersession; duplicate origin; cyclic
support; producer candidate after rebuild; missing old Git objects.

Verify canonical projection/rebuild parity and exact text/JSON history.
Use existing reference/citation and index tests. Relevant new decisions need
proofs before wiring, then unit and quality gates. No benchmark run is part
of this proposal.

## Rollout

Later, pending grooming:
1. Choose the minimum payload and explicit scope predicates.
2. Prove revision/applicability admission, add authored records and diagnostics.
3. Integrate #139's conflict resolver and mandatory notices.
4. Bind claims to plan premises and #108 lessons.
5. Consider producer candidates through #140; deterministic inference remains
   a separate subsequent decision.

## Unresolved questions

- Payload on an existing record versus a new claim kind.
- Minimal scope vocabulary and treatment of overlapping version ranges.
- Which evidence roles a use policy requires; prose entailment cannot be
  mechanically guaranteed.
- Where explicit disposition events live without duplicating decision history.

## Decision log

- 2026-11-30: Added the owner's Rust-library review, worked examples across
  Writfold notions and proof-first semantic/refinement requirements. New
  language examples do not claim new product code or Lean proofs are shipped.

- 2026-11-30: Added the owner-requested PROV-O mapping and standard RDF assertion
  identity, preserving evidence classes, scope and the single claim lifecycle.

- 2026-11-30: Owner-requested planning for later grooming. Kept draft and
  not-started. Integrates existing lesson/conflict work; no automatic acceptance,
  format migration, truth claim or benchmark programme.
