---
rfc: "2026-12-04-read-extent"
title: "What a reported read covers: `saw:file.read.whole` from the line counts a harness reports"
status: accepted
implementation: not-started
authors:
  - tknawara
created: 2026-12-04
updated: 2026-12-04
issue: "https://github.com/writfold-dev/writfold/issues/371"
milestone: "v0.6.0-dev.71"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: What a reported read covers

Ask 1 of the feedback of 4 December 2026
([#370](https://github.com/writfold-dev/writfold/issues/370)), a user
report from a gated agent setup on v0.6.0-dev.65. It extends the
[session ledger](2026-11-27-session-ledger.md) under laws S and U of
[referents, remainders and sites](2026-11-27-referents-remainders-sites.md).
The law comes first, then the kernels, then the wiring.

## Summary

The calculus gains a statement of what a remembered read is a witness of:
the subject at the bytes the line recorded, and, only when the requirement
asks for it, an account of the subject's lines with nothing left over. Two
kernels implement it, and the comparison of a read's digests moves into
them from the caller.

A guard rule may then require `saw:file.read.whole:<glob>`: the harness
reported a read that returned every line of a matching file, and the file
still has the bytes the line recorded. A read whose extent the harness does
not report is never whole.

`saw:file.read:<glob>` keeps its meaning, which becomes a stated law: a
reported read of any extent. Nothing maps a shell command to a read, and
nothing is decided from the arguments of a read.

## Why the proofs missed it

The field case: a rule required a session to read its guideline files
before editing code. The session met the rule, then searched the one-line
rule headings out of those files. The text under each heading never entered
its context. `saw:file.read:` is met the same way.

1. **The meaning is not stated.** `Calculus.Event` has a kind, a subject,
   a session, an actor and an issuer (`proofs/Calculus/Site.lean:16-21`).
   It has no field for what the event covered of its subject, and none for
   the bytes it was about. No law says what "a read of F" is a read of.
   Citations state both: a token names its lines (`L`) and carries a
   digest of them (`span`; [KB layout](../guide/kb-layout.md)). A read
   event states neither.
2. **What is proved is proved about a boolean.**
   `guard.require.saw_fact(ledger, current)` is linked to `Calculus.search`
   (`saw_fact_implements`), and `stale_never_meets` says `current = false`
   is never met. Both are true. `current` is a hypothesis of the link: the
   caller computes it.
3. **The decision is outside the kernel.** `witness::find`
   (`crates/writfold-kb/src/guard/witness.rs:72-85`) decides that a read is
   current when the file's digest now equals the line's, and that a file
   which cannot be read now is not current. `witness::judged` (`:56-69`)
   decides which lines count: since the last cut, by this actor.
   `witness::names` (`:38-53`) decides what a pattern names. The decision-site
   inventory classes this row as a linked kernel
   ([W1](../writfold/decision-sites.md#guard-input)); by its own rule it is
   a site that composes a decision. Gates have the same comparison inside
   kernels (`gate.about`, `gate.same_record`, with
   `Calculus.record_unread_never_current`); the ledger does not.
4. **The specification asked for this.** The session-ledger RFC defines the
   digest as "the SHA-256 of a read file's bytes when the event was
   recorded" and the requirement as "a read of a file the glob matches,
   whose bytes are the file's present bytes". The code does that
   (`guard/ledger.rs:79-81`). The RFC's referent never asked how much of
   the file the call returned, and the digest is taken by the hook after
   the call, of the file on disk. So the mismatch between "A read is about
   bytes" in [hooks](../guide/hooks.md) and what a read returned is a
   **specification gap**, repeated by the guide. #372 corrects the guide's
   sentence; this RFC closes the specification.

Had the law below existed, the plain word would have carried a law saying
"of any extent" in [laws.md](../writfold/laws.md), and a rule that needed
the whole file would have had no word to use, which is a visible refusal
at `kb lint`, not a quiet pass at the guard.

## The law (calculus first)

New, in `proofs/Calculus/Site.lean`, each with a doc comment. Sketches;
the names are fixed here and the proofs are by cases.

```lean
/-- What a reporter said a read returned of its subject: an account of the
subject's lines (`judged` returned, `remainder` not returned), or no
account at all. -/
abbrev Coverage := Option (List Member)

/-- Law U at an event: a read covered its subject only over an account
with nothing left over. With no account it is not told. -/
def covered : Coverage → Tri
  | none => .unknown
  | some ms => if whole ms then .yes else .no

/-- A read covered its subject exactly when its reporter accounted for
every line. -/
theorem covered_yes_iff (c : Coverage) :
    covered c = .yes ↔ ∃ ms, c = some ms ∧ Member.remainder ∉ ms

/-- A read with no account of its extent is never whole. -/
theorem unaccounted_never_covered : covered none ≠ .yes

/-- A read that left a line out is not whole, whatever else it returned. -/
theorem part_never_covered {ms : List Member} (h : Member.remainder ∈ ms) :
    covered (some ms) = .no

/-- What a remembered read is a witness of. `same`: the subject has now
the bytes the line recorded (`unknown` when either could not be read). A
requirement that does not ask for the whole says nothing of the extent. -/
def witnessed (asksWhole : Bool) (same : Tri) (c : Coverage) : Tri :=
  if asksWhole then Tri.and same (covered c) else same

/-- Law S: the plain word is met by a read of any extent. -/
theorem plain_read_any_extent (same : Tri) (c : Coverage) :
    witnessed false same c = same

/-- A whole read needs the same bytes and an account with nothing left. -/
theorem whole_read_needs_account (same : Tri) (c : Coverage) :
    witnessed true same c = .yes ↔ same = .yes ∧ covered c = .yes

/-- A subject that could not be read, then or now, is never witnessed. -/
theorem unread_never_witnessed (w : Bool) (c : Coverage) :
    witnessed w .unknown c ≠ .yes

/-- Asking for the whole only withholds. -/
theorem asking_whole_only_withholds (same : Tri) (c : Coverage) :
    witnessed true same c = .yes → witnessed false same c = .yes
```

`plain_read_any_extent` is the law that was missing: it states what
`saw:file.read:` has meant since v0.6.0-dev.36. `Event.cls` is unchanged:
a remembered read is of the reported class, and `reported_never_met` still
keeps it out of every gate.

## Proof obligations

- **Kernels**, in `crates/writfold-core/src/guard/require.rs`:
  - `coverage(lines: Option<Lines>) -> Coverage`, with `Lines { first:
    u64, returned: u64, total: u64 }` and `Coverage::{Whole, Part,
    Untold}`. `None` is `Untold`. `Some(l)` is `Whole` when `l.returned ==
    l.total` and (`l.total == 0` or `l.first == 1`), else `Part`.
  - `read_witness(recorded: &[u8], present: &[u8], coverage: Coverage,
    whole_asked: bool) -> bool`. The two digests are compared with
    `bytes::same`; an empty one (a file that could not be read when the
    line was written, or cannot be read now) is never the same. With
    `whole_asked` the coverage must be `Whole`. This replaces the
    comparison in `witness::find`.
- **Theorems**, in `proofs/Writfold/Guard.lean`:
  - `coverage_spec`: the table, for every input.
  - `untold_never_whole`: `coverage none ≠ Whole`.
  - `whole_iff_all_lines`: `coverage (some l) = Whole` exactly when every
    line was returned from the first.
  - `read_witness_spec`: the result, for every input.
  - `read_unread_never_current`: an empty `recorded` or `present` gives
    `false`. The mirror of `Calculus.record_unread_never_current`.
  - `read_witness_plain_unchanged`: with `whole_asked = false` the result
    is the digest comparison alone, so every rule written today decides as
    it does today.
  - `whole_asked_needs_whole`: with `whole_asked = true`, a `Part` or
    `Untold` read is never a witness.
- **Links**, in `laws/laws.toml`:
  - `guard.require.coverage` implements `Calculus.covered`
    (`coverage_implements`, with the account `Member.counts returned 0
    (total - returned)`), under `covered_yes_iff`,
    `unaccounted_never_covered`, `part_never_covered` and
    `Calculus.whole_iff_no_remainder`.
  - `guard.require.read_witness` implements `Calculus.witnessed`
    (`read_witness_implements`), under `plain_read_any_extent`,
    `whole_read_needs_account`, `unread_never_witnessed`.
  - `guard.require.saw_fact` keeps its link to `Calculus.search`. Its
    `current` is now the output of a linked kernel for a read.
- **Mutants:** `untold-reads-whole` (breaks `untold_never_whole`);
  `part-reads-whole` and `offset-reads-whole` (break
  `whole_iff_all_lines`); `whole-ask-ignored` (breaks
  `whole_asked_needs_whole`); `unread-is-current` (two empty digests
  compare equal; breaks `read_unread_never_current`).
- **Tested and unproved, and said so:** which lines are judged (since the
  last cut, by this actor) stays in `witness::judged`, tested and modelled
  in `spec/SessionLedger.tla`; what a pattern names stays in
  `witness::names`. Also tested: reading the three counts through the
  binding, the ledger line, `guard record --lines`, glob matching and
  every refusal's text. In `crates/writfold-kb/tests/ledger_kinds.rs`, one
  test per row of the table below.
- **Referent:** "a whole read" is a line of the session's ledger whose
  reporter gave three counts that say every line was returned, and whose
  digest equals the file's now. The digest is of the file on disk when the
  line was written, after the call. It is about the report, as every
  `saw:` word is. The resolver is the binding's `file_read_lines`, never a
  tool name.
- **Universe:** the lines of the file, as the harness counted them. The
  remainder is printed in the refusal (`lines 1 to 40 of 411`). A row in
  the [claims register](../guide/assurance.md#claims-register).
- **Site:** the guard, at the rule that requires it. An event it cannot
  decide (no counts mapped, a partial ledger, no session) is `unknown`,
  and the rule takes its action, as for every `saw:` requirement.
- **Model:** `spec/SessionLedger.tla` is unchanged. The append is still one
  write of one line.

## Behaviour

```toml
# .writfold/guards/guidelines-first.toml
schema = "writfold-guard-rule/1"
id = "guidelines-first"
event = "pre-tool-use"
tools = ["Edit", "Write"]
paths = ["**/*.rs"]
require = ["saw:file.read.whole:docs/guidelines/rust.md"]
action = "deny"
```

| The ledger holds, since the last cut and by this actor | The requirement |
|---|---|
| a read of the file that returned lines 1 to 411 of 411, and the file is unchanged | met |
| the same, and the file has changed since | unmet: `the harness reported a whole read of docs/guidelines/rust.md …, but the file has changed since; next: read …` |
| only reads that returned some of its lines | unmet: `the harness reported a read of docs/guidelines/rust.md by main since the context was last cut, lines 1 to 40 of 411, not the whole file; next: read docs/guidelines/rust.md through the harness's read tool without a range` |
| only reads whose line carries no counts (an image, a line written by `guard record` without them) | unmet: `the harness reported a read of … without saying how much it returned` |
| no read of the file | unmet, as `saw:file.read:` says it today |
| anything, over a ledger that is partial | a whole read found: met; none found: `unknown` (`cannot tell …: the session ledger is partial`) |
| anything, from a binding that maps no line counts | `unknown`: `cannot tell whether the harness reported a whole read of …: it does not report how much of a file a read returned` |

`saw_since`, `saw_by` and the cut apply as for every `saw:` requirement.
`kb lint` and the `require` refusal list the new word.

**The binding.** A binding says where its harness puts the result of a call
and which three fields of a read's result are the first line returned, the
number of lines returned and the number of lines in the file:

```toml
output = "tool_response"                                    # default
file_read_lines = ["view: file.startLine file.numLines file.totalLines"]
```

The built-in Claude Code binding gains the same for `Read`, once the hook's
input is captured (Rollout, step 1). A binding without `file_read_lines`
reports no extent.

**The ledger line** of a read gains `"lines": {"first": 1, "returned": 411,
"total": 411}` when the event carries all three as whole numbers, and no
key otherwise. Nothing else about the line changes; file contents and tool
output are still never written.

**`guard record`** takes `--lines FIRST,RETURNED,TOTAL` with `--kind
file.read`, so a harness or a wrapper that vouches for a read can state its
extent. The line names the reporter in `via`, as today.

**What an existing setup can notice:** nothing, unless a rule uses the new
word. A ledger written by an earlier release reads as before; its reads
carry no counts.

## Design

1. `Binding` gains the name of the result field and, per read tool, three
   field paths. `Binding::read` puts the three numbers on the event when
   all three are present.
2. `ledger::line` writes `lines` for a read that has them.
3. `ledger::Line` reads the key back. `witness::find` hands
   `read_witness` the line's digest, the file's digest now, `coverage` of
   the line's counts and whether the requirement asked for `whole`. It no
   longer compares digests itself.
4. The requirement parser takes `saw:file.read.whole:<glob>`. The kind of
   the event it looks for is still `file.read`.
5. A binding with no `file_read_lines` makes the requirement `unknown`
   through `Ledger::Unreported`, the route a kind missing from `reports`
   takes today.

## What this does not give

- **Not that anything was read or understood.** The limit in
  [assurance](../guide/assurance.md#limits) stands. Where text must be in a
  worker's context, hand it over in the invocation package (`agent
  prepare`), which is first hand; a read requirement is the weaker tool.
- **Lines, not characters.** A harness may cut a long line and report the
  line as returned. The claim is "every line", and the guide says so.
- **One call.** A file longer than the harness returns in one call cannot
  meet `whole`. The refusal names both numbers. Guidelines meant to be read
  whole should fit in one read.
- **The bytes the call returned.** The digest is still the file's on disk
  when the hook wrote the line. A file that changed between the call and
  the hook is recorded at its later bytes. See the first unresolved
  question.
- **Bytes behind other events.** A skill load, a spawn and a tool call are
  matched by name and bind no bytes (`witness.rs:51`, `:75-77`): a skill
  edited after it was loaded still reads as loaded. That is a sibling of
  this gap, listed in #370 and not changed here.

## Compatibility and reversibility

The ledger is local and per session, and is never committed. The key is
optional, so an older binary ignores it and a newer one reads an older
ledger as reads without counts. An older binary refuses a rule that uses
the new word, at the rule's line. Reverting removes the word and the key;
no tracked file holds either.

## Alternatives

- **A binding field for the range arguments (`offset`, `limit`), as the
  report proposed.** Declined. The absence of a range is not a whole read:
  a read tool has its own cap (Claude Code returns at most 2,000 lines of a
  longer file when no range is given), so "no range" would print `whole`
  for a read that returned part. Under the law it is an account with a
  remainder. The report's own hand-written rule has this hole.
- **Mapping whole-file shell readers (`cat`, `sed` without `-n`) to
  `file.read`.** Declined. It is the limit "know what an arbitrary program
  does": a pipe or a redirection, an alias, and the harness's own cut of
  long shell output all change what reached the model. Nothing passes
  quietly here: a `cat` is a `shell` event, a read requirement stays unmet
  and its refusal names the read tool. The route that exists is the
  reporter's own statement: a team's hook that takes an unpiped `cat` for
  a read calls `writfold kb guard record --kind file.read --path FILE
  --session ID`, and the line says who reported it (`guard/record.rs:46`).
  #372 documents it.
- **Adding parts up** (two reads that together cover the file). Not in
  this slice. Under the law it is the union of two accounts, which
  `Calculus.whole_append` does not give (it concatenates); it needs its own
  theorem, for files that should be split instead.
- **Comparing the returned text with the file.** Declined: the ledger
  holds no tool output, and a harness may number or reflow what it
  returns.
- **Doing nothing but the guide correction.** #372 does that first. It
  leaves the field case with no rule to write, and the meaning of the plain
  word unstated in the calculus.

## Evidence and tests

- The transcript of a Claude Code 2.1.336 session on 4 December 2026 holds,
  for a text `Read`, a result with `file.filePath`, `file.content`,
  `file.numLines`, `file.startLine` and `file.totalLines`. Whether the
  `PostToolUse` hook's `tool_response` has the same shape is not yet
  captured.
- Tests: `ledger_kinds.rs` (above); `guard_record` for `--lines`; the
  binding's checks in `kb lint` (a `file_read_lines` entry that is not
  `tool: first returned total`).
- Gates: proofs (drift, `lake build`, axiom audit, mutants), then quality
  and unit.

## Rollout

1. **The law.** `Coverage`, `covered`, `witnessed` and their theorems in
   `proofs/Calculus/Site.lean`; `laws.md` regenerated. Plain Lean; no
   kernel and no caller changes. (v0.6.0-dev.71)
2. **Capture.** Record the `PostToolUse` input of a ranged read, a whole
   read, a read past the cap and a read of an image, with the pinned Claude
   Code, and note the fields in `hooks.md` beside the other harness
   re-checks. If the hook carries no counts, the built-in binding maps
   none, the requirement is `unknown` under Claude Code, and steps 3 and 4
   still land: the digest comparison moves into the kernel either way.
   (v0.6.0-dev.71)
3. **Kernels, theorems, links and mutants**, recorded by the claims run.
   `witness::find` calls `read_witness`; every guard golden is
   byte-identical. (v0.6.0-dev.71, after the Release speed milestone)
4. **Wiring:** the binding, the ledger key, the requirement word, `guard
   record --lines`, the guides and the claims-register row.
   (v0.6.0-dev.71)

## Unresolved questions

1. **Owner:** should `Whole` also need the harness's `total` to equal the
   line count of the bytes the line's digest is of? It would tie the
   extent to the digested bytes and turn a file changed between the call
   and the hook into `Untold`. It needs one line-counting rule shared with
   the harness. *Default: decide at the capture step; without it the limit
   above stands and is stated.*
2. **Owner:** should reads that together cover a file meet `whole`?
   *Default: no; one call, and the refusal says why.*
3. **Owner:** the mission (12 November 2026) puts enforcement points at
   gates, not harness hooks, and the session ledger was accepted as
   guarded-tier, opt-in, local state. This stays inside that: one more
   word about what a harness reported. *Default: proceed.*

## Decision log

- 2026-12-04: drafted from ask 1 of #370 after checking the binding, the
  ledger line and the witness on `main`. The range-argument field and the
  shell-reader mapping are declined, with the reasons under Alternatives.
  Accepted under the owner's standing acceptance; not yet reviewed by the
  owner.
- 2026-12-04: amended the same day, proofs first (owner request). Added
  "Why the proofs missed it" and the law (`Calculus.covered`,
  `Calculus.witnessed`, `plain_read_any_extent`) ahead of the kernels. The
  kernel `read_current` became `read_witness`, which takes the two digests,
  so the comparison `witness::find` makes today is proved
  (`read_unread_never_current`). `extent` became `coverage` and links to
  `Calculus.covered`. Nothing is implemented yet.
