---
rfc: "2026-12-02-knowledge-journey-completion"
title: "Complete the knowledge journey: premise-aware gates, explicit rebinding and exercised claims"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-03
issue: "https://github.com/writfold-dev/writfold/issues/286"
milestone: "v0.6.0-dev.58"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Complete the knowledge journey

## Summary

Finish the exercised path from domain declarations to knowledge, a plan,
evidence, reflection and a reviewed change. Build on step-premise pins
already shipped in dev.52. Use #326 for gate premises, #327 for explicit
premise rebinding, #286 for the recipe, and #333 for consistent status
documentation. These remain the implementation issues; this RFC does not
create duplicate premise tickets.

A reflected entry is retained feedback. A reviewed Git change may improve
a rule. Neither proves learning, skill adherence or improved model output.

## Proof obligations

### Gate premises (#326)

Reuse `pin::revision`, `pin::current_under`, `gate::bound` and the
existing subject/run/definition bindings. A gate's declared record
premises become part of the receipt's applicability. Proposed additional
conformance statements and mutants:

| Statement | Required property | Mutant |
|---|---|---|
| `gate_premises_current` | Current requires all declared premise pins held along with existing gate conditions | Drop premise pins from currency |
| `gate_premise_unresolved` | Missing, ambiguous or unreadable premise never counts as held | Convert unresolved to an empty set |
| `gate_premise_set_bound` | Adding/removing a declared premise changes the definition binding | Ignore the declared set in identity |
| `gate_premises_no_bypass` | A premise pass does not replace subject/run/content or checker-result checks | Accept on premises alone |
| `gate_no_premises_refines` | No declared premises preserves the current gate decision | Treat absence as invalid |

These may be corollaries of existing theorems; do not duplicate kernels
for different labels. Bind the facts supplied to the kernel to the bytes
actually captured for the run. Parsing, hashing and gathering those facts
remain tested boundaries.

### Explicit rebinding (#327)

A premise adoption is a new recorded event. It names the old and new
revision, the particular run/step/premise, the actor's reported identity
and the reason. It does not rewrite the original done event or its
receipt, rerun a checker, authenticate the actor, or certify old work under
new premises.

Proposed pure admission extends the current repin decision with an
explicit selected set of changed premises and their resolution facts:

| Proposed theorem | Required property |
|---|---|
| `rebind_requires_resolved_selection` | Every selected new premise resolves uniquely and is explicitly named |
| `rebind_is_local` | Unselected premises, other steps and other runs are unchanged |
| `rebind_preserves_history` | The original completion and its old premise revisions remain represented |
| `rebind_does_not_satisfy_gate` | Adopting a premise revision cannot make stale/failed/missing mechanical evidence pass |
| `rebind_does_not_rewind` | The plan's cursor and done-event history remain monotone |
| `rebind_not_mechanical_evidence` | The adoption remains an on-record decision, not a new mechanical check |

Mutants: update every step; silently adopt the latest revision; erase the
old pin; treat rebinding as a new passing receipt; accept an unresolved
target; move the cursor back. Tie each to a named theorem before wiring.

The exact command flags and display words belong in the implementation
amendment to the [premise RFC](2026-12-02-premise-pins.md). Existing
`plan repin` for policy drift must not silently acquire broader effects.

### Protocol and trust boundary

Extend the smallest existing gate/repin write model that actually matches
the implementation. Model capture, execution, concurrent premise changes,
receipt publication, explicit adoption and crash points. A before/after
digest comparison alone does not prove a checker read an immutable
snapshot; include edit-and-revert cases. Either provide captured inputs to
the checker or state the weaker observed-input claim exactly.

Use kill/fault tests for the concrete write path. Keep original receipt
files immutable. Reuse the write lock and recheck protocol; do not introduce
a second publication protocol without necessity.

**Referents:** each selected record ID and revision, plus run/step/gate.
**Universe:** the declared premise set, its resolved records and existing
receipt inputs. Unresolved entries are printed, not dropped.
**Sites:** gate execution/currency and explicit rebinding. Unknown input
cannot make a current mechanical pass; later-step behavior remains the
existing policy unless that later step explicitly owes the premise/gate.

## Motivation and current evidence

The [journey guide](../guide/ontology-journey.md) and executable recipe
exercise the ontology and reflection flow from dev.50, but still describe
plan premises as unavailable. #257 shipped in dev.52:
`plan advance` records record revisions and later edits mark a done step
stale. This is a completion-time snapshot, not evidence of what the worker
read at planning time.

[#286](https://github.com/writfold-dev/writfold/issues/286) still owns its
unfinished replay and structural comparison acceptance.
[#326](https://github.com/writfold-dev/writfold/issues/326) and
[#327](https://github.com/writfold-dev/writfold/issues/327) contain the
remaining premise work. #329 now owns the missing standards experiment.

## Behaviour

The existing dev.52 behavior is the first recipe stage: an explicitly
declared step premise is recorded at advance, and a later edit is visible
as staleness while the step stays done. Do not imply that this checks the
revision the agent originally used.

The next stage declares premises on a gate. A changed or unresolved
premise makes its old result inapplicable through normal currency
judgment. A fresh check can then establish new evidence for the new
inputs.

An explicit adoption can acknowledge a new premise for a selected step.
It must remain visibly different from rechecking work. If downstream work
requires a fresh gate, adoption cannot bypass that requirement.
Automatic invalidation of every downstream step is outside this RFC;
a later step must declare what it needs.

## Design and exercised sequence

Extend `docs/guide/recipes/ontology-journey.sh` and its existing test
instead of creating a second disconnected demo.

1. Declare service/database/team kinds, inherited typed constraints,
   ownership and the retirement lifecycle. Show valid, invalid and
   unread-scope cases.
2. Create knowledge records and a plan with a real `premise=<ID>`.
   Complete the step, record its exact premise revision, then change only
   the premise. Assert the original step remains done and is stale.
3. Add the #326 gate-premise case when it lands. Independently vary the
   declared premise set, record bytes, gate definition, checker inputs
   and checked subject. Record which binding became stale or unknown.
4. Try retirement with no receipt, failed evidence, a wrong-service
   receipt and a stale receipt. A current record-bound pass permits the
   configured transition; an allowed on-record exception stays visible.
5. Exercise #327's explicit adoption. Assert original done/receipt bytes
   are unchanged, the adoption names exact revisions, and a stale
   mechanical gate remains stale until checked again.
6. Retain a reflection citing the affected declaration. Make a reviewed
   Git change to that declaration. Preserve old receipt bytes and show
   the newly computed judgment. Do not label the reflection's quality
   as mechanically verified.
7. Replay the common structural cases from #329. Preserve differences
   caused by incomplete scope, empty targets and execution obligations.
8. Rebuild the SQLite index and repeat from a fresh clone. Compare
   semantic judgments, pins and source witnesses; normalize run IDs,
   timestamps and absolute paths only where the fixture documents why.
9. Extend the recipe with #332's execution view when available. The
   current recipe must say which notions it exercises and which it does
   not; a fake worker exercises plumbing, not model adherence.

Stages 1-2 can run immediately. Later stages keep their named dependencies
visible; do not leave the whole existing recipe blocked behind optional
future query or tool-contract features.

## Compatibility and reversibility

New receipt/adoption fields need a concrete schema decision in the
implementation RFC amendment. The owner permits pre-alpha breaking
changes. Older evidence must remain historical, or explicitly unreadable
under a documented new schema; it cannot be reinterpreted as a new pass.

No-premise runs retain their current semantics. Reverting the feature
must not remove historical events or quietly turn unrecognized evidence
into success.

## Alternatives

Citing a record in prose alone does not provide a declared plan dependency.
Silently rebinding on every status read would hide why earlier work was
done. Rerunning every old step on any change would discard the recorded
history and is unnecessary. Explicit new checks or recorded adoption
provide distinct, reviewable actions.

## Evidence and tests

Use the real binary's commands and keep expected/actual outputs in the
existing recipe tests. Exercise missing/ambiguous/unreadable premises,
wrong run/step/subject, changed definition membership, malformed receipts,
concurrent changes and edit-and-revert. Verify old event/receipt hashes
before and after adoption.

Run the named proof gates before kernel wiring, the matching TLC model
where the protocol changes, and quality/unit for implementation. Pure
documentation reconciliation runs link/metadata checks; changed example
output must come from a replay. No runtime test or new proof is claimed
by this proposal.

## Rollout and ownership

| Milestone | Issue | Deliverable | Size |
|---|---|---|---|
| v0.6.0-dev.53 | #333 | Accurate status and claim-to-recipe links | S |
| v0.6.0-dev.53 | #335 | Replay the already-shipped step-premise stage (stages 1 and 2) | S |
| v0.6.0-dev.53 | #329 | The standards comparison fixture | M |
| v0.6.0-dev.57 | #326 | Gate premises and currency: proofs and model first, then wiring | M |
| v0.6.0-dev.58 | #327 | Explicit, history-preserving adoption: proofs first, then the verb (built) | M |
| v0.6.0-dev.58 | #286 | The full journey and its failure matrix, replayed; closes | M |
| Later | #332, #146 | Execution view and actual contract examples (stage 9) | L each |

Within dev.57 and dev.58 the order is law first: the theorems and mutants
above, the protocol model, one claims run, and only then a commit that
changes a verb. #280 tracks the whole follow-through; #113 can publish only
the stages that the recipe has actually exercised. Do not close #286 on the
basis of #257 alone. Stage 9 does not hold #286 open: the recipe says which
notions it exercises, and #332 adds the rest when it is built.

## Unresolved questions

None. Both questions are settled in the
[premise RFC](2026-12-02-premise-pins.md). For #326, the
[snapshot contract](2026-12-02-premise-pins.md#the-snapshot-contract-observed-input)
is observed input: the checker is handed nothing, and a receipt says only
that a premise had the same bytes before and after the check. For #327,
the [adoption amendment](2026-12-02-premise-pins.md#adoption-implementation-amendment-327)
fixes the command (`plan repin --step --premise --revision --reason --by`)
and the display (`[adopted]`, never a satisfied gate). Neither needed a
global replan engine.

## Decision log

- 2026-12-02: drafted at the owner's request. Recognize #257 as shipped,
  retain #326/#327 as the implementation owners, and make the unfinished
  replay, standards experiment and documentation work explicit.
- 2026-12-02 (triage): accepted under the standing acceptance of 21
  November 2026. Scheduled: #335 (the shipped stage, split from #286) in
  v0.6.0-dev.53, #326 in dev.56, #327 and #286 in dev.57. No longer blocked
  on #329, which is in dev.53 and whose decision was taken in the
  [standards decision](2026-12-02-ontology-standards-decision.md). The two
  unresolved questions (the adoption command and its display; the snapshot
  contract of a checker) are settled in amendments to the
  [premise RFC](2026-12-02-premise-pins.md) before their wiring.
- 2026-12-02 (#335, #333): implementation marked `partial`. Stages 1 and
  2 are replayed: the journey recipe's `retire` step names
  `premise=HBR-7`, its pin is taken at `plan advance`, and editing only
  the ticket makes the step read `!stale` while it stays done
  (`crates/writfold/tests/kb_ontology_journey_recipe.rs`; output in the
  [journey guide](../guide/ontology-journey.md) from the v0.6.0-dev.52
  release). Open: stages 3 to 9, with #326, #327 and #286.
- 2026-12-03 (#326): gate premises built in v0.6.0-dev.57, as the
  [premise RFC's amendment](2026-12-02-premise-pins.md#gate-premises-implementation-amendment-326)
  states them: the five conformance statements are theorems of
  `gate::premise` with their mutants, the snapshot contract is the
  observed-input one (the checker is handed nothing), and
  `spec/KbWriteGated.tla` models capture, an edit and revert during the
  check, and a crash. Stage 3 is replayed: the recipe moves the declared
  set, the ticket's bytes, the gate's definition, a file in its scope and
  the subject one at a time and shows which binding each moves. Open:
  stages 4 to 9 that the recipe does not yet replay, #327 and #286.
- 2026-12-03 (#327, #286): adoption built in v0.6.0-dev.58 as the
  [adoption amendment](2026-12-02-premise-pins.md#adoption-implementation-amendment-327)
  states it. The six theorems of "Explicit rebinding" are theorems of
  `plan::adopt` (`proofs/Writfold/Adopt.lean`), each unfolding its function,
  with the six mutants this RFC names (`adopt-every-step`,
  `adopt-latest-on-read` and `adopt-ignores-named`, `adopt-erases-recorded`,
  `adopt-passes`, `adopt-unresolved-accepted`, `adopt-open-step`) and three
  more; the law is `Calculus.adopt`. The protocol model is the smallest
  that matched, `spec/Loop.tla` (a create-new append named by an ordinal),
  not `KbWriteGated.tla`: an adoption writes no receipt and runs no checker.
  The recipe now replays stage 5 (adoption, both revisions named, the done
  event and the receipt kept by hash, the gate stale until a separate
  `gate run`), stage 7 (the native side of the fixture's 28 structural and
  scope cases, every verdict as expected, the nine divergences kept; the
  validator's side beside it met all 31 cases on the same build), and stage
  8 with both runs' plan judgments (the replay compared only `vocab check`
  before: the recipe stopped at its exit 2); stage 4 was already replayed
  in section 4 of the guide; stage 9 is not built, and the recipe ends by
  saying what it does not exercise. Open for #286: the replay on the
  v0.6.0-dev.58 release binary, and the website (#113).
