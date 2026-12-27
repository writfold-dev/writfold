---
rfc: "2026-12-27-one-owner-of-the-screen"
title: "One owner of the screen: one queue, one pure step, and a loop that sleeps until something is due"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-27
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/1792"
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One owner of the screen

A draft, for [#1792](https://github.com/writfold-dev/writfold/issues/1792).
It answers an outside read of the terminal interface, whose claims were
each tested against `origin/main` at `707844390` (v0.6.0-dev.91.7.2)
before anything was taken from it. Two RFCs stand beside it:
[a place in the transcript](2026-12-27-a-place-in-the-transcript.md)
(what is drawn, and what survives a resize) and
[reading a long session](2026-12-27-reading-a-long-session.md) (what was
asked for in look and use).

## Summary

The interface has two threads that each hold a part of its state. The
reader's thread decides where a key goes; the loop's thread draws and
hears the engine. Each tells the other through 19 atomic flags, two locks
and six kinds of wait. The loop looks for news on a timer.

Three changes, each shipped alone, in this order:

1. **The loop sleeps.** Whatever can change the screen wakes the loop
   when it has something, and the loop sleeps until the nearest time at
   which a frame would differ. At rest that is no timer at all. The
   engine's worker does the same with `Engine::expires_at()`.
2. **One pure step.** Where an event goes is one function
   `step(state, event) -> (state, effects)` over one state: the draft,
   the lists, the picker, the box in front. It reads no clock and takes
   no lock. Its laws are proved in Lean.
3. **One owner.** The reader only reads and stamps. One queue takes keys,
   the engine's views and every worker's answer. One thread owns the
   state and runs the step. A writer of its own puts frames on the
   terminal, so the owner never waits for it.

The read was right about the kind of change and wrong about its size.
Counted, the one owner removes about 850 lines and adds about 350, of
31,200. The reasons are others: two faults that are open cannot be
written in it (#1769, #1770), a word from the provider reaches the
terminal without waiting for a timer, a session at rest does not wake,
and a session can be recorded and run again.

## What was claimed, and what holds

Measured on the published program on a pseudo-terminal of 120 by 50 with
a home of its own and a scripted provider on the loopback that records
when it sends each word; counted in process with a counting allocator
over a session of 100, 1,000 and 5,000 blocks. Counts decide; times are
from a machine that was busy and are given as they came.

| Claim | Verdict | What was found |
|---|---|---|
| The loop polls the engine on a timer, so a word waits | true | A word reaches the terminal after p50 15.6 ms, p95 29.1 ms, max 30.6 ms (600 words, 5 ms apart). Enter at rest shows the turn running after 121 ms. A key is drawn after 0.3 to 0.6 ms: keys wake the loop already. |
| Frames are capped near 30 a second | true | 33 to 39 a second in that stream; the frame clock would allow 58. |
| A session at rest wakes | true, and more than said | 12.3 wakeups a second: the loop 8.3, the engine's worker 4.0 (its tick of 250 ms was not in the read). 0 bytes written, 0.1 % of a core. |
| Every frame clones the whole session | partly | Only the open blocks, up to 4,001 rows each. An unchanged frame is 155 allocations at 100, 1,000 and 5,000 blocks. An open answer of 4,000 paragraphs: 4,207 allocations and 3.4 MB a frame (#1800). |
| A frame writes kilobytes | false | Unchanged 35 bytes, a key 85, a token 118, at every length. A frame in which the transcript moves up a row writes 4.6 KB (see the RFC beside this one). |
| A resize lays everything again and loses the place | true for the width | 241,526 allocations and 12 ms at 5,000 blocks, which is not the harm. The harm: the scroll place and the selection are lost. A change of height keeps both (#1798). |
| Joined emoji are measured wrong | true where the terminal joins them | 4 cells or 1 where tmux 3.8a draws 2 (#1771). |
| The last column is never used | true, by design | The painter does not cut (#1799). |
| Keys are swallowed when a box arrives | false since v0.6.0-dev.91.7.2 | Withdrawn by its author. |
| Flags mirrored between two threads can send a key to the wrong place | true | Two shown by test: #1769, #1770. |
| The interface is 40 % of the code and a new one would be much smaller | withdrawn, then 7 to 10 % | Counted: 21,063 lines of production code in the view crate, about 10,150 in the app's interface modules. What this RFC removes is counted under [What goes](#what-goes). |
| Styles are found in finished rows | true, by reading | #1801. |

## Behaviour

Nothing a person sees changes but speed. The rule of the box is stated
over frames. No verb, flag, file or key changes.

### The loop

The rule, which a model holds ([HarnessWake](#proof-obligations)):

1. Every source that can change the screen wakes the loop when it has
   something.
2. No wake is lost between the loop's look and its sleep.
3. The sleep never passes a deadline of the loop's own state. With
   nothing due there is no timer.
4. The owner of the state waits on its queue alone: never on the
   terminal's write, never on a file.

The closed list of sources and deadlines is in
[#1793](https://github.com/writfold-dev/writfold/issues/1793). It was
made by reading the loop, not from the read's list, which missed the
clipboard's answer, the first look at the work folder, the worker's
"ready" flag, the `/usage` screen's worker, the notices that go by
themselves, the bell and the title, and the report drafts, which the loop
reads from disk every 500 ms at rest. A source that is forgotten would
hang the screen until a key is pressed, which is worse than 120 ms. So
the first version keeps a timeout of 2 s in every sleep and counts each
wake that found something only because of it. The model says what that
buys: the wait is bounded by the timeout (`BoundedWait`), and the rule
itself is still broken (`safety-rule`), so the count must be 0 before
the timeout goes.

**The engine's worker.** It wakes every 250 ms and calls `Driver::beat`,
which only samples the time: a tick reaches the engine when
`Engine::expires_at()` has passed, else the sampled time is given just
before the next event (#876). So the worker can sleep until
`expires_at()`, or with no timer when there is none, and sample the
clock when a message arrives. The time before an event is then the
event's own and not up to 250 ms old.

### The box

The rule of v0.6.0-dev.91.7.2 stays in substance and is stated over
frames, which one owner makes possible:

1. A box in front is in one of two states on the screen: it waits (its
   last row says `ctrl+g to answer`) or it has the keyboard. The state
   changes only when a frame that draws the new state is written, never
   because time passed. A quiet second (300 ms for a box that was asked
   for), an empty prompt and no open list are the conditions for that
   frame. They do not give the keyboard themselves.
2. A key answers the box only if it was pressed after that frame was
   written. When a key was pressed is not known, only a bound: no
   earlier than the last moment the reader looked and nothing lay ready.
   A key whose bound is older than the frame counts as older and goes to
   the prompt.
3. `ctrl+g` is judged the same way against the box's first frame, and
   the keyboard is the box's from the next frame.
4. The next question, a box that a screen covered, and a pause of the
   program each start again with a new frame.
5. A list or a screen that opens takes the keyboard from the box in the
   step that opens it. `ctrl+g` over an open list closes the list: the
   two never both have the keys.

6. The answer that goes to the engine names the box and the digest of
   what was shown. A yes is for what the person saw: if the box's facts
   moved since, the engine holds the answer void.

What no order of events can cover is a key pressed after the frame was
written and before a person can have read it. The quiet second before
the frame is for that.

### Keys while a list waits for its rows

"No key is read until the rows come or 200 ms pass" (the words
machinery) becomes: the owner keeps every terminal event that arrives
while a pick waits, in order, and takes them when the rows come or the
deadline does. Rows, the engine's views and deadlines are taken
meanwhile, since they are what ends the wait. The 200 ms count from the
key's read time. Nothing sleeps in steps of 1 ms.

## Proof obligations

The step decides who gets a key, so its laws come before its wiring. It
is not a product decision of `writfold-core`: it gets no row in
`laws/laws.toml`. It lives in the view crate and is proved in a proof
project of its own, as the layout kernel is, so that Core's proof run is
not lengthened.

**1. Lean:
[`Owner.lean`](2026-12-27-one-owner-of-the-screen/Owner.lean)**, core
Lean 4.35, 23 theorems, checked. 16 planted mistakes
([`owner_mutants.py`](2026-12-27-one-owner-of-the-screen/owner_mutants.py)),
each refused at the law it names and at a ground case.

| Law | Says |
|---|---|
| `box_seen_first` | A key answers a box only when a frame gave the box the keyboard no later than the key's earliest press. The key is the one pressed; the prompt is untouched. |
| `only_a_frame_gives`, `frame_when_ripe`, `ripe_is_quiet` | Only a frame gives, only with no list open, and by itself only after the quiet time over an empty prompt. |
| `sound_step`, `sound_run`, `box_leaves_a_draft` | In every reachable state a box with the keyboard has no list over it and, unless `ctrl+g` gave it, an empty prompt. |
| `list_takes_the_keyboard` | A list that opens takes the keyboard in the step that opens it. |
| `waits_sticks`, `typed_text_locks`, `shown_over_a_draft_waits` | Once the prompt has held text, only `ctrl+g` gives: no pause in typing and no frame does. |
| `ctrl_g_gives`, `old_ctrl_g_gives_nothing` | `ctrl+g` after the box's first frame gives from the next frame; an older one gives nothing. |
| `still_before_due`, `ripe_at_due`, `nothing_due_nothing_changes`, `locked_has_no_timer`, `rest_has_no_timer` | The deadline is exact: before it no frame says anything new, from it one does, and with none due no time changes what a frame may say. |
| `run_append` | The same events give the same session. |

Left out of the draft and owed when it is built: the shorter wait of a
box that was asked for, a screen over the box, text that a paste or the
session puts in the prompt, a key that was dropped. They are in
`keyboard.rs` and its tests today.

**2. TLA+:
[`HarnessWake.tla`](2026-12-27-one-owner-of-the-screen/HarnessWake.tla)**,
checked with TLC: 193,822 states for the design, 202,572 with the
timeout kept.

| Invariant | Says | The mistake that breaks it |
|---|---|---|
| `NoEventWaitsForATimer` | Nothing is queued while the owner sleeps unwoken. | A source without a wake; a look and a sleep that are two steps. |
| `DeadlineKept`, `NotPast` | A sleep ends by itself no later than the nearest deadline. | A sleep with no timer. |
| `OwnerNeverBlocks` | An owner that is not asleep can always step, whatever the terminal does. | The owner writes to the terminal itself. |
| `InOrder`, `HeardIsWritten` | The writer never goes back, and the owner counts a frame as written only after it was. | |
| `FramesHaveCauses` | A frame is made for something that came or was due. The word that a frame is written makes none, so a session at rest writes nothing. | The writer's word makes a frame. |

Five probes show that the states the invariants speak of are reached: a
sleep with a timer, one with none, a frame the writer skipped, a step
while the terminal is stalled, a frame the owner heard of. The model has
one sleeper; it is used twice, for the owner and for the engine's
worker. It does not model what a step computes (that is `Owner.lean`)
nor fairness: that a woken owner runs is the scheduler's.

**3. What happens to `HarnessList`** (the model of the lists, in the
words machinery). The input thread and the loop become one process. The
names thread's lag stays, and so does a frame that lags the state,
because frames are paced. Of its ten planted mistakes four become laws
of the pure step (`RowsReopen`, `TurnClosesList`, `BoxByTime`,
`BoxOverADraft`) and six stay in the model, where they check that the
wiring hands the function the right frame and the right rows. One is
added: the owner judges a key by its last frame instead of the frame at
the key's stamp, which must violate `TakenWasSeen`. Fewer states are not
promised. The proof gets simpler in one way that matters: what was
checked over interleavings of two threads at small sizes is a theorem by
cases for every size. The model's tie to the code in `bounded.toml`
changes in the same change.

**4. Kani.** The deadline function is whole numbers with saturating
adds: one harness at small sizes that it never answers a time before
`now` nor wraps. The queue's wake is checked with loom, as the queue is
today.

**5. Wiring.** A proved step that the program does not call is worth
nothing. The check that a linked kernel is reached covers
`writfold-core` only, so the step gets a wiring test
([#1396](https://github.com/writfold-dev/writfold/issues/1396)): the
owner's thread calls the proved function and nothing else decides where
a key goes. In the table of owners
([RFC](2026-12-26-one-owner-per-concept.md)) it is one row with
`callers`: owner the step; parts "the draft", "whether a list is open",
"each list's focus", "the picker", "the box in front", "who gets a key";
the reader's thread and the loop are callers that own nothing. Each part
has one writer. The owner thread holds values of
`keys-that-move` and `words-that-act` and owns neither concept.

**6. Tested, not proved.** Decoding the terminal's bytes into keys, the
painter, the writer. The terminal tests run each on a pseudo-terminal.

## Design

```text
reader ──keys, paste, resize, pointer (stamped)──┐
names thread ──rows──────────────────────────────┤
engine worker ──one batch of views a step────────┼──▶ queue ──▶ owner: step(state, event)
workers (sign-in, catalogue, reports, …) ────────┤                 │        │
writer ──"frame n is on the terminal at t"───────┘                 │        └─▶ effects: to the engine, to a worker
                                                                   └─▶ newest frame ──▶ writer ──▶ terminal
```

**The reader** reads terminal events and stamps each with the earliest
time it can have been pressed and the time it was read (the 15 lines
that do this today move with it). It decides nothing and holds nothing.

**The queue** is the one that exists (`queue.rs`: many senders, nothing
lost, checked with loom). An item wakes the owner; looking and going to
sleep are one step under its lock, which is what the model assumes. It
is bounded, and a sender waits while it is full. That is safe because
the owner waits for nobody: it sends to the engine and to workers
through places that never make it wait, and it replaces the writer's
frame. So no cycle of waits can close. A resize and a bare wake are
merged with one that already waits.

**The owner** takes all that is queued, runs the step on each item in
order, asks the state for its deadline, makes a frame if something
changed and the frame clock allows, hands it to the writer and sleeps.
A step matches at most 1,024 candidates and reads no file; the walk of
the work tree and a large match stay on the names thread.

**The writer** has one place for the newest frame. A frame it has not
taken is replaced by the newer one, so a slow terminal skips frames and
the owner does not wait. When a frame is written it says so through the
queue, with the frame's number and the time; this is the time a key is
judged against. Without it a stalled terminal (flow control, a slow link
over SSH) stops Esc from reaching the engine.

**The border with the engine**, agreed with the calculus of effects
([#1750](https://github.com/writfold-dev/writfold/issues/1750)), whose
driver is the engine's step:

1. Two pure steps that share no state. Neither reads a clock: time is an
   input, sampled at the edge.
2. Engine to interface: batches of views, one for each engine step, in
   order, through the queue. A view carries nothing that was not
   journaled. The driver owes `views_determined`: two replays of one
   journal give the same batches in the same order. The interface reads
   nothing else of the engine while it runs; what it polls today (the
   "ready" flag, facts about the work folder) becomes views or answers.
3. Interface to engine: only the operator's events, as an effect. An
   answer to a box names the box it answers and the digest of what was
   shown, so a yes for a box whose facts moved is void in the engine. A
   stop is one effect: the event is sent first, then the cancel handles
   are set, so the journal holds the stop before the performer is cut.
4. Deadlines are stated, not polled: the worker sleeps until
   `expires_at()`, the interface until its own deadline.

**A recording.** With one queue in front of one pure step, the events in
the order they were taken are all that decided the frames. Written to a
file on request, they are a test, and a fault seen once can be run again
(#1797).

### What goes

Counted on `origin/main` at `707844390`, lines of production code:

| | Lines |
|---|---|
| The mirrored flags (`Shared` in `edge/pick.rs` and `edge/lists.rs`: 19 atomics, two locks) | about 285 |
| The 64 places where the loop tells them | about 100 |
| `edge/board.rs`: a clock estimated across two threads, and the wait after a command | 224 |
| The waits of one thread for the other, in 15 places (`waited`, `await_menu`, the pick's answer, `take_loaded`, `filled`, `take_closed`, `take_moved`, `take_paged`) | 250 to 350 |
| **goes** | **about 850 to 950** |
| **comes**: the event type, the stamps, the kept keys, the writer, the recording, the deadline function | **about 350 to 450** |

The pure machine in `keyboard.rs` stays and moves into the step.
v0.6.0-dev.91.7.2 shows the cost of the other way: to make one rule
hold across two threads it added `edge/board.rs`.

## Compatibility and reversibility

No format, verb or key changes. The loop that sleeps can be undone by
one constant (the timeout). The step can live beside the two threads
before they are joined. Joining them is the one step that is not undone
cheaply; it comes last and after the models.

## Alternatives

- **Keep two threads and repair each fault.** That is what was done
  until now, and each repair is another wait or another flag. The faults
  that are open are of one kind: a key judged by a fact the other thread
  had not told yet.
- **The reader owns everything, the loop only paints.** It is where the
  words machinery was heading (the draft and every list on the input
  thread). But a frame needs the engine's views and the state together,
  and a key needs the frame it saw, so one of the two still mirrors the
  other.
- **An async runtime with one `select`.** A dependency and a second
  scheduling model for what a queue with a timeout does. Refused.
- **A framework that redraws a grid every frame.** See the RFC beside
  this one: it does not have the two-thread problem either, and it is
  not what removes it.
- **The read's order: grid first.** The loop and the owner are where the
  measured waits and the shown faults are; the grid answers neither.

Others, from their documents and source, not run: Codex's terminal
interface has one application loop over one channel of events and a
grid library under it; Ink and Textual have one thread of state by the
nature of their runtimes; notcurses is a library of cell planes with no
opinion on state. All have one owner of the interface's state. None
proves where a key goes.

## Evidence and tests

Every step has a budget and a counted gate
([#1806](https://github.com/writfold-dev/writfold/issues/1806)):

| | Today | Budget | Step |
|---|---|---|---|
| wakeups at rest | 12.3 a second | 0.6 with the timeout, then 0 | #1793 |
| an event that waited for a timer | every event of the engine | 0 | #1793 |
| a word to its bytes | max 30.6 ms, p50 15.6 ms | max 19 ms, p50 under 9 ms | #1793 |
| Enter at rest to the turn's first frame | 121 ms | under 10 ms | #1793 |
| frames a second at 200 words a second | 33 to 39 | at least 55 | #1793 |
| a key to its frame | 0.3 to 0.6 ms | under 1 ms p95 | #1796 |
| unchanged frame, bytes | 35 | 0 | #1794 |
| Esc with the terminal stalled | waits for the terminal | under 50 ms | #1794 |
| allocations for a key, a token, an unchanged frame | 167, 195, 155 | no more | every step |

Tests: the two open races as recordings that pass in every order of
arrival; a terminal that is not read; a source of the closed list that
sends nothing (must fail); a planted 30 ms sleep in the loop (must fail
the gate).

## Rollout

| Step | What | When |
|---|---|---|
| 0 | #1769, #1770, the prompt's part of #1771 | v0.6.0-dev.91.7.4, being built |
| 1 | The counted gate (#1806), then the loop that sleeps (#1793) | a release of its own, soon after |
| 2 | The pure step and its laws (#1795) | beside any release; before W4's wiring |
| 3 | The writer (#1794) | after step 1 |
| 4 | One queue, one owner (#1796); the recording (#1797) | after 2 and 3 |

What it changes in planned work, and what would be built twice:

- **W4 of the words machinery (#1687, v0.6.0-dev.92)** splits. Its pure
  `focus` and `enter`, their laws, and one function that picks the frame
  a key saw are built now. Its wait across two threads and the two
  processes of its model are not built: they become the kept keys of
  step 4. Built as planned, about a third of W4 (its author's estimate)
  would be written and then removed. #1703 does not wait.
- **`/show-plan` (#1653)** follows a plan while a turn runs. Its read is
  a worker's with a wake, or it is one more polled source: after step 1.
- **Provider screens, sign-in, `/usage`**: their workers are in the
  closed list. A new screen after step 1 sends through the queue.
- **The layout kernel (#1397)** is not touched: it lays rows, this owns
  state. The lists under the prompt (#1690) are laid by it either way.
- **Goals and the subagent view** add deadlines (an allowance that runs
  out, an agent's time): each is a term of the one deadline function.
- **Pictures (#1575)**: no effect.

## Unresolved questions

Each with the default that is taken if nobody decides otherwise.

1. The timeout kept in the first version of the loop: **2 s, for one
   release**, then none if the count of wakes that needed it is 0.
2. A writer thread, or writes that do not block from the owner:
   **a thread**; the model covers it and the owner stays simple.
3. Keys read between `ctrl+g` and its frame: **to the prompt**. A person
   cannot type that fast; a paste can.
4. Where the step's proofs live: **a proof project of its own beside the
   layout kernel's**, not Core's.
5. Whether W4 is split as above: **yes**; the placement of #1687 is the
   groomer's.
6. The recording: **off unless asked for**, a file the operator names.

## Decision log

- 2026-12-27: drafted after testing each claim of an outside read of the
  terminal interface. The read's size estimate, its claim about swallowed
  keys, and its order (a grid first) are not taken.
- 2026-12-27: the border with the engine agreed with the author of the
  calculus of effects (four rules; `views_determined` is the driver's to
  prove).
- 2026-12-27: the author of the words machinery confirmed what moves,
  corrected which of the model's mistakes become laws, and asked for one
  more.
- 2026-12-27: the box rule is stated over frames ("a box has the
  keyboard only from a frame that says so").
