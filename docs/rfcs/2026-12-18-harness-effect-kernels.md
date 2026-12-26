---
rfc: "2026-12-18-harness-effect-kernels"
title: "The harness's effect kernels: one exact edit, grants, a supervised command, what a result may claim"
status: accepted
implementation: partial
authors: [Opus]
created: 2026-12-18
updated: 2026-12-26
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

## Amendment: an edit needs no read first (26 December 2026)

Tracking issue: [#1584](https://github.com/writfold-dev/writfold/issues/1584).
Laws first: drafts are beside this file
([Splice.lean](2026-12-18-harness-effect-kernels/Splice.lean),
[HarnessEdit.tla](2026-12-18-harness-effect-kernels/HarnessEdit.tla)) and
were checked; nothing is built.

**The need.** `edit` refuses a file the agent has not read, and a `before`
outside the lines it read. In one long session 18 of 23 reads were a few
lines of the file about to be edited (median 560 bytes), read for the
licence and nothing else; after two refusals the model wrote files through
the shell, where nothing shows a digest. The rule taxed the one tool that
keeps receipts.

**The decision.** Of the issue's two ways, the first: a `before` that
occurs exactly once is its own licence. The second (the refusal shows the
lines and credits them) is rejected. It costs the request that the licence
read costs, it keeps the refusals that sent the model to the shell, and it
makes a call that failed change what a later call may do.

### What the rule protected, and where each half goes

| The rule kept out | What keeps it out now |
|---|---|
| An edit of bytes the model never had | The match. The bytes an edit removes are in the call, byte for byte, and they stand at the one place where they occur in the file's present bytes; no other byte moves. That is proved today and is unchanged (`each_unique_exact`, `complement_unchanged_all`, now also in one statement, `removed_is_named`). A licence read of those lines showed the model nothing its own `before` does not hold |
| An edit on a view that is no longer true | The view, which stays. A match cannot show this: `before` may still occur once in a file that another writer changed around it |

### The view

An agent's **view** of a file is the file as it was at the end of that
agent's last call that read it, wrote it, or was a command whose result
names it as changed: its digest and its write generation. An agent with a
view edits only the file of that view. An agent with none edits what is
there.

| | |
|---|---|
| Renews the view | A `read` of any part. The agent's own `edit` or create. The agent's own command, for each file its result names as changed by it, or, when the command was not contained, as changed "by it or by another program" |
| Does not | A write by any other agent of the session, a child's and the parent's included: it moves the file's generation, so every other view of it is stale (the views are per agent, #526). A change the result sets aside as another program's (`meanwhile …`). A change the result does not name because its list was cut. A tree that was adopted. Another program writing between two calls |
| A context cut | Changes no view. A view is about the file, not about the context: after a cut the harness still knows whether the file is the one the agent last had. (`Seen::forget` goes; the ledger's cut line still ends what a `saw:` rule counts) |
| A resume | The record is in memory and is gone. Every file the journal shows the agent read, edited or was told changed has a **lost** view, which is never current: the first edit of it is refused and names the read. A file the agent never touched has none, as before the crash |

**A view is for a splice and for nothing else.** A view is asked for by
one kernel, `apply_all`, and that kernel splices: the only bytes it removes
are the ones its call names, at the one place where they stand
(`removed_is_named`, `complement_unchanged_all`). Whatever another program
wrote into the file is still there after the edit, byte for byte, unless
the call itself named it. That is why a view renewed by the word of a
command, even one that was not contained, is enough for an `edit`.

It would not be enough for a write that replaces a file whole: that would
discard bytes the model never named. No such write exists, and the
amendment holds that by construction:

- `current` has one caller, `apply_all` (in `laws/laws.toml` it is a helper
  proved inside `apply_all_implements`, as `fresh` is today);
- `create` takes no view and answers `Exists` for a path that holds a file
  (`create_needs_absent`);
- the tools of kind write are `edit` and `adopt`, and `adopt` applies a
  commit under its own kernel (`native::fleet::adopt`) and takes no view. A
  test lists them and fails when a third is added.

A kernel that replaces a file whole, if one is ever wanted, is owed a view
made by a `read` of the whole file at the same digest and generation. A
view that a command, an edit or a partial read made is none for it, and
the record of views would then have to say how each was made. It does not
today, because nothing asks.

### The questions of the issue

| Question | Answer |
|---|---|
| The session's own formatter | Its result names the files it changed, and that renews the view of the agent that ran it. No refusal and no read |
| Another writer | Refused, whatever `before` is (`stale_never_applies`): `refused: PATH changed since you last read or wrote it, and not by a call of yours; nothing was changed; next: read PATH`. The read renews the view and the same edit then applies. After a resume the first words are `this session was closed since you last read or wrote PATH` |
| `SecondRead`, `SharedSeen` | Both stay, restated. `SecondRead`: the place found in the bytes read first is replaced in the bytes found at the second check; it violates `NamedOnly`. `SharedSeen`: one record of views for the session, so a sibling's read renews mine; it violates `ViewTrue` |
| A child in its parent's tree | Each agent has its own views. The other's write is another writer's: refused once, then read |
| `saw:file.read:PATH` | Never met by an edit. Nothing in this amendment credits anything: an edit writes its `file.write` line as today, and a `file.read` line is written by `read` alone |
| A `run` that prints a file | Credits nothing, as before. For an edit it no longer has to: the edit applies. For a rule the answer is the old one: the harness does not know what a command's output is (a part, another file, a filter's choice), and `unknown_never_saw`. It gives no view either |
| A new file | Unchanged: `create` never writes over a file, and owes no read |

### What an edit proves about what the model saw

1. **Named.** Every byte it removed was written by the model in the call
   and stood at the one place where it occurred in the file.
2. **Nothing else.** Every other byte is as it was.
3. **The view.** If the agent had read the file, written it or been told
   by its own command that it changed, the file was the one it last had.
4. **Shown.** The result shows the lines removed and added and the digest
   before and after, and the digest before is the one the bytes were
   computed from and checked against before the rename.

It no longer proves that a `read` of this agent returned the place. That
is why an edit is no evidence of a read, for any rule.

### Proof obligations

**Kernel**, `crates/writfold-core/src/native/splice.rs` and
`splice/batch.rs`, proved in `proofs/Calculus/Splice.lean`:

```text
current(view: Option<digest>, view_generation, now, generation) -> Option<Balk>     was `fresh`
apply_all(text, edits, view, view_generation, now, generation) -> Applied(bytes) | Refused(Balk, index)
Balk: Stale | Empty | Size | Absent | Ambiguous | Nothing
```

A lost view is the empty digest, which the kernel already never takes for
current.

| Statement | Change |
|---|---|
| `fresh` → `current` | Restated: no view is no refusal. It was `Unread` |
| `view_is_current` | New, and it names what only the definition said: an edit that applied for an agent with a view was of that view's digest and generation |
| `stale_never_applies`, `lost_never_applies` | New: a view of other bytes, of an earlier generation, or lost, is refused before any replacement is looked at |
| `no_view_as_current` | New, and the amendment in one line: an agent with no view is answered exactly as one whose view is current |
| `removed_is_named` | New: what one replacement proves, read or not |
| `empty_batch_refused` | New name for what the definition said |
| `all_or_nothing`, `each_unique_exact`, `complement_unchanged_all`, `order_is_written` | Stand, without the flags |
| `within_read`, `outside_refused`, `all_known`, the flags of which bytes a read returned, `Balk::Unread`, `Balk::Outside` | Removed |
| `create_needs_absent`, `create_exact` | Stand |

Mutants of the draft, twelve, each killed at a named law and a ground
case: a stale view taken for none; the generation not compared; the digest
not compared; a lost view taken for current; the law as it was (no view,
no edit); the first of two occurrences; an empty `before`; `before` kept
in the result; a replacement that did not match skipped; each replacement
applied to the first bytes; an empty batch applied; no size bound.

**Model**, `spec/HarnessEdit.tla`, restated: the file has content, a call
names what it replaces, and the publication is as it was.

| Invariant | Says |
|---|---|
| `NamedOnly` | An edit replaces the one occurrence of what its call named, in the bytes it was computed from, and nothing else. Replaces `SpliceOnSeen` |
| `ViewTrue` | An agent whose context had the file edits only the version it had: across a sibling's write, an outside writer, a cut and a resume. Replaces `OwnRead` |
| `ReplacedWhatItRead`, `NoLostEdit` | Stand, and count more: a version an edit's rename replaced without being computed from it is lost whoever made it, a sibling agent as well as an outside writer |
| `NeverTorn`, `CreateNeverTorn`, `CreateNeverOverwrites` | Stand |

The model now says what keeps a sibling out, as the code has it: one call
runs at a time. The session's driver takes one call from its queue and
waits for it to end before it applies the next event
(`Driver::pump_beside`), for every agent of the session; a child is an
entry in the engine's map and not a thread. The model as it was let two
agents' edits interleave and counted only an outside writer's version as
lost, so it could not see the difference. It also dropped every agent's
record at a rename, where the code leaves the others stale; the restated
model renews the writer's view and no other.

Mutants, each violating the invariant it names: `InPlace`, `NoRecheck`,
`SecondRead`, `FirstOfMany`, `StaleAsNone`, `SharedSeen`,
`ForgetOnResume`, `CutForgets`, `Interleave`, `InPlaceCreate`, `Rename`. Probes:
`WindowLoss` (as before), `NoRead` (an edit applies for an agent that never
read the file: the amendment), `BesideEdit` (below).

**Tested and unproved:** the record of views (renewed, kept, lost as the
table says); that `edit` and `adopt` are the tools of kind write; the digest of a file a command's result names, taken when the
result is written; the refusal's words; the scripted sessions of the
issue's acceptance, both orders of another writer.

### Evidence

Run on the drafts, 26 December 2026, in the project's proof and tools
images, with `sh docs/rfcs/2026-12-18-harness-effect-kernels/check.sh`:
Lean 4.35, core only, `Splice.lean`: 15 theorems, 16 ground cases, 12 of
12 mutants killed. TLC 2.19, four workers, 118 s: one writer, no error
over 27,083 distinct states; two agents, 383,243; an outside writer,
7,872,361; eleven mutants each violate the invariant they name; three
probes reach their states. Nothing of the product was built or run.

### The prices

- **A command that was not contained.** Its result cannot tell its own
  writes from another program's and says so. The view is renewed all the
  same, or the loop of edit, format, edit would pay a read every time in
  exactly the sessions the issue reports. A file that another program
  wrote during such a command is therefore edited without a refusal (probe
  `BesideEdit`), and that program's bytes stay: the edit is a splice (above).
  A contained command has the same limit inside the tree it may write, as
  the amendment on attribution says.
- **No view, no comparison.** An agent that saw a file only through a
  command has no view, and a change by another writer before its first
  edit is not refused. The licence read it used to pay showed it the lines
  that `before` already holds, and nothing of the rest.
- **After a resume**, one read for each file touched before and edited
  again, changed or not. A digest in the journal's line of a read would
  let a resume restore the view itself; that is not in this amendment.
- **The window** between the second check and the rename is as it was.

### Steps

One change, [#1584](https://github.com/writfold-dev/writfold/issues/1584),
in the proof run of v0.6.0-dev.91.8: the kernel and `proofs/Calculus/Splice.lean`
with the mutants; `spec/HarnessEdit.tla` with its configurations; the
record of views; the refusal; the tests.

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
- 2026-12-26: amended: an edit needs no read first (#1584). A `before`
  that occurs once is its own licence; what stays of the read rule is the
  view, per agent, and a file another writer changed since it is refused.
  Accepted under the maintainers' standing approval; the draft laws and
  model were checked as the amendment says.
- 2026-12-26, decided on review: a command that was not contained renews
  the view, for an edit only. A view is for a splice and for nothing else,
  by construction; a write that replaces a file whole would be owed a read.
  The model says that one call runs at a time, and counts a sibling's
  version as lost like any other.
