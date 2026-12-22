---
rfc: "2026-12-22-talk-while-it-works"
title: "Talking to the agent while it works: queued messages, a working line, and a stop that is heard"
status: accepted
implementation: partial
authors: [Claude]
created: 2026-12-22
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/872"
milestone: "v0.6.0-dev.84"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Talking to the agent while it works

The owner used v0.6.0-dev.83 with a real model on 22 December 2026 and
reported three things about a running turn. A message typed during it seemed
to vanish. The screen stood still, so there was no telling a slow model from a
hung tool. And a search of a very large folder could not be stopped. This RFC
says how a running turn listens and what it shows. The full screen (#873) has
its own issue.

## What went wrong

One thread asked the model, ran the calls and read the operator's events. While
a request or a call was out, nothing else happened: a prompt waited unseen in a
channel until the turn ended, the rows a command printed were shown after it
returned, and a call's own start line was drawn only once it had run.

## Decisions

### A message typed during a turn waits, in sight

- It stands dim over the prompt until it is sent. Three are shown and the rest
  counted. At most 32 wait; one more goes back to the editor.
- It goes with the turn's **next model request**, after every result released
  before it and in the order typed. It is never put between a call and its
  result. This is steering: the model reads it in the same turn.
- `prompt-submit` judges it then, as it judges any prompt. One that a rule
  refuses is said to be refused and goes back to the editor; the others go on.
- A turn that ends by itself with messages waiting starts the next one with
  them.
- A turn that is stopped or fails gives them back to the editor, before
  whatever is being typed. Nothing runs after a stop until Enter is pressed.
  A resume after a crash gives them back too.
- ↑ on an empty prompt takes them back.
- A message that is sent starts the turn's allowance of requests again, as a
  prompt does.

A message is journaled when it is typed (`prompt`), and so is taking it back
(`take_back`), so a replay is the same session.

### Work runs beside the session

A model request and a tool call each run on a thread of their own
(`drive/aside.rs`). The session's thread keeps applying two kinds of event
meanwhile: the operator's words, and the rows a call prints. The engine still
sees one event at a time, in the order the journal holds. Anything such an
event asks for beyond showing something waits for the work to end, so the
one place that dispatches a call is unchanged.

A stop is handled in order: the running work is cancelled at once, and the
engine hears of the stop when the work has returned, before the next call.

### A working line

`✢ Thinking… (15m 20s · ↓ 30.6k tokens)` stands over the prompt during a turn,
with a tip under it. This changes a rule of the final-design RFC ("no spinner
and no clock"), at the owner's request. What is left of the rule:

- The transcript has no clock. The line is part of the live region and is never
  committed, so the same events still give the same transcript.
- The view is a function of the events and of the time it is given. The golden
  frames give it a fixed time.
- The tokens are the ones the provider reported. Nothing is estimated, so the
  count moves when a response ends.
- `[screen] motion = false` holds the glyph still, `tips = false` leaves the
  tips out.

A turn that ends leaves one line in the transcript: how long it took, its calls
and its tokens.

### A search is bounded

A search looks at up to 200,000 entries for up to 20 seconds, nearest folders
first, and stops when Esc is pressed. A search that was cut says so and gives
what it found, marked partial.

## Model

`spec/HarnessSteer.tla` checks that a message is never lost, is given to the
model at most once and in order, never while a call runs, and that nothing
starts after a stop. Five mutants each break one of these, and a probe shows
that a message does reach the turn it was typed in. The engine tests in
`engine/tests/steer.rs` follow the same list.

## Alternatives

| Choice | Why not |
|---|---|
| Start a new turn with each message | The model finishes work the operator has already corrected |
| Interrupt the request when a message arrives | It throws away work; Esc then Enter does this when it is wanted |
| Send what waits after a stop | A stop should stop |
| Two engines, or locks around one | The order of events would depend on timing, and a replay could differ |

## Not here

Esc does not end a `kb` or `web` call in the middle; their own time limits do
(#871). Messages to a subagent are mail, as before.
