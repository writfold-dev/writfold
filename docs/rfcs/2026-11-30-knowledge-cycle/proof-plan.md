# Lean coverage for the semantic knowledge cycle

Draft proof plan for #255/#256/#257/#258. The owner's requirement is to
formalize Writfold's concepts, guardrails and transitions as far as possible.
Every new Writfold-owned semantic decision is proof-first. This document lists
obligations; it does not add Lean theorems or claim an end-to-end verified stack.

## Proof obligations and owners

Names beginning semantic_ below are proposed obligations, not existing theorem
names. Reuse equivalent existing laws instead of proving renamed copies.

| Boundary | Required law or refinement | Owner |
|---|---|---|
| Supported language/profile | Interpretation admits only the explicitly supported syntax/semantics and a complete required input inventory; unsupported operational terms cannot become satisfied requirements | #255 |
| Identity and normalization | semantic_identity_preserved: mapping preserves canonical record identity, term kind, literal datatype/language, blank-node scope, source revision and assertion origin; aliases never merge identities | #255/#256 |
| Operational projection | semantic_projection_preserves_decisions: projecting definitions, ordered members and evidence and lowering the supported view yields the same facts/judgments as the canonical records | #255/#258 |
| Query answers | semantic_query_witness: each positive answer has exact input support; semantic_query_complete needs the declared universe and no work remainder; scope and revision filters cannot be dropped | #255 |
| External validation | Existing ontology_* obligations cover profile/input/engine binding, report classification, coverage and Unknown. This proves acceptance of checker evidence, not the checker's SHACL algorithm | #255 |
| Claims and provenance | No promotion of evidence class, no independent corroboration from duplicate origins, exact scope/revision eligibility and history preservation; use the RFC's claim_* laws | #256 |
| Policy lowering | semantic_policy_lowering preserves the declared restricted profile's allow/refuse/unknown outcomes, duties and conflict rules when translated to actual admission facts | #257 |
| Guardrails and transitions | Admission implies each effective requirement is met under its own policy at that use site; policy drift, wrong run/subject/invocation and incomplete evidence withhold admission | #257/#258 |
| Reuse and inference | A derived conclusion names exact premises/rule/profile; a lesson never changes operative policy; changed premises invalidate current use without rewriting history | #256/#258, canonical lesson owner #108 |

Do not make a vacuous theorem by assuming the very correctness being claimed.
For example, proving a function that consumes a supplied conforms=true bit does
not prove conformance of the RDF graph. Name the trusted fact and the narrower
theorem. Likewise, a proved abstract projection is not a proof of the SQL/IO
implementation until an actual implementation-refinement link exists.

## Existing foundation to reuse

At main df4a4629dbf5cedb1092079b4e2898054cc266e6, the
[assurance guide](../../guide/assurance.md) and generated
[laws ledger](../../writfold/laws.md) already cover:

- compose::closure and tool coverage; invoke::prepare and needs;
- gate standing, exact binding, latest applicable evidence and policy::met;
- guard requirements, unknown/refusal and admission;
- plan advancement, skips, rechecks, pins, bounded rounds and historical staleness;
- invocation binding/conflict, deliveries, grounding and strict handoff;
- reference resolution, accounted universes and bounded graph coverage.

The new language layer must refine these operations. A different serialization
does not justify replacing the calculus or reinstating the retired assessed
gate. The [worked examples](worked-notions.md) name which behaviour is existing
and which RDF/profile mapping is proposed.

The existing production plan fold, parsing, hashing and IO remain tested
boundaries. Existing bounded TLA+ models are not Lean proofs of the executable
protocol. A broader Lean proof over the real fold/publication protocol would be
a separately sized extension, not a premise silently assumed by this work.

## The guardrail statement

For the strict compatibility example, an admitted advance must use a current
mechanical pass of every required gate. More generally, preserve the existing
policy-parametric statement:

~~~text
advance_ok(step, facts)
  implies current_step(step, facts)
      and policy_binding_holds(facts)
      and for every r in effective_requirements(step, facts):
            met(standing(r, facts), accept_policy(r))
~~~

This is a proposed composition statement over the actual operations. The
translated plan kernel alone does not gather the facts or prove the policy
snapshot was read correctly; those boundaries must be linked or listed.

The strict example sets accept to satisfied only. A gate whose policy explicitly
accepts a waiver or attestation can meet its obligation under that policy;
its evidence must still be displayed as waived/attested. Never prove a false
universal claim that every admitted step has a mechanical pass.

Existing plan steps may owe no gates. Do not globally reject every empty list.
The empty-input refusal concerns a required manifest/target universe or an
operation such as strict handoff whose contract requires non-empty coverage.

For language-based guardrails, also establish:

- Definition conformance does not create a check receipt.
- The newest applicable evidence decides; an earlier passing receipt cannot
  outvote a later failing one about the same inputs.
- Required evidence is rejudged at prepare, guarded call, advance or handoff.
- Unknown, unsupported, stale and unread results cannot discharge a requirement.
- A proposed policy in retrieved knowledge cannot install itself as policy.
- A skipped or excepted close remains distinguishable from clean passage.
- Recording a report/check is separate from advancing the plan.

## Proving the code Writfold runs

Follow the repository's existing Charon/Aeneas path:

1. State the semantics in plain Lean under proofs/Calculus with documented
   assumptions, including finite input universes and each operation's empty rule.
2. Implement the relevant pure operation on small owned facts in writfold-core.
   Keep IO, external library objects and engine execution outside that kernel.
3. Extract that actual Rust operation. Prove total/specification properties and
   its link to the Calculus operation; register the link in proofs/laws.toml.
4. Add mutants that remove a real check and break the corresponding proof.
   Require drift checks, lake build, axiom audit and mutant calibration.
5. Refresh the generated laws/assurance coverage and recorded proof claims
   through the repository workflow before wiring the new decision into a verb.
6. Test the source-to-fact adapter and actual use-site integration. Extend the
   real crash/interleaving model only if publication or atomicity changes.

The criterion is coverage of the decisions and executable links, not a target
number of theorem names. No sorry, new assumption of adapter correctness, or
unlinked illustrative Lean model can be reported as an implemented proof.

## Reducing the trusted boundary further

The first slice trusts a qualified external SHACL engine for its algorithm.
For stronger semantic assurance, explore a small certificate format and a
proved checker for the selected constraints, or prove a selected internal
constraint evaluator. A positive universal certificate still needs a complete
input/target universe. An engine-generated report is not automatically such
a certificate, and this task has not identified a drop-in certified Rust SHACL
engine.

Cedar is a useful policy candidate with an existing Lean specification and
proved authorization/type-checking properties. Its production Rust agreement is
checked by differential randomized testing. Reuse those semantics where they
fit, but do not report that as a proof of the Rust engine or of Writfold's
ODRL translation, fact construction or enforcement. See the [Rust review](
rust-stack.md) for the scoped alternatives.

Similarly, a pure term-mapping/query kernel can be proved while third-party RDF
parsing, SQLite, Git, hashing implementations and the OS remain outside it.
Replacing those assumptions with proofs is possible research scope that must
name the supported subset and the implementation link. Keep that cost visible
instead of labelling the entire dependency chain verified.

A skill's prose can be retained and bound exactly. Lean cannot establish that
an arbitrary model understood or followed it without a formal behaviour model
and evidence connecting the execution to that model. The same distinction
applies to a tool's advertised effects and the truth of a sourced claim.

## Counterexamples required

| Deliberate defect | Expected rejection |
|---|---|
| Drop a tool required by a skill | Closure refused |
| Reorder skills but retain the old closure identity | Binding invalid/stale |
| Omit a required input/target and accept an empty report | Coverage refuses admission |
| Treat a reported assertion as a mechanical pass | Evidence class law fails |
| Select an old pass after a newer applicable failure | Deciding-evidence law fails |
| Use evidence for another run, subject, invocation or policy | Binding refuses |
| Add an obligation but keep an earlier admission | Requirements/recheck law fails |
| Lower an unsupported ODRL duty to true | Profile/unknown law fails |
| Collapse duplicate origins into independent support | Provenance law fails |
| Turn accepted lesson text into a new gate policy | Policy-change law fails |
| Relabel a waived/skipped close as a clean pass | Exception preservation fails |
| Return incomplete query results as exhaustive | Coverage law fails |

These are proof/integration acceptance requirements. The separate illustrative
SHACL tests exercise only the structural cases they report.
