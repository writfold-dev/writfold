---
rfc: "2026-12-14-recorded-exits"
title: "Compare adjacent recorded loop exits, not attempts at progress"
status: accepted
implementation: in-progress
authors:
  - tknawara
created: 2026-12-14
updated: 2026-12-14
issue: "https://github.com/writfold-dev/writfold/issues/111"
milestone: "v0.6.0-dev.77"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Compare adjacent recorded loop exits, not attempts at progress

## Summary and motivation

[The replay inventory and grooming](https://github.com/writfold-dev/writfold/issues/111#issuecomment-7704281390)
found that two rounds can cite **one** failed receipt. A round is not a
command invocation. Compare two recorded observations of one mechanical
exit gate, not all the work between them. This is a kernel only. It does
not adopt [draft #114](https://github.com/writfold-dev/writfold/pull/114).

## Proof obligations

In `crates/writfold-core/src/exits.rs`, extract three functions. Prove
`*_spec` and `*_total` for each over the translation, and link each by
`*_implements` to plain Lean in `Calculus/Exits.lean`:

- `delta(&[u8], &[u8]) -> Delta` implements `exitDelta`: `Same` iff
  nonempty and equal, `Changed` iff both present and unequal, otherwise
  `Unknown` (`exit_delta_exact`). Prove `deltaOf_onto`.
- `outcome_delta(Delta, Outcome, Outcome) -> Delta` implements
  `exitOutcome`: `exit_outcome_exact` requires the same definition and
  two known results. Two failures agree; pass and fail differ.
- `compare(Option<&Observation>, Option<&Observation>) -> Option<Comparison>`
  implements `compareExits`. `exit_pair_exact` requires both observations,
  consecutive body rounds starting no earlier than round two, identical
  nonempty context and two explicit references. `exit_fields_exact` keeps
  reference reuse separate from subject, inputs, definition and outcome.
  No word here authorizes an action.

Kernel mutants must break the corresponding spec: count empty bytes as
same or invert equality; compare through a changed checker, equate doubts
or miss a changed outcome; admit round one, a gap, another context or a
missing reference, misreport reuse, or substitute the wrong source for a
named field. Core mutants break the corresponding laws by treating a
missing value as comparable, dropping the checker condition, relaxing
adjacency or confusing the reference with the subject.

No printed word, site or claims-register row changes. The universe is
one gate at two specified boundaries. `None` is an unknown pair, never
permission to skip back to an older record. A future reader must show
both round numbers, both sources and any unresolved remainder. Parsing,
file and Git IO, projection and rendering are **not** proved or built
here. Before wiring, test those boundaries against recorded events after
restart, including missing/corrupt files, conflicting references, changed
pins, reused evidence and a spent loop. Register the site then.

## Design and behaviour

[`plan again`](../../crates/writfold-kb/src/plan/again.rs) writes the
[`until`](../../crates/writfold-kb/src/plan/until.rs) a body **began on**:
gate, displayed standing and optional evidence path. Use the body round
number, not a timestamp, receipt sequence or raw splice ordinal. The first
possible pair is rounds 2 and 3. Do not invent a first or terminal snapshot,
attribute work to the preceding body, or infer a receipt from a standing.
The caller retains both observations and every receipt; `compare` borrows.

Support only intact, explicitly referenced mechanical command receipts
for repository subjects, not KB record or run-record checks, statements,
waivers or prose.

The caller must validate the history, resolve one immutable receipt per
reference, check run, gate, subject and evidence binding, and supply
unambiguous canonical encodings. Missing, corrupt, unsupported, ambiguous
or unbound observations are `None`. A path alone is **not** a content pin:
`until` stores no receipt digest. A valid self-digest does not authenticate
history or prove what bytes were present then. Conflicting reads of one
reference cannot be supplied as two valid observations. Establishing these
facts is an assumption, not a capability claimed for today's reader.

| Input | Meaning and comparison |
|---|---|
| context | Run, loop parent, pinned body and include closure, exit gate, subject repository and scope declaration. Require the same tuple; a repository basename alone is insufficient. |
| receipt | Canonical identity of the referenced receipt in that run. Equal means reuse, not two failures. Distinct references are not proof of independent execution. |
| subject | Recorded scope content digest, not HEAD or dirty count. |
| inputs | Declared premise IDs and recorded blob revisions in declaration order, not display paths. A known empty list has a nonempty encoding. |
| definition | Recorded definition digest, including checker `inputs` and scripts. The receipt does not give separate digests for each checker input. This is the supported contract, not a pin of the entire environment. |
| outcome | Recorded `gate::Outcome`, not stdout, exit-code detail or the gate's current standing. A changed or unknown definition withholds outcome comparison. |

An absent premise list means a known empty inventory only if the caller
can establish that none were declared. An empty field is unknown, not the
digest of an empty subject. Keep independently known dimensions even if
another is unknown. Session, clock, logs, incidental edits and prose
feedback are not inputs. A changed field is not improvement; identical
results do not rule out a useful retry.

## Compatibility, alternatives and rollout

No CLI, schema, write protocol or admission change. The existing
[loop bound](2026-11-21-loops.md) alone still limits rounds. A score or
stall gate would turn recorded equality into an unsupported judgment.
In dev.77 add the laws, kernel, extraction, links, audit and mutants and
test the cases above, including boundary arithmetic and a flaky rerun.
The proofs gate must pass before any later reader or report is wired.
Reverting this slice changes no stored data.

## Decision log

- 2026-12-14: Accepted by default under the owner's standing rule, limited
  to this observational kernel for #111. No acceptance of the broader draft.
- 2026-12-14: Named the kernel `exits`, not `attempt`, to describe its
  evidence and preserve the shared Lean discriminant order. The extracted
  module and links build in isolation. Gate and mutant calibration pending.
