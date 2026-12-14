---
rfc: "2026-12-14-execution-replay"
title: "Read one execution trail in two clean clones"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-14
updated: 2026-12-14
issue: "https://github.com/writfold-dev/writfold/issues/421"
milestone: "v0.6.0-dev.77"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Read one execution trail in two clean clones

## Proof obligations

None new: no decision logic changes. Use the existing [laws](../writfold/laws.md):

- `plan.current` implements `Life.firstOpen` (`plan_current_implements`):
  the cursor does not rewind. `plan.premise.stale` implements `Reading.refresh`
  (`premise_stale_implements`): a new reading keeps the event. `pin.revision`
  implements `settle` (`pin_revision_implements`); an unresolved revision is
  not evidence of change.
- `gate.judge` implements `deciding` (`gate_judge_implements`): the newest
  counting evidence decides, not necessarily the receipt named at completion.
  `gate.Standing.met` implements `met` (`gate_met_implements`). A definition
  pin compares recorded and present bytes (`policy.pin_one`, `pin_one_spec`).
- [#377](2026-12-05-plan-fresh.md) accounts for done steps at a **guard**
  (`plan_fact_implements`, law U). Do not turn packet coverage into that
  decision, or print its unknown as a historical gate verdict.

These are not proofs that Git, the index, parsers, policy resolution and
CLI rendering deliver the same facts. Test that boundary, including exits,
file effects and checker invocations. No new claim, mutant or protocol. A
new classification would need a kernel, laws, proofs and mutants first.

## Problem and behaviour

The [dev.74 inventory](https://github.com/writfold-dev/writfold/issues/421)
found a done step flagged stale even though its gate remained satisfied.
Its **step** premise had moved. A complete resume packet still listed work
owed. Rather than add a replay command or replay the checker, make this
example reproducible with the existing CLI and explain how to read it.

## Design and evidence

Record one run in a KB alongside a subject repository. Trace the saved
plan template through the splice and policy pin to both required checks;
link the done node's premise blob and `met` entry to the design receipt,
its subject commit, scope, definition and observed result. Leave the next
step owing `unit`. Commit the history once. For each case, clone both
repositories independently twice at matching commits, with no local
pointer or inherited index. Rebuild each index and name the run in
`plan status --gates`, `gate status` and `resume --packet`. Compare the JSON
answers and exits within each pair, not machine paths or terminal layout.
Use one binary and no time-dependent requirements. Check expected obligations
as well as agreement: two clones could agree on the wrong answer.

- Unchanged: design done and satisfied. Separately, `gate waive unit`
  under `accept = ["satisfied"]` must refuse (3), leaving the same work.
- Edit only the premise or only scoped source bytes. Keep completion;
  distinguish a stale step from a stale gate.
- Malform just the cited receipt. Keep the done event, require an invalid
  filing and open gate, and check partial coverage rather than infer a pass.

Compare worktree files before and after, including untracked files, and
count both checkers outside the trees. Allow derived state under `.git`.

## Limits and rollout

Ship a regression fixture and guide in dev.77. No migration, new binary
surface, scheduler, model reproducibility or hosted enforcement (#373).
A missing view is the recorded binding beside today's deciding evidence,
including unreadable or superseded receipts. The fixture does not specify
new verdicts. For #111 retain the full node identity (including round where
present); neither timestamps nor log churn establish progress. For #110
reuse the unchanged done event and outstanding obligation as a baseline
before varying a route, not as proof of final acceptance. This example has
no loop, replan, policy change or expiry boundary.

## Decision log

- 2026-12-14: Accepted under standing owner policy for #421. Test and
  document the existing readings before proposing any new interface.
- 2026-12-14: [Fixture](../../apps/writfold/tests/kb_execution_replay.py)
  exercised directly against released dev.75; [guide](../guide/execution-replay.md)
  records the five cases. Both clones agreed in each case. The fixture also
  runs from `kb_execution_replay.rs` with Cargo's binary. No claim here of
  running that build or passing a release gate.
