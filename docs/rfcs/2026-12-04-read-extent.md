---
rfc: "2026-12-04-read-extent"
title: "What a reported read covers: `saw:file.read.whole` from the line counts a harness reports"
status: accepted
implementation: in-progress
authors:
  - tknawara
created: 2026-12-04
updated: 2026-12-04
issue: "https://github.com/writfold-dev/writfold/issues/371"
milestone: "v0.6.0-dev.70"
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
reported reads that, taken in order, returned every line of a matching
file, and the file still has the bytes their lines recorded. One read that
returned every line is the chain of one. A read whose extent the harness
does not report is never whole. Under a binding that reports no extent the
requirement cannot be told: the rule takes its action on every call it
guards, and `kb lint` says so before the rule is enforced
([below](#when-the-harness-reports-no-extent)).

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

Reads in order (added on 4 December, second amendment). A file longer than
one call returns is covered by a chain of reads: each starts at or before
the line after the last one reached.

```lean
/-- The lines one reported read returned: `returned` of them, from line
`first`. -/
structure Span where
  first : Nat
  returned : Nat

/-- How far reads taken in order reach from line 1. A read extends the
reach only when it starts at or before the line after it; a read that
starts later leaves a gap and adds nothing. -/
def reach (ss : List Span) : Nat :=
  ss.foldl (fun r s =>
    if 1 ≤ s.first ∧ s.first ≤ r + 1 then max r (s.first + s.returned - 1) else r) 0

/-- The account reads in order give of a subject of `total` lines. -/
def chained (total : Nat) (ss : List Span) : List Member :=
  Member.counts (min (reach ss) total) 0 (total - reach ss)

/-- Soundness: every line the chain reaches was returned by one of its
reads. It holds for the reads in any order. -/
theorem reach_is_returned (ss : List Span) (n : Nat) (h1 : 1 ≤ n) (hn : n ≤ reach ss) :
    ∃ s ∈ ss, s.first ≤ n ∧ n < s.first + s.returned

/-- Reads in order are whole exactly when they reach the last line. -/
theorem chained_whole_iff (total : Nat) (ss : List Span) :
    whole (chained total ss) = true ↔ total ≤ reach ss

/-- A read that starts past the line after the reach adds nothing. -/
theorem gap_adds_nothing (ss : List Span) (s : Span) (h : reach ss + 1 < s.first) :
    reach (ss ++ [s]) = reach ss

/-- Leaving a read out never reaches further: a gatherer that drops a
line of the ledger can only withhold. -/
theorem reach_sublist (ss ts : List Span) (h : ss.Sublist ts) : reach ss ≤ reach ts

/-- One read is the chain of one: the rule of the first slice. -/
theorem chained_one (total : Nat) (s : Span) (h : s.returned ≤ total) :
    whole (chained total [s]) = true ↔ total = 0 ∨ (s.first = 1 ∧ s.returned = total)
```

`covered` is unchanged: its account is now `chained total ss` over the
reads that carry counts, and `none` when no read does.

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
  - `chain(reads: &[Lines]) -> Coverage` (second amendment): `Untold` for
    no read; `Part` when the reads disagree on `total`; else `Whole` when
    the reach of the reads, taken in the order given, is at least `total`,
    and `Part` otherwise. `chain(&[l])` is `coverage(Some(l))`. One loop
    over the slice, as `delivery::outbound::outbound` is.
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
  - `chain_spec`: `Whole` exactly when the reads agree on `total` and
    reach it. `chain_sound`: under `Whole`, every line from 1 to `total`
    is within some read's span. `chain_one_is_coverage`. `chain_gap`: a
    read that starts past the line after the reach leaves the result as it
    was.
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
  - `guard.require.chain` implements `Calculus.covered` over
    `Calculus.chained` (`chain_implements`), under `reach_is_returned`,
    `chained_whole_iff`, `gap_adds_nothing` and `reach_sublist`.
  - `guard.require.read_witness` implements `Calculus.witnessed`
    (`read_witness_implements`), under `plain_read_any_extent`,
    `whole_read_needs_account`, `unread_never_witnessed`.
  - `guard.require.saw_fact` keeps its link to `Calculus.search`. Its
    `current` is now the output of a linked kernel for a read.
- **Mutants:** `untold-reads-whole` (breaks `untold_never_whole`);
  `part-reads-whole` and `offset-reads-whole` (break
  `whole_iff_all_lines`); `whole-ask-ignored` (breaks
  `whole_asked_needs_whole`); `chain-skips-gap` (a read past a gap
  extends the reach; breaks `chain_sound`); `chain-ignores-total` (reads
  that disagree on the file's length are whole; breaks `chain_spec`); `unread-is-current` (two empty digests
  compare equal; breaks `read_unread_never_current`).
- **Tested and unproved, and said so:** which lines are judged (since the
  last cut, by this actor) stays in `witness::judged`, tested and modelled
  in `spec/SessionLedger.tla`; what a pattern names stays in
  `witness::names`. Also tested: reading the three counts through the
  binding, the ledger line, `guard record --lines`, glob matching and
  every refusal's text. In `crates/writfold-kb/tests/ledger_kinds.rs`, one
  test per row of the table below.
- **Referent:** "a whole read" is one or more lines of the session's
  ledger, in the ledger's order, whose reporters gave counts that together
  reach the file's last line, each with a digest equal to the file's now. The digest is of the file on disk when the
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
| reads of the unchanged file that returned lines 1 to 2000 and then 2001 to 2411 of 2411 (or 1 to 2000 and 1500 to 2411) | met: in order, they reach the last line |
| only reads that leave a line out (1 to 40 of 411; or 1 to 2000 and 2100 to 2411 of 2411) | unmet: `the harness reported reads of docs/guidelines/rust.md by main since the context was last cut that reach line 40 of 411, not the whole file; next: read docs/guidelines/rust.md through the harness's read tool from line 41` |
| reads that cover the file out of order (2001 to 2411, then 1 to 2000) | unmet, with the same text and `from line 2001`: a chain is read from the top |
| only reads whose line carries no counts (an image, a line written by `guard record` without them) | unmet: `the harness reported a read of … without saying how much it returned` |
| no read of the file | unmet, as `saw:file.read:` says it today |
| anything, over a ledger that is partial | a whole read found: met; none found: `unknown` (`cannot tell …: the session ledger is partial`) |
| anything, from a binding that maps no line counts | `unknown`: `cannot tell whether the harness reported a whole read of …: it does not report how much of a file a read returned` |

`saw_since`, `saw_by` and the cut apply as for every `saw:` requirement:
a chain is made of this actor's reads since the context was last cut, each
recorded at the bytes the file has now. `kb lint` and the `require`
refusal list the new word.

### When the harness reports no extent

Asked by the second report of 4 December (#391): if Claude Code's
`PostToolUse` input carries no line counts, the requirement is `unknown`;
which way does that land? Decided, before the binding ships:

1. **It is never met, and the rule takes its action.** A read with no
   account is never whole (`unaccounted_never_covered`), and a matched
   rule whose requirement cannot be told takes its action
   (`Tri.unknown_never_admits`, as for every requirement). The action
   falls on the calls the rule guards: with the example above, every
   `Edit` and `Write` of a `.rs` file. It does not fall on reads; no read
   is denied by this word unless a rule names the read tool itself.
2. **It does not degrade.** The word is never read as the plain
   `saw:file.read:`, and the rule is never skipped. Either would be the
   quiet pass this RFC exists to remove.
3. **It is said before it bites.** `kb lint` warns
   (`policy.unmeetable-here`) and `guard status` flags the rule's row when
   a rule requires the whole word and no binding in force maps
   `file_read_lines`: `under the bindings in force no read reports how
   much it returned, so this rule takes its action on every call it
   matches; map file_read_lines, record reads with guard record --lines,
   or soak the rule with mode = "audit"`. It is a warning and not an
   error on purpose: a rule file with an error does not load, and a rule
   that does not load is passed by under an open posture.
4. **The capture decides what is announced.** Rollout step 2 records what
   the pinned Claude Code sends. If the counts are there, the built-in
   binding maps them and the guide lists the word as built for Claude
   Code. If they are not, the built-in binding maps none, the guide and
   `changes.md` say that under Claude Code the word is met only by reads
   a team's own hook vouches for with `guard record --lines`, and the
   website does not mention the word.

So a team that writes the rule on a harness that reports no extent sees
the warning at `kb lint`, sees `would-deny` in `guard status`, and can run
the rule in audit mode until its binding reports.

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
3. `ledger::Line` reads the key back. `witness::find` no longer compares
   digests itself: for each judged line it asks `read_witness` whether the
   line is about the file's bytes now, and for a requirement that asked
   for `whole` it hands `chain` the counts of the lines that are, in the
   ledger's order. A line it leaves out can only withhold
   (`reach_sublist`).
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
- **In order, from the top.** A file longer than the harness returns in
  one call meets `whole` through consecutive reads, each starting no later
  than the line after the last one reached. Reads that cover the file in
  another order do not, and the refusal names the line to read from. The
  reads must be since the last cut: a compaction starts the chain again.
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
- **Adding parts up in any order** (the union of every read's lines).
  Declined for the kernel it needs, an interval union, where the chain is
  one pass. `reach_is_returned` holds in any order, so the chain is sound
  whatever the ledger's order is; it is only not complete, and what it
  misses is refused with the line to read from. The first draft of this
  RFC declined adding parts up altogether ("one call"); the second report
  asked for consecutive reads, and without them a file past the harness's
  cap could never meet the word, which leaves such a rule to be deleted.
- **Comparing the returned text with the file.** Declined: the ledger
  holds no tool output, and a harness may number or reflow what it
  returns.
- **Doing nothing but the guide correction.** #372 does that first. It
  leaves the field case with no rule to write, and the meaning of the plain
  word unstated in the calculus.

## Evidence and tests

- The transcript of a Claude Code 2.1.336 session on 4 December 2026 holds,
  for a text `Read`, a result with `file.filePath`, `file.content`,
  `file.numLines`, `file.startLine` and `file.totalLines`.
- **The capture (rollout step 2), 4 December 2026.** Read from the tool
  results (`toolUseResult`) of the 120 most recent local session transcripts
  of Claude Code 2.1.332 and 2.1.336 (251 `Read` results; running `claude`
  to capture a hook's input was not done): every text read, with or
  without `offset` and `limit`, has `{"type": "text", "file": {"filePath",
  "content", "numLines", "startLine", "totalLines"}}`, and the counts match
  the range (a read with `offset` 115 and `limit` 15 of a 222-line file:
  `startLine` 115, `numLines` 15, `totalLines` 222; a read of a whole
  424-line file: 1, 424, 424). An image read has `{"type": "image",
  "file": {"base64", "type", "originalSize", "dimensions"}}`: no counts. A
  failed read's result is a string. No read past the 2,000-line cap was in
  the sample. The hook's `tool_response` is taken to be this object (it is
  what the hook documentation calls the tool's response); that was not
  observed in a hook's own input. **Branch taken:** the built-in binding
  maps `Read` to `file.startLine`, `file.numLines` and `file.totalLines` of
  `tool_response`, and the guide lists the word as built for Claude Code.
  If a pinned Claude Code's hook input lacked them, every read would be a
  read without counts: the word is unmet with `without saying how much it
  returned`, never met, and the rule takes its action.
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
   still land: the digest comparison moves into the kernel either way, and
   the word is announced as
   [the section above](#when-the-harness-reports-no-extent) says.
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
   *Default, changed on 4 December (second amendment): yes, as a chain in
   ledger order, in the same claims run as the other kernels. One call
   that returns every line is the chain of one.*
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
- 2026-12-04: second amendment, from section 3 of the second report
  (#391). (a) What an unreported extent does is stated under Behaviour:
  never met, the rule's action on every call the rule guards, no
  degrading to the plain word, a `kb lint` warning and a `guard status`
  flag beforehand, and the capture step decides what is announced for
  Claude Code. (b) Consecutive reads count: `Calculus.reach` and
  `Calculus.chained`, the kernel `chain`, its theorems and two mutants.
  Unresolved question 2 changes its default from "one call" to "a chain
  in order". Nothing is implemented yet.
- 2026-12-04: implemented on a branch for v0.6.0-dev.71, law first; the
  claims run on `main` records it. What changed against the text above:
  (a) the kernels are a new module, `writfold_core::extent`, not
  `guard::require`, so no existing translation file and no existing import
  cone moves (`Extracted/WritfoldCore/Guard.lean` is in 521 of 611 cones);
  the law is a new file, `proofs/Calculus/Extent.lean`, for the same reason
  (`Site.lean` is in 510). (b) Two more kernels: `extent::extend`, one step
  of the reach, linked to `Calculus.Span.extend`; `extent::fits`, whether a
  read's counts are of the file the first names and lie in it, declared out
  as the premise of the chain's account. `chain` gives `Part` for a read
  that does not fit (its lines past the file's end, or the file's length
  disagreeing): no account, only withholding. (c) Links:
  `extent_coverage_implements` and `extent_chain_implements` (the latter
  implements `Calculus.reach`, since a link's laws must mention what it
  implements; it also states `Calculus.covered` over the chain's account);
  `read_witness_implements`. (d) Mutants as calibrated: `untold-reads-whole`,
  `part-reads-whole`, `offset-reads-whole`, `whole-ask-ignored`,
  `unread-is-current` (also breaks `whole_asked_needs_whole`), and
  `chain-skips-gap` (breaks `extend_spec`; `chain_sound` follows from it),
  `chain-ignores-total` (breaks `fits_spec`), `chain-one-line-short` and
  `chain-none-whole` (break the chain's loop and spec); 16 core mutants over
  `Extent.lean`. (e) `kb lint`'s `policy.unmeetable-here` and the
  `guard status` flag `unmeetable-here` fire for a binding in
  `.writfold/harness/` that maps no `file_read_lines`; the built-in Claude
  Code binding maps them, so they never fire for it. A whole read found
  stale is refused with the plain word's text (`the harness reported a read
  of … but the file has changed since`). (f) The same file holds the law of
  #387 (a cut shell line: `Calculus.toldCommands`, `lineWitness`,
  `cut_only_withholds`, `cut_witness_is_whole`) and its kernel `extent::told`,
  as what a remembered event covered of its subject.
