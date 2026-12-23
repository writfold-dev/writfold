---
rfc: "2026-12-18-harness-effect-kernels"
title: "The harness's effect kernels: one exact edit, grants, a supervised command, what a result may claim"
status: accepted
implementation: partial
authors: [Opus]
created: 2026-12-18
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/455"
milestone: "Harness: backlog"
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

## Amendment: a change the command could not have made (22 December 2026)

Tracking issue: [#954](https://github.com/writfold-dev/writfold/issues/954).
From daily use of the harness beside other programs that write to the same
tree (a second session, a snapshot timer).

**The fault.** `attribute(changes, complete, write)` answers `Violation`
for any change inside the tree when the call did not ask to write, and for
any change to `.git`, the KB or `.writfold/`. But a contained command is
started with the tree bound read-only unless it asked to write, and with
those three places read-only even then. It cannot have made such a change.
When another process writes meanwhile, a command that only read is reported
as `violation: it changed what it had no right to`, with an error status.
The result blames the command for something the host itself made
impossible, and the model acts on it.

**The decision.** The kernel is told whether the command ran contained, and
sets aside the changes containment rules out before judging the rest:

```rust
pub struct Attributed { pub own: Attribution, pub elsewhere: usize }
pub fn could(contained: bool, write: bool, landed: Landed) -> bool;
pub fn attribute(changes: &[Landed], complete: bool, write: bool, contained: bool) -> Attributed;
```

`could` is false exactly when the command was contained and the place was
bound read-only for it: any place when it did not ask to write, and
`Reserved` always (`Unguarded`, below, is neither). `own` is today's answer over the changes for which
`could` holds; `elsewhere` counts the others.

Laws (`proofs/Calculus/Run.lean`), to prove before any wiring:

- `contained_readonly_never_violates`: contained, not `write` and no change
  `Unguarded` gives `own` = clean (or unknown from a gap), whatever changed.
- `contained_reserved_set_aside`: contained, and every change `Reserved`,
  gives `own ≠ .violation` and `elsewhere = changes.length`.
- `unguarded_never_set_aside`: an `Unguarded` change is a violation.
- `uncontained_as_before`: not contained gives `elsewhere = 0` and `own`
  equal to the answer of the function as it is today. A command that ran
  outside the sandbox is judged exactly as now.
- `elsewhere_never_counted`: `own = .changed n` gives `n + elsewhere =
  changes.length`: nothing set aside is counted as the command's, and
  nothing is lost.
- `violation_survives_gap` and `clean_needs_complete` hold of `own`
  unchanged. `readonly_root_never_written` holds as it is for a write call
  and for an uncontained one (`Outside` under a write call is still judged,
  which is the careful side); for a contained call that did not ask to
  write, a change to a tool root is set aside like any other.

Mutants: `contained-ignored` (always judges as uncontained),
`elsewhere-counted`, `reserved-could`, `uncontained-set-aside`,
`unguarded-set-aside`.

**What the sandbox leaves writable** (found while wiring, 23 December 2026).
"Read-only for it" is not the same as "reserved, or no write". Four places a
call may not change are writable all the same, and `Reserved` or `Granted`
alone would set a real violation aside: a nested repository's `.git` (only
the top one is bound read-only); a `.git` or `.writfold/` that did not exist
when the command started (nothing to bind); a KB below a folder the command
renamed away; and a folder a call asked to write by name without asking to
write the tree. The host says so with a fourth `Landed`, `Unguarded`: it
`could`, and it is a violation. `Reserved` means a reserved place the sandbox
did bind. A call with a folder to write never stands on the last command's
inventory. The signatures above are as decided.

**What the result says.** Changes set aside are still shown, on a line of
their own, and never as the command's:

```text
changed nothing on disk
meanwhile 2 paths changed that this command could not write: src/lib.rs, .git/refs/wip/x
```

The status is not an error for them. They are not in the receipt's
`changed` count, and the shell-written-files ledger does not credit them to
the call.

**What it does not do.** A write call's changes inside the tree it may
write are still attributed to it even when another process made them: the
two cannot be told apart from an inventory, and the existing rule for a
cached inventory already withholds attribution where it can. Containment
stays the host's fact: the kernel is told `contained`, as `admit` decides
it. If the sandbox itself failed, a change would now be reported as
"meanwhile" where it used to be a violation; it is still printed, so it is
not hidden.

## Amendment: what an inventory holds (22 December 2026)

Tracking issue: [#955](https://github.com/writfold-dev/writfold/issues/955).

The inventory around a command stops at 200,000 entries, and then every
result is `changes unknown`. It descends into everything, including folders
Git ignores. An ordinary Rust checkout with a build is past the limit: this
repository's own tree has 223,787 entries, 214,997 of them under `target/`.

The universe of an inventory becomes the tree without the folders Git
ignores. An ignored folder is one entry, not descended, and is **declared
out**: when a command ran while such folders exist the result names them
once (`not observed: target/ (ignored by Git)`), so the claim is exact
about what it covers and `Clean` and `Changed` are again reachable. `.git`
is kept in the universe, as it is `Reserved`. A tree with no repository is
walked whole, as today. `search` already leaves ignored files unread and
counts them; the two walks share the rule. No kernel changes: `complete`
keeps its meaning over the universe that is walked, and the declared-out
line is the remainder law U asks for.

**The law of what is left out** (23 December 2026). A folder is left out only
if it holds nothing tracked and Git ignores it whole: every file in it now,
and any file written there later. A folder whose files merely all match a
pattern today is walked. It is a property of Git's rules, not of a kernel, so
it is held by a test over generated trees
(`a_folder_left_out_holds_only_what_git_ignores_now_and_later`) rather than a
proof. A command that could write and changed nothing elsewhere is not
`changed nothing on disk`.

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
- 2026-12-22: two amendments from daily use, accepted under the owner's
  standing approval. A change a contained command could not have made is set
  aside, not called its violation (#954; laws first). An inventory leaves
  folders Git ignores out and says so (#955).
