---
rfc: "2026-12-15-evidence-credit"
title: "Credit a prior check without claiming another execution"
status: draft
implementation: not-started
authors:
  - tknawara
created: 2026-12-15
updated: 2026-12-15
issue: "https://github.com/writfold-dev/writfold/issues/440"
milestone: "Reuse before run"
supersedes: []
superseded_by: []
blocked_on:
  - "https://github.com/writfold-dev/writfold/issues/435"
  - "https://github.com/writfold-dev/writfold/issues/439"
  - "Choice of credit domain and conflict policy using a real consuming obligation"
---

# RFC: Credit a prior check without claiming another execution

## Proof obligations before any write design

[Lookup](2026-12-15-evidence-reuse.md) establishes neither permission nor
independence. Extend [evidence and binding](../../proofs/Calculus/Evidence.lean),
[accounting](../../proofs/Calculus/Account.lean) and
[receiver origins](../../proofs/Calculus/Received.lean), not just the
same-run predicate. Proposed pure `writfold-core::credit` interfaces:

- `admit(request, source_inventory, destination_inventory, rules, facts,
  now) -> DecisionWithReason`. Derive the exact source, destination,
  applicability and deciding records from the inventories. Require an open,
  unambiguous destination, one direct original eligible check, a complete
  live basis including dependencies, affirmative permission under **all**
  applicable policies and no disqualifying conflict or duplicate. Do not
  pass a caller's `can_reuse` flag to the kernel.
- `project(credit, inventories, rules, facts, now) -> Support` repeats the
  decision at consumption, excluding only that exact credit from its own
  duplicate test. `Support` must distinguish imported support from a new
  check, a statement, a waiver, a refusal and insufficient knowledge.

| Required laws | Controls that must break them |
| --- | --- |
| `credit_iff` including a reachable positive closed-source example; `opt_out_never_credits`, `credit_policy_narrows` under the meet of policies | Always refuse, accept an absent opt-in, use policy union, ignore a stricter consumer. |
| `credit_preserves_origin`, `no_chain`, `receiver_never_promotes` | Copy a pass with a new timestamp, substitute a same-word filing, accept another credit as root or label it receiver-owned. |
| `one_origin_one_credit` in a specified domain, `duplicate_merge_withholds`, `no_independent_support` | Compare paths alone, count the same origin twice through different aliases, choose a merged sibling by time, count the import as a second reviewer. |
| `recheck_exact`, `drift_withholds`, `no_failure_masking` | Trust the saved verdict, ignore the last dependency, reset age, use a success superseded by a failure, or silently prefer a passing run to a conflicting run. |

Prove these against the source and destination **together**. Existing
`own_is_unshared` is about an unnamed reference under two own requirements,
not global uniqueness. `older_never_outvotes` assumes a common order, not
local counters from different runs. Neither theorem discharges this work.
Record the laws and links, sorts, words and lifecycle entries, totality,
extracted conformance, audit and calibrated mutants before any wiring.

**Tested, not proved:** Git/file identity collection, consistency of the
observed cut, digest and clock IO, publication, parsing, site integration
and display. For the [claims register](../guide/assurance.md#claims-register):
the referent is one original filing for one destination obligation; enumerate
all relevant filings, conflicts and uses in the declared domain. Print
missing inventory and conflicting paths; unknown never grants credit.
A guard's handling of unrelated events is not changed. Requiring a lookup
is different from requiring a current pass.

## Motivation and example

Suppose a closed run has a pass for a review and a new run owes the same
check. An operator should be able to point to the old work **if** the
consumer explicitly accepts it. A proposed read would say “supported by the
check in run A at T; credited in B by Pat for this reason”, not “B ran the
check”. When the original expires, the filing in B remains history but no
longer supplies support. The next action is to check again. Neither closing
A nor reopening B renews evidence.

A separate dev.80 experiment used an explicit `runs/A/observed/…json` path
for a positive observation in another run's checklist. A permissive item
accepted it. An `own_evidence` item and an `evidence_from` item naming a
gate refused the tested references; `none-found` rejected the other run's
negative look. These are **different claims**. A permissive citation is not
a receipt transfer or independent review. Preserve these cases as controls;
changing today's citation policy would need its own decision.

## Proposed boundaries and protocol

1. Default off. Start with a directly pinned passing mechanical check, no
   recursive imports. Resolve an explicit destination run, exact obligation
   and revision, current policy and exact source run/path/digest. Keep the
   original subject, definition, time, outcome, actor and producer. The new
   actor and reason describe the request only. Reject missing origin identity.
2. Derive the source's deciding check under its own applicable order; reject
   a superseded success. Never use an import to overrule a destination
   failure or to resolve an unordered conflict. No opt-in bypasses `own`,
   `takes`, `evidence_from`, invocation binding, independent reviewer rules,
   mandatory reruns, strict handoff or release qualification. No fresh
   receipt, gate trailer or extra independent vote is minted.
3. Re-read and rejudge the source, destination, conflicts and policy under
   the publication lock. Write one create-new reference, not a copied
   receipt. Rebuild the decision from tracked records after a crash or
   merge. A local lock cannot exclude other clones. Competing references
   must not produce two usable credits after reconciliation.
4. At **each** consuming decision re-resolve from the current facts: status,
   step advancement, enabled guards, posting and gated transitions where
   applicable. A missing, withdrawn, expired or changed dependency withholds
   support without rewriting history. Unmodified readers must not interpret
   the new file as a local pass. A hook cannot prove an external action was
   performed atomically with the check.

Before implementation, model the actual protocol in TLC: concurrent claims,
revocation, interrupted write, lost acknowledgement and retry, merge of
independent histories, and source movement before use. Require reachable
success and recovery, a negative control per safety property, then matching
fault-injection and two-clone tests. A bounded model does not prove IO or
prevent two disconnected actors from acting before they synchronize.

## Alternatives and unresolved questions

For now rerun the gate. Copying the receipt invents a producer. Treating
any current hit as support permits cherry-picking. Replacing a premise via
`plan adopt` answers a different question. Adding a mandatory remote
coordinator or signing service is outside this design.

- Which real obligation permits reuse? Specify both sides' policy syntax,
  scope of conflicts and a non-vacuous positive example before acceptance.
- Is the accounting domain one destination run, one review revision, or
  another explicitly enumerable set? Define stable origin identity across
  imports and aliases. If it cannot be established, refuse. Do not promise
  global exactly-once consumption in offline Git clones.
- Which competing failures are comparable? In the absence of a common
  order, withhold disputed credit. Specify how a new original check can
  resolve it without erasing a historical failure.

## Compatibility and rollout

Do not add a verb, file schema, policy switch or new standing on this draft.
Require a concrete publication layout, refusal examples, compatibility and
rollback tests, the proof and protocol evidence above, then unit and quality
qualification. No change to existing ordinary citations or the receiver.

## Decision log

- 2026-12-15: Separated from discovery pending the validity proofs, reader
  and the accounting decisions above. No authorization to ship or to count
  adopted evidence toward any existing requirement.
