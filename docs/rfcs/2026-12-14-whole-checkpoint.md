---
rfc: "2026-12-14-whole-checkpoint"
title: "Cost the whole checkpoint and carry the gate judgment into resume"
status: accepted
implementation: not-started
authors:
  - tknawara
created: 2026-12-14
updated: 2026-12-14
issue: "https://github.com/writfold-dev/writfold/issues/418"
milestone: "v0.6.0-dev.76"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Cost the whole checkpoint and carry the gate judgment into resume

## Proof obligations

Keep the decisions of [#109](2026-11-24-resume-context.md) and
[#181](2026-11-27-run-directory-accounting.md). Repair two bindings to
already proved kernels, not their definitions. The dev.74 record at
`5568f7b6` covers these obligations **before** this wiring:

- `policy::met(standing, accept)` is the gate's judgment. `Policy.met_spec`,
  `waiver_rejected_never_met`, `met_narrows` and `Conform.policy_met_implements`
  link it to `Calculus.met` (including `met_narrows`). The mutants include
  `met-ignores-waived` and `met-default-counts-stale`.
- `packet::cut(costs, budget)` keeps the longest fitting prefix (`cut_spec`,
  `cut_maximal`, `all_fit_all_selected`). `required_omitted(kept, required)`
  counts the missing required rows (`omitted_counted`); `complete(kept,
  required, unreadable, unread)` is true exactly when none is missing and
  neither unread count is positive (`complete_iff`, `unread_never_complete`,
  `Conform.packet_complete_implements` → `Calculus.whole`, `whole_counts`).
  Mutants include `cut-drops-exact-fit`, `omitted-reads-zero`,
  `packet-complete-ignores-unreadable` and `complete-ignores-unread`.

Neither proof establishes that the caller supplied every line or used the
judgment of the gate it rendered. Those projections, Markdown parsing,
filesystem reads, row grouping, token estimates, rendering and hook delivery
stay tested. No new kernel, law, record format, scope or acceptance rule.
The [claims register](../guide/assurance.md#claims-register) names the
packet's run, universe, omissions and boundary. Changing the cut or policy
would require separate proofs before wiring.

## Problem

A thirteenth nonblank checkpoint line saying `STOP: migrations are blocked`
can be lost even at 8,000 tokens: the caller stops gathering after twelve
lines and reports a complete row. Following its ordinary `resume` recovery
path repeats the loss. Separately, rebuilding gate eligibility from the
strings `satisfied`, `attested` and `waived` can demote a policy-rejected
statement to an optional row even though `gate status` shows it as owed.

## Behaviour and design

- Select the run as before (#420 owns selection). Parse the newest `## `
  section and obtain its lines from the **same read**. Keep all nonblank
  lines, in order with their source positions, in one required checkpoint
  row. A missing optional file is not a read failure. Surface a failed read
  as unreadable, not a fabricated empty note.
- Pass `Judged::met()` with the rendered gate, including checklists. Only a
  gate judged met can move to the optional group. No inference from a
  status spelling, a `!` flag or optional JSON fields. Preserve the original
  standing and explanation; complete means the obligations are shown, **not**
  that the run is ready.
- Keep the current byte-based cost and grouping. If the checkpoint cannot
  fit, omit the entire row, never its tail. The packet reports `partial`,
  `required_omitted` and `unknown reason=budget` (exit 2). Name the original
  checkpoint path and heading line when omitted, so even a row larger than
  the CLI maximum can be read. Ordinary `resume` still pages whole rows.
  The session-start hook keeps its own delivery limit and exit contract.

## Alternatives, compatibility and rollout

Raising the cap moves the bug. Splitting one note into many required rows
would change counts and make it easier to read the start without its warning.
Keep the public row shape, IDs, citations and budget flags. A formerly false
complete can become partial. No pointer changes or new writes. Test 12, 13
and longer notes, a tight budget and recovery, source lines, text/JSON,
session start, required agent packets and rejected versus accepted statements.
A rejected attestation is not normally authorable under the current class
rules; test the adapter boundary without relaxing the grammar. Land with
`Refs #418`; close only after qualification.

## Decision log

- 2026-12-14: Accepted under the standing owner policy for #418. Use the
  existing judgments and fix the inputs, rather than add a second selector.
