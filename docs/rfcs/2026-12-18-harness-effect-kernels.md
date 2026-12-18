---
rfc: "2026-12-18-harness-effect-kernels"
title: "The harness's effect kernels: one exact edit, grants, a supervised command, what a result may claim"
status: accepted
implementation: partial
authors: [Opus]
created: 2026-12-18
updated: 2026-12-18
issue: "https://github.com/writfold-dev/writfold/issues/455"
milestone: "Harness 2: real work"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The harness's effect kernels

The [direction RFC](2026-12-18-harness-direction.md) puts every effect of the
harness behind one path that Core's policy judges first and records after.
The turn kernel (#464) says *when* a call may be dispatched. This RFC fixes
*what four kinds of call may do* once dispatched, as pure kernels in
`crates/writfold-core` proved in Lean over their Aeneas translation, before
any of them is wired into a tool (owner rule: formalization first). The
tools themselves (#455 `edit`, #456 `run`, #468 result trailers, #478
`spawn`) stay where their issues put them.

## Proof obligations

All four are proved (18 December 2026). Each kernel is linked by an
`*_implements` theorem to its calculus in `proofs/Calculus`, for every
input, and is total (never fails) unless stated.

| Kernel | Calculus | Laws | Issue |
|---|---|---|---|
| `native::splice::batch::apply_all(text, known, edits, seen, seen_generation, now, generation) → Applied(bytes, flags) / Refused(Balk, index)` | `Calculus.Splice.applyAll` | Replaces the single-edit `native::splice::apply` of #455, which nothing called once `edit` took several replacements (#535). `each_unique_exact`: each `before` is non-empty and occurs exactly once in the bytes it is applied to, overlapping occurrences counted. `complement_unchanged_all`: the result is the original with exactly the occurrences replaced. `all_or_nothing`: a refusal leaves the file. `within_read`: each `before` lies within bytes the session read. A read is fresh only at the file's present non-empty digest and write generation, so it cannot be replayed after a write that restored the same bytes. | #455, #535 |
| `native::grants::{allows, meet, child}` | `Calculus.Grants` (a grant set is a function from effect to `Bool`) | `meet_exact`, `grants_narrow` (child allowed ⇒ parent allowed, every effect), `never_more_than_asked`, `spawn_needs_spawn`, `narrow_trans` (any depth of descent). | #478 |
| `native::run::{admit, attribute, credits}` | `Calculus.Run` | `readonly_never_runs`; `run_within_grants` (shell held; write and network exactly as asked and held); `contained_unless_granted` (uncontained only when containment is not met and the policy is an explicit grant that was given) and `refuse_mode_contained` (the default policy never runs uncontained); `violation_survives_gap` (a change to a reserved place, outside the granted tree, or without write access is a violation even from an incomplete inventory); `clean_needs_complete`; `run_never_credits` and `credit_is_gate` (only Core's gate path is gate credit). | #456 |
| `native::receipt::{cover, saw}` | `Calculus.Receipt`, over the proved `Native.extent` | `gap_stays_gap` (a reply that is not exactly the selected bytes covers `unknown`), `range_never_whole`, `whole_is_source`, `left_exact` (a part names exactly the bytes left), `unknown_never_saw`, `unrecorded_never_saw`, `whole_needs_whole`. | #468 |

Mutants that must break them (all calibrated): eighteen implementation
mutants, at least one per extracted function (for example: replace the first
of two occurrences, keep `before` in the result, ignore the write
generation, join instead of meet, skip the spawn check, let a read-only
worker run, treat any grant as an explicit one, accept a change to a
reserved place, count from an incomplete inventory, credit a command, call
a range whole, call a gap a part, meet `saw:` without a record), and sixteen
law mutants of the calculus. `narrow_trans` and `refuse_mode_contained` are
derived from laws their mutants break.

### What stays tested and not proved

Reading a file and hashing it, keeping the write generation, writing the
result and recording digests before and after (#455). Classifying a call's
effect and the grants a session starts with (#478). Landlock and seccomp,
observing the file system before and after a command, supervising the
process, its timeout and descendants (#456): **containment, not proof**.
Rendering the trailer text, `search`'s counted gaps and `kb`'s pass-through
(#468).

## Decisions

- **The edit is one exact replacement.** `before` must be non-empty and
  occur exactly once in the file's present bytes; overlapping occurrences
  count. There is no fuzzy match, offset relocation or whitespace trimming.
  The kernel builds the result itself, so `complement_unchanged` is a
  property of the bytes the host writes, not of a description of them.
- **A read is fresh only at the same bytes and the same write generation.**
  The host bumps a file's generation on every recorded write. A read taken
  before a write is stale afterwards even if the write restored the bytes,
  which also makes a replayed edit (the same approval used twice) stale: the
  first application bumped the generation.
  The check is a decision over what the host observed; it does not close
  the window between the host's re-read and its rename against a writer
  outside the harness. `spec/HarnessEdit.tla` (#455) showed that, so the
  run's work tree has one writer.
- **A size refusal instead of a panic.** An edit whose result could exceed
  `usize::MAX` bytes is refused (`Balk::Size`), and the internal copy stops
  rather than overflow, so every function is total.
- **Grants are a meet.** A child's grants are what its spawn asked for and
  its parent holds; a parent without `spawn` has no child. Asking for more
  than the parent holds narrows silently in the kernel; the host reports
  what was dropped.
- **Uncontained commands are a parameter, refused by default.** The owner
  has not decided whether an uncontained mode with an explicit grant is
  wanted (direction RFC, open question 5). The kernel takes the policy as an
  input: `Refuse` (the default) never runs a command without containment;
  `Grant(answered)` runs it uncontained only when the explicit grant was
  given, and the result records `contained = false`.
- **Attribution prefers a violation to a gap and a gap to a count.** A
  violating change is reported even when the inventory is incomplete; with
  no violation and an incomplete inventory the answer is `Unknown`, never
  `Clean`.
- **Coverage comes from the proved extent.** A read's trailer can claim
  `whole` only for the exact whole file, a part names exactly the bytes left
  out, and anything the extent check does not confirm is `unknown`.

## Alternatives

- *Prove only the decision and let the host build the edited bytes.* Rejected:
  `complement_unchanged` would then be about a description, and the bytes
  written could differ from it.
- *A path-scoped grant language now.* Deferred: grants are per effect kind
  until a real flow needs path scopes (#472); a scope is a further meet.
- *Verus for the copy loop.* Dropped with Verus (owner, 18 December 2026):
  Aeneas reaches it.

## Decision log

- 2026-12-18: Written and proved before wiring, under the owner's rule that
  formalization comes first. Accepted under the accept-by-default rule.
- 2026-12-18: The owner decided the open choice on uncontained commands:
  allowed, with the operator's permission for that exact call. The
  [operator decisions RFC](2026-12-18-operator-decisions.md) replaces the
  `Uncontained` policy input of `native::run::admit` with the reach the
  call asked for and an approval, and `contained_unless_granted` with
  `uncontained_needs_approval` and `contained_when_not_asked` (#547).
  Until that is proved and wired, `run` refuses as described above.
