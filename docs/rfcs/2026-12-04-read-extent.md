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
[session ledger](2026-11-27-session-ledger.md) under law U of
[referents, remainders and sites](2026-11-27-referents-remainders-sites.md).

## Summary

A guard rule may require `saw:file.read.whole:<glob>`: the harness reported
a read that returned every line of a matching file, and the file still has
the bytes it had then. Whether a read was whole is decided from the line
counts the harness reports with the result of the call, in a proved kernel.
A read whose extent the harness does not report is never whole.

`saw:file.read:<glob>` keeps its meaning: a reported read of any range. The
guides say so (#372). Nothing maps a shell command to a read, and nothing is
decided from the arguments of a read.

## Motivation

The field case: a rule required a session to read its guideline files before
editing code. The session met the rule, then searched the one-line rule
headings out of those files. The text under each heading never entered its
context.

`saw:file.read:` would have been met the same way:

- the built-in binding maps `Read` to its `file_path` and reads no other
  field (`crates/writfold-kb/src/guard/binding.rs:91`);
- a read's ledger line holds the kind, the tool, the path and the SHA-256
  of the whole file as it is on disk when the line is written
  (`guard/ledger.rs:66-86`), not of what the call returned;
- the witness is a path match and that digest (`guard/witness.rs:46-49`,
  `:72-85`).

So three lines of a file meet "the harness reported a read of this file, at
these bytes". The requirement's row and "A read is about bytes" in
[hooks](../guide/hooks.md) do not say that, and the limits table in
[assurance](../guide/assurance.md#limits) offers "a harness-reported read of
these bytes". The word says more than its referent. That is the reason to
build this, more than the wish for a stricter rule: guard rules stay
guards.

The report's second claim is also true: `cat FILE` through the shell tool is
a `shell` event (`binding.rs:86`), like `grep PATTERN FILE`.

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

## Proof obligations

- **Kernels**, in `crates/writfold-core/src/guard/require.rs`:
  - `extent(lines: Option<Lines>) -> Extent`, with `Lines { first: u64,
    returned: u64, total: u64 }` and `Extent::{Whole, Part, Untold}`.
    `None` is `Untold`. `Some(l)` is `Whole` when `l.returned == l.total`
    and (`l.total == 0` or `l.first == 1`), else `Part`.
  - `read_current(same_bytes: bool, extent: Extent, whole_asked: bool) ->
    bool`: `same_bytes` when `whole_asked` is false; `same_bytes` and
    `extent == Whole` when it is true. This is the `current` that
    `saw_fact` is handed for a read.
- **Theorems**, in `proofs/Writfold/Guard.lean`:
  - `extent_spec`: the table above, for every input.
  - `whole_needs_counts`: `extent none ≠ Whole`.
  - `whole_iff_all_lines`: `extent (some l) = Whole` exactly when every
    line of the file was returned from its first.
  - `read_current_plain_unchanged`: with `whole_asked = false` the result
    is `same_bytes`, so every rule written today decides as it does today.
  - `whole_asked_needs_whole`: with `whole_asked = true`, a `Part` or
    `Untold` read is never current.
- **Law and link:** `extent` implements `Calculus.whole` over the file's
  lines (remainder `total - returned`), linked by `extent_implements`
  under `Calculus.whole_iff_no_remainder`; a read with no counts is not an
  accounted universe, so the word is not said of it
  (`Calculus.remainder_never_whole`). `read_current` is a conjunction
  handed to `saw_fact` and is declared out with that reason. `saw_fact`,
  its link to `Calculus.search` and its theorems are unchanged: a whole
  read is one more witness to find.
- **Mutants:** `untold-reads-whole` (breaks `whole_needs_counts`);
  `part-reads-whole` (`returned < total` gives `Whole`; breaks
  `whole_iff_all_lines`); `offset-reads-whole` (ignores `first`; breaks
  `whole_iff_all_lines`); `whole-ask-ignored` (`read_current` drops the
  extent; breaks `whole_asked_needs_whole`).
- **Tested and unproved:** reading the three fields through the binding
  (dotted names, a field that is absent or not a whole number), the
  ledger line, `guard record --lines`, glob matching and every refusal's
  text. In `crates/writfold-kb/tests/ledger_kinds.rs`, one test per row of
  the table.
- **Referent:** "a whole read" is a line of the session's ledger whose
  reporter gave three counts that say every line was returned. It is about
  the report, as every `saw:` word is. The resolver is the binding's
  `file_read_lines`, never a tool name.
- **Universe:** the lines of the file, as the harness counted them. The
  remainder is printed in the refusal (`lines 1 to 40 of 411`). A row in
  the [claims register](../guide/assurance.md#claims-register).
- **Site:** the guard, at the rule that requires it. An event it cannot
  decide (no counts mapped, a partial ledger, no session) is `unknown`,
  and the rule takes its action, as for every `saw:` requirement.
- **Model:** `spec/SessionLedger.tla` is unchanged. The append is still one
  write of one line.

## Design

1. `Binding` gains the name of the result field and, per read tool, three
   field paths. `Binding::read` puts the three numbers on the event when
   all three are present.
2. `ledger::line` writes `lines` for a read that has them.
3. `ledger::Line` reads the key back; `witness::find` hands
   `read_current` the digest comparison, `extent` of the line's counts and
   whether the requirement asked for `whole`.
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
  for a read that returned part. The report's own hand-written rule has
  this hole.
- **Mapping whole-file shell readers (`cat`, `sed` without `-n`) to
  `file.read`.** Declined. It is the limit "know what an arbitrary program
  does": a pipe or a redirection, an alias, and the harness's own cut of
  long shell output all change what reached the model. The route that
  exists is the reporter's own statement: a team's hook that takes an
  unpiped `cat` for a read calls `writfold kb guard record --kind
  file.read --path FILE --session ID`, and the line says who reported it
  (`guard/record.rs:46`). #372 documents it.
- **Adding parts up** (two reads that together cover the file). Not in
  this slice: it is an interval union to prove, for files that should be
  split instead. See the unresolved question.
- **Comparing the returned text with the file.** Declined: the ledger
  holds no tool output, and a harness may number or reflow what it
  returns.
- **Doing nothing but the guide correction.** #372 does that first. It
  leaves the field case with no rule to write.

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

1. **Capture.** Record the `PostToolUse` input of a ranged read, a whole
   read, a read past the cap and a read of an image, with the pinned Claude
   Code, and note the fields in `hooks.md` beside the other harness
   re-checks. If the hook carries no counts, the built-in binding maps
   none, the requirement is `unknown` under Claude Code, and this RFC stops
   at step 2 until a harness reports them. (v0.6.0-dev.71)
2. **Kernels, theorems, link and mutants**, recorded by the claims run. No
   caller changes. (v0.6.0-dev.71, after the Release speed milestone)
3. **Wiring:** the binding, the ledger key, the requirement word, `guard
   record --lines`, the guides and the claims-register row.
   (v0.6.0-dev.71)

## Unresolved questions

1. **Owner:** should reads that together cover a file meet `whole`?
   *Default: no; one call, and the refusal says why.*
2. **Owner:** the mission (12 November 2026) puts enforcement points at
   gates, not harness hooks, and the session ledger was accepted as
   guarded-tier, opt-in, local state. This stays inside that: one more
   word about what a harness reported. *Default: proceed.*

## Decision log

- 2026-12-04: drafted from ask 1 of #370 after checking the binding, the
  ledger line and the witness on `main`. The range-argument field and the
  shell-reader mapping are declined, with the reasons under Alternatives.
  Accepted under the owner's standing acceptance; not yet reviewed by the
  owner.
