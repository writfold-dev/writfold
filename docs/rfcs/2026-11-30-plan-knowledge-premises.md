---
rfc: "2026-11-30-plan-knowledge-premises"
title: "Bind plan assumptions to exact knowledge revisions"
status: draft
implementation: not-started
authors:
  - tknawara
  - codex
created: 2026-11-30
updated: 2026-11-30
issue: "https://github.com/writfold-dev/writfold/issues/257"
milestone: "Later"
supersedes: []
superseded_by: []
blocked_on: 
  - "2026-11-30-scoped-knowledge-claims"
---

# RFC: Bind plan assumptions to exact knowledge revisions

## Proof obligations

Proposed boundary: premises::judge(bindings, requirements, current_facts,
coverage). The pure kernel receives exact subject/claim/definition identities,
scope and evidence standings. It reports per-premise reasons and an aggregate
admission result for a configured gate.

The operation must obey the existing resolved-referent, accounted-universe,
provenance and admission laws, with any missing law stated in proofs/Calculus.
Link its Aeneas translation in proofs/laws.toml before any caller is wired.

- premise_pin_exact: a binding is to its recorded claim, subject and definition
  revisions; a new latest revision cannot silently substitute.
- premise_unknown_never_met: unresolved identity, scope, evidence or required
  coverage cannot meet a premise gate.
- premise_all_required_accounted: admission accounts for the complete declared
  requirement set, not merely the subset the worker chose to list.
- premise_empty_requires_declaration: no bindings meet no obligation unless
  the authoritative requirement set explicitly permits empty.
- premise_drift_withholds: changing a required bound input invalidates its
  current admission under that binding.
- premise_no_gate_from_retrieval: selection, emission, fetch or stated use of
  knowledge cannot alone meet an evidence requirement.
- premise_history_preserved: drift changes current standing, not the record
  that a step advanced under earlier inputs.
- premise_rebind_preserves_obligations: an explicit rebind cannot drop a
  required premise or weaken its policy without the applicable amendment.
- premise_order_independent: ordering bindings cannot settle an ambiguous
  claim or conflicting revision differently.

Mutants: resolve latest; admit unknown scope; ignore one required premise;
empty-passes; carry the old pass across a changed claim; infer evidence from
retrieval; rewrite historical completion; omit an obligation on rebind.

Tested and unproved: scope/evidence fact capture, parsers, atomic writes,
receipt binding, index lookups and text/JSON rendering. The model choosing a
good plan or identifying every relevant assumption is outside these proofs.

Referent: one premise obligation at one plan step/run, its task subject and
exact claim revision under an ontology/policy closure.
Universe: the authoritative declared premise requirements and their bindings;
unexpected/unreadable rows and unvisited dependency inputs remain visible.
Site: an explicitly configured premise gate, reused by plan advance and any
receiver policy that owes it. No hidden policy in a retrieval score.

## Summary

Let a plan say which knowledge revisions its assumptions rely on. Recheck those
bindings when the relevant gate is judged, so changed knowledge exposes affected
work while old step history remains intact.

Use the existing run graph, gates, invocation packages and receiver judgment.
#110 owns replanning and obligation-preserving amendments. This RFC adds the
knowledge binding, not another planner or scheduler.

## Motivation

The existing research contracts make graph scope and review coverage explicit.
They do not establish that a plan's domain assumptions still apply to its
current subject. #138 selects explained task context; selection also does not
establish that a particular step relies on or has checked it.

A package rebuild plan may depend on a producer-identity claim. If the claim
is corrected or its support changes after preparation, the next step must not
quietly continue on the earlier currentness judgment.

## Behaviour

Illustrative future output, not current CLI behavior:

> premise producer-identity: needs review
> bound claim package-identity@R1; current support no longer qualifies
> affected: run RUN, step diagnose
> next: inspect the changed evidence; explicitly rebind or revise the plan

A binding names:
- stable premise requirement ID and its owning step/run;
- exact claim ID, digest and KB snapshot;
- task/domain subject identity and explicit applicability context;
- ontology, skill and admission-policy revisions where relevant;
- evidence roles required, and the original binding reason.

The proposed built-in gate identifier is premises.current; its final spelling
and write interface are grooming decisions. A user configures it on selected
steps or in required policy. Ordinary runs without it keep their current flow.

Historical inspection shows the original binding and receipt. Current
inspection shows any drift, conflict or unresolved dependency. Writfold names
a reason without claiming the old assertion is false or automatically moving
the plan cursor backward.

## Design

The agent proposes a premise inventory; the task contract or configured
required step establishes the inventory that must be accounted for. An
optional authored inventory cannot prove that the agent identified all
semantically relevant assumptions. An explicitly empty inventory remains
visible and is admitted only when policy permits it.

Prepare records the exact binding bundle, suitable for inclusion in an
invocation package. Reuse canonical skill/tool/gate definitions; do not copy
them into new ontology-owned operational definitions. A prepared package
alone does not attest that a model read or understood it.

At a configured judgment site:
1. Resolve the current task subject, requirement set and all bound revisions.
2. Recompute claim eligibility under the explicit use policy, including
   applicability, required support and applicable known conflicts.
3. Account for every required input and report any remainder.
4. Bind the result to the same observed inputs. Recheck before publication/
   advance using the existing pin/write mechanism; no mixed-snapshot pass.

A changed definition, subject, claim or required evidence input makes the
earlier result unavailable for current admission. Display supersession
separately from source staleness and missing bytes. Scope mismatch is a
witnessed non-applicability; an undecidable scope is Unknown.

The first slice reports direct dependency effects plus explicit support
dependencies. It may conservatively invalidate all bindings in a declared
scope; optimizing affected sets is secondary to soundness. Do not turn
ordinary graph reachability into semantic invalidation without a declared
dependency meaning.

Rebinding is an explicit append/revision with old/new references and a reason.
It preserves the requirement set and history; requirement changes use #110's
amendment mechanism. Authority remains the configured policy/receiver and
user instruction hierarchy. A lesson or an actor string cannot grant it.

Reuse KbWrite/RunGraph protocols. If binding and advancement require new atomic
events, extend their models for drift between read/write, interruptions,
concurrent binds and Git merges. Ambiguous merged successors must not choose
a current binding by wall clock or filename order. Read-only diagnostics alone
do not need a new protocol.

## Compatibility and reversibility

This is opt-in for ordinary workflows. A receiver whose policy requires the
feature must fail to admit unsupported/missing bindings, rather than silently
downgrade them. Keeping historical bindings does not force a legacy runtime.

Existing plan/gate formats are unchanged by this draft. Choose their minimal
extension during grooming, consistent with the pre-alpha direction. Removing
the feature does not erase history or satisfy a formerly owed gate.

## Alternatives

- Place retrieved context in a prompt only: useful, but does not bind a
  premise or identify which checks became inapplicable.
- Hash the entire KB into every gate: conservative and possible initially,
  but obscures the changed assumption and invalidates unrelated work.
- Let the model declare assumptions still true: can remain an explicitly
  attested judgment, not a mechanical proof.
- Merge the knowledge graph with the execution graph: relation traversal and
  step ordering have different semantics; connect them by explicit bindings.

## Evidence and tests

Exercise source drift after prepare; superseded and missing claim revisions;
wrong repository/environment; a conflict outside the body budget; an empty
or incomplete inventory; failed explicit rebind; concurrent revisions; and
a completed step whose historical result persists while current admission is
withheld. Check all relevant readers and receiver paths agree.

Proofs precede wiring. Implementation passes relevant unit/quality gates and
TLC/fault tests for actual changed protocols. No external model is required
to validate these record semantics.

## Rollout

Later, pending grooming:
1. Show a direct claim-to-step binding in the reference fixture.
2. Prove admission and retain the binding as ordinary run data.
3. Add the opt-in gate and current/historical reader views.
4. Integrate with invocation packages and #110's explicit revision path.
5. Optimize invalidation only after correct conservative behavior exists.

## Unresolved questions

- Minimum authoritative premise inventory without requiring all of #110.
- Best existing run record for bindings and exact write command.
- Which events require a new bind versus a recheck of the existing bind.
- Direct-only invalidation first, or support-chain invalidation in the same
  slice; either must expose conservative/partial behavior honestly.

## Decision log

- 2026-11-30: Owner-requested RFC/issues for later grooming. No gate or command
  is implemented by this draft; no worker is scheduled and no existing issue
  or milestone is re-triaged.
