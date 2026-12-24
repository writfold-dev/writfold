---
rfc: "2026-12-22-receipts-that-say-what-happened"
title: "Receipts that say what happened: an exit, an edit, a stop, and a call that waits"
status: accepted
implementation: partial
authors: [Claude]
created: 2026-12-22
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/908"
milestone: "v0.6.0-dev.85"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Receipts that say what happened

Accepted under the owner's standing approval. It amends one rule of the
[final-design RFC](2026-12-18-harness-final-design.md) ("Blocks": the
receipt line states coverage first) and the short form of it in
[language.md](../design/language.md).

## Summary

Every result ends in one receipt line, and today its first word is the
coverage. For a command and for an edit the coverage is always `unknown`,
so a passing test run, a failing one, a created file and a stopped `sleep`
all end in the same word, under a green bullet. This RFC says that a
receipt leads with **what happened**, that coverage is stated only where it
means something, that a command which exits non-zero is drawn as failed,
and how a call looks while it waits for the operator.

## Motivation

From a drive of the harness through real tasks on 22 December 2026 (#908,
#906):

```
● Run(python3 -m unittest discover -s tests)        <- green
  ⎿ FAILED (failures=3)
  ⎿ unknown · #11
```

The exit was 1. The outcome's status is `ok` for any command that ran, the
`exit N` row is cut from what is shown, and `unknown` is the coverage of a
command's effects, which reads as "the harness does not know what
happened". The design language says the glyph is red for a failed call;
Claude Code marks a non-zero exit.

## Behaviour

### The receipt line

`⎿ <what happened> · <coverage, where it applies> · <how it was approved> · #N`

| Tool | Receipt | Glyph |
|---|---|---|
| `run`, exit 0 | `exit 0 · #11`; with `write`: `exit 0 · changed 2 files · #11` | green |
| `run`, exit not 0 | `exit 1 · #11` | red |
| `run`, timed out | `timed out after 120 s · changes unknown · #11` | red |
| `run`, stopped | `stopped by you · changes unknown · #37` | red |
| `run` outside the sandbox | `exit 0 · changes not observed · approved once by you · #12` | green |
| `edit` | `edited · L43-L44 · #12` | green |
| `edit`, a new file | `created · 51 lines · #13` | green |
| `edit`, failed | `nothing written · #14`, after the reason | red |
| `read`, `search`, `kb`, `web`, `skill` | as today: `complete`, `partial` or `unknown` first | as today |
| `ask` | `answered by you · #57`; `unanswered: dismissed` | green; dim |

Rules:

- **`unknown` never stands alone.** Where a tool has no coverage to state,
  the word is left out, as any field the harness does not know is. Where
  not knowing matters, the receipt says what is not known: `changes
  unknown`, `changes not observed`.
- **A duration is shown only when the outcome carries one**, after what
  happened (`exit 0 · 3.4 s`). The transcript still has no clock.
- **Red means the call did not do what was asked.** A non-zero exit is red
  on the screen. It is still not a gate result: what a rule or a gate reads
  is unchanged, and the model is told so once in its instructions and not
  at the end of every result (#907).
- **The last rows of a failed command's output stay in sight.** The `exit`
  row itself goes into the receipt and is not a row of the preview.

### Where the fact comes from

The receipt line is a function of what the model was given, so the screen
never says more than the model knew. That rule stays. Today the function
reads the trailer (`# coverage=… source=… record=…`). It gains one input:

- The outcome carries **what happened** as a typed field beside its status
  and its receipt: `Exit(code)`, `TimedOut(seconds)`, `Stopped`, `Edited`,
  `Created(lines)`, `Changed(files)`, `Answered`.
- The tool writes it, the journal holds it with the outcome, and the tool
  states the same fact in one line of the result text the model gets
  (`exit 1`, `created: 51 lines`). The view reads the field and never
  parses the text.
- The trailer's grammar does not change. Core's vocabulary of coverage is
  what it was.

### An edit's rows

An edit shows the minimal change. Lines that are equal at the start and at
the end of `before` and `after` are not shown as a removed and added pair.
The tool computes this for the rows it prints; the splice kernel and what
is written are untouched.

### A call that waits

A call that needs the operator's answer has not been refused. While it
waits, its block is one amber row and nothing else:

```
● Run(curl -sS -o /dev/null -w '%{http_code}\n' https://example.com)
  ⎿ waits for your answer · the network
```

There is no `✗ refused at pre-tool`, no `next:` line and no separate
notice. After the answer:

- approved: the row gives way to the output and the receipt, which says
  how it was approved;
- refused by the operator: `✗ refused by you`, their words when they gave
  any, and `next:` with what the model was told.

A refusal by a rule is drawn as before, in four parts. `next: none named`
is never printed: a refusal with no fix prints its whole sentence, as the
design language already says for a missing part.

### An interrupt

Esc is the operator's act. The notice is `· interrupted`, and the stopped
call's receipt is `stopped by you · changes unknown`. `the model's
response failed: …` is kept for a failure of the provider.

### What an existing setup can notice

The screen and the result text of `run` and `edit` (one line each). The
journal's outcome gains a field; no earlier journal is read with it (no
compatibility is kept across development releases).

## Proof obligations

No decision logic changes. A rule, a gate and the turn kernel read the
status and the trailer they read today; an exit code is not a standing.
Nothing is proved in Lean, and `native::receipt` is not touched.

Stated before the code and tested with it:

- **The screen says no more than the model was given.** For every outcome,
  each field of the receipt line is stated in the result text or the
  trailer. A property test over generated outcomes. Mutant: a receipt that
  shows an exit the text does not hold.
- **A failed call is never green, and a passed one is never red**, over the
  table above. Mutant: status `ok` alone decides the glyph.
- **A waiting call shows no refusal.** A scene test: an `ask` verdict
  produces no row that starts with `✗`. (#899 holds the engine's side.)

## Design

`crates/writfold-harness/src/tool.rs`: `Outcome` gains the field.
`crates/writfold-harness-view/src/result.rs`: `receipt` takes it and
writes the line. `apps/writfold-agent/src/tools/run.rs` and `edit.rs` set
it and state it. `crates/writfold-harness-view/src/refusal.rs` loses
`none named`.

## Compatibility and reversibility

Display and one journal field. Reverting restores the old line.

## Alternatives

| Choice | Why not |
|---|---|
| Keep coverage first everywhere | It is the fault: the first word of most receipts says nothing |
| Parse `exit N` out of the result text in the view | A second reading of text the tool wrote; a typed field is one |
| Make a non-zero exit a failed status | Rules and gates read the status; a command's exit must not become a gate result by the way |
| Put the fact in the trailer (`exit=1`) | The trailer is Core's coverage vocabulary, with proved readers; an exit is not coverage |

## Evidence and tests

Golden frames for every row of the table, for a waiting call and for an
interrupt, at 100 and 60 columns and in ASCII. `language.md` and the
frames of `docs/design/src/screens.txt` that show a receipt change in the
same commit.

## Rollout

#908 (receipts, the typed field, the edit's rows, the interrupt) and #906
(a call that waits; mostly done with #899) in v0.6.0-dev.85 and dev.86.
#907 removes the fixed lines from `run`'s result in the same release.

## Unresolved questions

None that blocks the work. Whether a duration is carried by every outcome
is for the builder to settle from what the tools already measure.

## Decision log

- 22 December 2026: accepted under the owner's standing approval. A
  non-zero exit is red on the screen and is still not a gate result.
- 24 December 2026 ([#985](https://github.com/writfold-dev/writfold/issues/985)):
  an answered box leaves the answer on the call's own block (`you: yes,
  once`) and no row naming a call by number; a stopped child's block says
  `stopped by you`, or `stopped with its parent`; the time a box waited is
  not counted as work.
