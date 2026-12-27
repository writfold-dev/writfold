---
rfc: "2026-12-27-one-owner-of-the-screen"
title: "One owner of the screen: one queue, one pure step, and a loop that sleeps until something is due"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-27
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/1792"
milestone: "v0.6.0-dev.91.7.8"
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
hears the engine. Each tells the other through 18 atomic flags, three
locks and six kinds of wait. The loop looks for news on a timer.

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
Counted, the one owner removes about 850 lines and adds about 450, of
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

What a person sees changes in speed, and in the few places listed under
[what an operator can notice](#what-an-operator-can-notice). The rule of
the box is stated over frames. No verb, flag, file or key changes. One
rule for the whole text: a guard that ships is kept, or it is named in
that list as left out, with the reason. "Ships" names step 0 of the
rollout, the release v0.6.0-dev.91.7.4 that is being built: what comes
with it is not in v0.6.0-dev.91.7.3.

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
reads from disk every 500 ms at rest. An outside review of this draft
read the loop again and added six: the worker that colours code and its
hold of 150 ms; the worker that asks the provider for the plan's limits,
which writes into a lock and tells nobody; the workers of `/diff`, `/kb`
and `/resume`; three values that other threads write and the loop reads
through a lock; the short deadlines of the pager, the sent line and the
starting line; and the reader's own turn of 50 ms while a box with a
text field is open. A source that is forgotten would
hang the screen until a key is pressed, which is worse than 120 ms. So
the first version keeps a timeout of 2 s in every sleep and counts each
wake that found something only because of it. The model says what that
buys: the wait is bounded by the timeout (`BoundedWait`), and the rule
itself is still broken (`safety-rule`), so the count must be 0 before
the timeout goes.

Until the one queue exists a source keeps its channel and wakes the loop
beside it. The order is part of the rule: a source puts its item first
and wakes second, and the loop takes the wake first and looks at every
channel after it, taking all that waits in each: a channel that gives
one item a look leaves the second with no wake when two wakes were
merged. The wake is an item in the loop's queue, kept until it is taken,
which is the model's `wake`. A sleep is given the moment it
ends at, not a length, so that a pause between the two cannot stretch
it.

**The engine's worker.** It wakes every 250 ms and calls `Driver::beat`,
which only samples the time: a tick reaches the engine when
`Engine::expires_at()` has passed, else the sampled time is given just
before the next event (#876). So the worker can sleep until
`expires_at()`, or with no timer when there is none, and sample the
clock when a message arrives. The time before an event is then the
event's own and not up to 250 ms old.

Two things the tick hid, found by reading in the outside review and not
run yet ([#1828](https://github.com/writfold-dev/writfold/issues/1828)):
the worker must sample the clock when it wakes and before each event it
gives the engine, also during a long step, or a deadline set after a
model's answer counts from before the request; and after a resume its
clock must go on from the journal's last time. While work is out the
worker waits in turns of 5 ms, which is 200 wakeups a second for as long
as a request runs
([#1829](https://github.com/writfold-dev/writfold/issues/1829)).

### The box

The rule of the box as it ships with step 0 stays in substance and is
stated over frames, which one owner makes possible:

1. A box in front is in one of two states on the screen: it waits (its
   last row says `ctrl+g to answer`) or it has the keyboard. The state
   changes only when a frame that draws the new state is on the
   terminal, never because time passed. A quiet second on the terminal
   and after the last key (300 ms for a box that was asked for), an
   empty prompt and no open list are the conditions for making that
   frame. They do not give the keyboard themselves.
2. Making a frame and hearing that it is on the terminal are two events,
   and others come between them. The owner notes for each frame it makes
   whether it drew the box as having the keyboard. The writer's word
   "frame n is on the terminal at t" gives the keyboard only if frame n
   drew it so, and every frame made since the first that did. A frame
   that the writer skipped gives through the word of a later one. What
   holds when the word arrives gives nothing. A frame that draws the box
   as waiting takes the keyboard from it. So a question that answers a
   key is drawn as having the keyboard by the frame on the terminal and
   by every frame made since.
3. A key answers the box only if it came after that word's time. When a
   key came is not known, only a bound, its stamp: the last moment the
   reader looked and nothing lay ready. A key whose stamp is older than
   the frame counts as older and goes to the prompt.
4. `ctrl+g` is judged the same way against the box's first frame, and
   the keyboard is the box's from the word of a frame made after it. A
   second `ctrl+g` gives the keyboard back. One whose stamp is older
   than the box's first frame was not pressed at this box: it does
   nothing and counts as no key, and an Enter that follows it within
   300 ms is nobody's.
5. A list or a screen that opens takes the keyboard from the box in the
   step that opens it. `ctrl+g` over an open list closes the list: the
   two never both have the keys. A key that goes to the prompt takes the
   keyboard back from a box that came by itself, and its quiet second
   starts again; a box that `ctrl+g` asked for keeps it.
6. The next question has nothing of the one before it. After the
   terminal was lent (to an editor) and given back, and after the
   program was stopped and goes on, whatever stopped it, every question
   starts again from a new first frame. One that `ctrl+g` gave the
   keyboard keeps the person's word, so its next frame draws it with the
   keyboard, but it takes keys only from that frame: a key that lay
   unread from before the return does not answer it, and an Enter that
   may be older than the return is dropped. After a standstill of the
   program alone, a question that came by itself earns the keyboard
   again, by a new first frame and its second; one that `ctrl+g` gave
   keeps it, for that question only. The reason is not only the time
   that passed: nobody knows what the person saw and typed meanwhile,
   and the shell may have written over the frame.
7. For a second after a box went that the terminal showed with the
   keyboard, or that a frame on its way drew so, an Enter that may be
   older than the end of that second is dropped: an Enter pressed twice
   on a box sends no draft. Each Enter that is dropped holds the guard
   for 300 ms from its reading, so an Enter that is held down stays
   dropped. Only an Enter. A letter goes to the prompt at once, so what
   a person types right after an answer is kept. Between the key that
   answers and the box's going a further key is still the box's: the
   box, which knows that it has answered, takes no second answer, and
   the engine holds one for a request that is closed void.
8. The answer that goes to the engine names the box and the digest of
   what was shown. A yes is for what the person saw: if the box's facts
   moved since, the engine holds the answer void.

**The reader and the stamp.** A reader that only waits for a key cannot
give a stamp younger than the start of its wait: it does not know how
long the key lay unread. So ([HarnessStamp](#proof-obligations)):

- While no question stands the reader waits for the terminal with no
  timer.
- The owner wakes it when a question comes and at each word of the
  writer that a key is judged against: a box's first frame and the frame
  that gives. The reader looks, and if nothing lies ready that look is
  the new stamp.
- A look is a real one, and it does not depend on time. The platform
  owes it: a call that says now, without waiting, whether the terminal
  holds bytes that are not read. On Linux that is `poll` on the
  terminal's descriptor with a wait of zero; on macOS `select` with a
  wait of zero, since its `poll` is documented not to serve devices
  (from the documents; a test on each first). A wait of a millisecond
  that a held-up thread can let pass without asking is not a look. What
  the reading library already holds, decoded or not, lies ready too.
- The time of a look is taken before it. A clock read after the look
  gives a stamp later than a key that came between the two.
- While a question stands, and until the guard of rule 7 has ended, it
  looks again in short turns. It goes to rest only after a look whose
  own time, taken before it, is not before the end of the guard. The
  owner tells it that end, also when it moves; the reader counts no
  second of its own. So an Enter that comes after the guard has a stamp
  after it.
- Two looks further apart than a standstill's length are a standstill.
  The signal that the program goes on after a stop is a return, as the
  end of a lend is. The reader says either through the queue before any
  key it reads after it, and after a return it looks before it reads.
  These are the events of rule 6.
- The stamp of a key is always the last look that found nothing, never
  the time the key was read and never the time the key before it was
  read. So a key that a wait with no timer returns counts as old: it
  answers no box.
- A wake may be lost. Then the question does not get the keyboard from
  that key, a `ctrl+g` does nothing once, and an Enter after a box that
  went is dropped once: the safe side each time.

Which budget holds in which state: at rest, which is no question
standing and nothing due, no thread of the interface wakes, the reader
included. While a question stands, and until the guard after it has
ended, the reader's turns come, at most 50 a second, and the one deadline of
the box; nothing else.

**What the rule does not promise.** The stamp says when a key came to
this end, and the word's time is when the frame's bytes were handed to
the terminal's device. Over SSH or inside a multiplexer a person may see
the frame later than that, and a key may come later than it was pressed.
No order of events covers this, nor a key pressed after the frame was
written and before a person can have read it. The quiet second before
the frame is for both.

### Keys while a list waits for its rows

"No key is read until the rows come or 200 ms pass" (the words
machinery) becomes: the owner keeps every terminal event that arrives
while a pick waits, in order, and takes them when the rows come or the
deadline does. Rows, the engine's views and deadlines are taken
meanwhile, since they are what ends the wait. The 200 ms count from the
key's read time. Nothing sleeps in steps of 1 ms.

### What an operator can notice

Speed, as budgeted under [evidence](#evidence-and-tests): a word reaches
the terminal without waiting for a timer, Enter starts a turn at once, a
session at rest does not wake, Esc reaches the engine while the terminal
is stalled. A recording, on request.

Every guard of the box that ships with step 0 is kept: the quiet second
and the 300 ms of a box that was asked for; the prompt that holds text
and the open list, which only `ctrl+g` passes; the Enter that is dropped
for a second after an answer, and stays dropped while it is held down;
the Enter after a `ctrl+g` that did nothing; the question that earns the
keyboard again after a standstill; the question, also one that `ctrl+g`
gave the keyboard, that takes keys only from a new frame after a lend or
a stop; the first key after a wait with no timer, which answers nothing;
the keys of a screen over the session that closes for a box. None is
left out. Of these, the guards of the Enter, the standstill, the return
and the first key after a wait come with step 0 and are not in
v0.6.0-dev.91.7.3.

What differs from the rule as it ships with step 0, to be checked item
by item against that release when the step is built:

1. The keyboard goes to a box at the word that its frame is on the
   terminal, and the reader looks once at that word. A key that comes
   right after the frame is the box's from that look on and does not
   wait for the reader's next turn.
2. A `ctrl+g` whose stamp is older than the box's first frame does
   nothing, and is pressed again. It can only happen with a wake that
   was lost or a key that lay unread.
3. `ctrl+g` while a list is open closes the list as it gives the box the
   keyboard.
4. The Enter after a box is dropped also when the box went without an
   answer (it timed out, or the next question took its place) and when
   the frame that drew it with the keyboard was still on its way. The
   reason is the same: an Enter pressed at a box must not send a draft.
5. A key or a press that takes the keyboard from a box does so in its
   step, one frame before the terminal says so. A key in that moment is
   the prompt's, never the box's.

## Proof obligations

The step decides who gets a key, so its laws come before its wiring. It
is not a product decision of `writfold-core`: it gets no row in
`laws/laws.toml`. It lives in the view crate and is proved in a proof
project of its own, as the layout kernel is, so that Core's proof run is
not lengthened.

**1. Lean:
[`Owner.lean`](2026-12-27-one-owner-of-the-screen/Owner.lean)**, core
Lean 4.35, 59 theorems (42 laws, and the 17 equations and lemmas they use), checked. 34 planted mistakes
([`owner_mutants.py`](2026-12-27-one-owner-of-the-screen/owner_mutants.py)),
each refused at the law it names and at a ground case. The cases of a
key are written once more as equations (`route_*`), which the laws use;
a mistake planted in a case changes its equation with it, so that it is
the law that refuses it.

| Law | Says |
|---|---|
| `box_seen_first`, `older_never_answers` | A key answers a box only when a frame that drew the box as having the keyboard was on the terminal no later than the key's stamp. The key is the one pressed; the prompt is untouched. |
| `only_a_word_gives`, `word_gives_what_was_drawn`, `stale_word_gives_nothing` | Only the writer's word gives, and only for a frame that drew it so, with none since that did not. No key, no time and no making of a frame gives. |
| `said_when_ripe`, `ripe_is_quiet` | A frame draws the box as having the keyboard only with no list open, and by itself only after a second on the terminal and a second after the last key, over an empty prompt. |
| `sound_step`, `sound_run`, `box_leaves_a_draft` | In every reachable state a box with the keyboard has no list over it and, unless `ctrl+g` gave it, an empty prompt. |
| `list_takes_the_keyboard`, `down_takes_the_keyboard`, `prompt_takes_back` | A list that a press or a key opens takes the keyboard in the step that opens it. A key that goes to the prompt takes it back from a box that came by itself. |
| `waits_sticks`, `typed_text_locks`, `asked_over_a_draft_waits` | Once the prompt has held text, only `ctrl+g` gives: no pause in typing and no frame does. |
| `drawn_step`, `drawn_run`, `answer_is_drawn` | In every reachable state a box that the terminal shows with the keyboard is drawn so by the last frame made. So a question that answers a key is drawn as having the keyboard by the frame on the terminal and every frame since, the writer's words coming in order. |
| `ctrl_g_gives`, `ctrl_g_gives_back`, `ctrl_g_was_seen`, `old_ctrl_g_gives_nothing`, `enter_after_an_old_ctrl_g_is_dropped` | `ctrl+g` after the box's first frame gives from the word of a frame made after it, and a second one gives back; one that may be older than the first frame leaves the state as it was but for the guard and counts as no key, and the Enter that follows it is nobody's. |
| `next_box_starts_again`, `back_starts_again`, `unread_key_answers_nothing_after_the_return`, `enter_older_than_the_return_is_dropped` | The next box has nothing of the one before it. After a lend or a stop every box starts again from a new first frame, also one that `ctrl+g` gave the keyboard: no key answers before that frame is on the terminal, and an Enter that may be older than the return is dropped. |
| `stood_starts_again`, `stood_keeps_what_ctrl_g_gave` | After a standstill a box that came by itself starts again from a new first frame; one that `ctrl+g` gave the keyboard keeps it. |
| `enter_after_a_box_is_dropped`, `held_enter_stays_dropped`, `only_enter_is_guarded` | For a second after a box went that the terminal showed with the keyboard, or that a frame on its way drew so, an Enter that may be older than that is dropped, and each dropped Enter holds the guard 300 ms from its reading. No other key is dropped. |
| `still_before_due`, `ripe_at_due`, `alone_has_a_timer`, `nothing_due_nothing_changes`, `locked_has_no_timer`, `rest_has_no_timer` | The deadline is exact: before it no frame draws anything new, from it one does, a box alone over an empty prompt has one, and with none due no time changes what a frame may draw. |
| `run_append` | A session is its events in order. With the step a function, the same events give the same session. |

Left out of the draft and owed when it is built, each kept as it ships
with step 0:
the shorter wait of a box that was asked for; text that a paste or the
session puts in the prompt (it takes the keyboard back as a key does); a
screen over the session that closes for a box, and the keys dropped
then; how long a standstill is; the keys kept while a list waits. They
are in `keyboard.rs` and its tests.

**2. TLA+**, two models, checked with TLC.

[`HarnessWake.tla`](2026-12-27-one-owner-of-the-screen/HarnessWake.tla) (planned),
the loop's sleep: 420,454 states for the design, 432,420 with the timeout
kept.

| Invariant | Says | The mistake that breaks it |
|---|---|---|
| `NoEventWaitsForATimer` | Nothing is queued while the owner sleeps unwoken. | A source without a wake; a look and a sleep that are two steps. |
| `DeadlineKept`, `NotPast` | A sleep ends by itself no later than the nearest deadline. | A sleep with no timer. |
| `OwnerNeverBlocks` | An owner that is not asleep can always step, whatever the terminal does. | The owner writes to the terminal itself. |
| `InOrder`, `HeardIsWritten` | The writer never goes back, and the owner counts a frame as written only after it was. | |
| `FramesHaveCauses` | A frame is made for something that came or was due since the frame before it. The word that a frame is written makes none, so a session at rest writes nothing. | The writer's word makes a frame. |

Five probes show that the states the invariants speak of are reached: a
sleep with a timer, one with none, a frame the writer skipped, a step
while the terminal is stalled, a frame the owner heard of. The model has
one sleeper; it is used twice, for the owner and for the engine's
worker. It does not model what a step computes (that is `Owner.lean`)
nor fairness: that a woken owner runs is the scheduler's. A deadline may
follow a deadline. The wake is kept until it is taken, as an item under
the queue's lock is; a wake that only a sleeper hears is the planted
mistake. The bound of the timeout shows only as far as the model's clock
runs.

[`HarnessStamp.tla`](2026-12-27-one-owner-of-the-screen/HarnessStamp.tla) (planned),
the reader's stamp: 3,283,500 states.

| Invariant | Says | The mistake that breaks it |
|---|---|---|
| `StampSound` | A stamp is never later than the key's coming. | The stamp is the time the key before it was read. The clock is read after the look. |
| `AnsweredWasSeen` | A key that answers came after the frame that gave, also when a wake was lost. | The first key after a wait is stamped when it is read. |
| `RestHasNoTimer` | With no question standing the reader's wait has no timer. | Short turns at rest. |

Three probes: a wait with no timer, a key that answers, and a key that
came after the frame and still counts as old, which is the price of the
safe side. For the reader a question stands until the guard after it
has ended.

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
painter, the writer, and that a look of the reader finds a key that
lies ready, which the model takes as given and the platform owes. The
terminal tests run each on a pseudo-terminal.

## Design

```text
reader ──keys, paste, resize, pointer (stamped)──┐
names thread ──rows──────────────────────────────┤
engine worker ──one batch of views a step────────┼──▶ queue ──▶ owner: step(state, event)
workers (sign-in, catalogue, reports, …) ────────┤                 │        │
writer ──"frame n is on the terminal at t"───────┘                 │        └─▶ effects: to the engine, to a worker
                                                                   └─▶ newest frame ──▶ writer ──▶ terminal
```

**The reader** reads terminal events and stamps each with the last time
it looked and nothing lay ready, and with the time it was read. It
decides nothing and holds nothing. It waits for the terminal and for a
wake of the owner's, by the rule above; the same wake parks it while the
terminal is lent.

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
changed and the frame clock allows, steps that it made it, hands it to
the writer and sleeps.
A step matches at most 1,024 candidates and reads no file; the walk of
the work tree and a large match stay on the names thread.

**The writer** has one place for the newest frame. A frame it has not
taken is replaced by the newer one, so a slow terminal skips frames and
the owner does not wait. The place holds a whole description of the
screen, and what happens once is joined to it, never replaced: rows that
leave the live region for the scrollback, the bell, a copy to the
clipboard. What is a state (the title, the pointer mode, which screen)
is replaced. Every byte to the terminal goes through the writer, and it
alone keeps what is on the terminal: the rows it last wrote and where
the cursor is. When a frame is written it says so through the queue,
with the frame's number, the time, and what a pointer press needs (where
the live region begins); this is the time a key is judged against.
Lending the terminal is a word to the writer, which answers when it has
stopped. Without the writer a stalled terminal (flow control, a slow
link over SSH) stops Esc from reaching the engine. Until it is built the
owner writes the frames itself and steps `made` and `wrote` one after
the other: the rule of the box is the same.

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
   shown, so a yes for a box whose facts moved is void in the engine.
   The calculus' model of the judge says the same from its side: a yes
   is for what was shown, void when that moved, and it has the case of a
   yes taken back before the start. A stop is one effect: the event is
   sent first, then the cancel handles are set. The stop and the
   performer's end reach the engine through one inbox, in order, which
   the driver owes; so the journal holds the stop before the performer's
   end.
4. Deadlines are stated, not polled: the worker sleeps until
   `expires_at()`, the interface until its own deadline.

**A recording.** With one queue in front of one pure step, the events in
the order they were taken, with the frames the owner made among them,
are all that decided what was drawn. Making a frame is an event of the
step because the state a frame is made from depends on the frame clock. Written to a
file on request, they are a test, and a fault seen once can be run again
(#1797).

### What goes

Counted on `origin/main` at `707844390`, lines of production code:

| | Lines |
|---|---|
| The mirrored flags (`Shared` in `edge/pick.rs` and `edge/lists.rs`: 18 atomics, three locks), less the reader's park, which stays | about 230 |
| The 64 places where the loop tells them | about 100 |
| `edge/board.rs`: a clock estimated across two threads, and the wait after a command; the stamp's 15 lines move | about 210 |
| The waits of one thread for the other, in 15 places (`waited`, `await_menu`, the pick's answer, `take_loaded`, `filled`, `take_closed`, `take_moved`, `take_paged`) | 250 to 350 |
| **goes** | **about 800 to 900** |
| **comes**: the event type, the stamps, the frames made and heard of, the kept keys, the writer, the recording, the deadline function | **about 400 to 500** |

Moved and not counted: the prompt's editor and its recall, about 1,500
lines, go to the crate the step lives in.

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
| wakeups at rest, every thread of the interface (rest: no question stands, nothing is due) | 12.3 a second | 0.6 with the timeout, then 0 | #1793 |
| wakeups while a question stands, and until the guard after it has ended | not measured | the reader's turns, at most 50 a second, and the box's one deadline | #1793 |
| wakeups of the engine's worker by a timer while a request is out | 200 a second, by reading | 0 | #1829 |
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
| 3 | One queue, one owner (#1796); the owner writes the frames itself | after 1 and 2 |
| 4 | The writer (#1794); the recording (#1797) | after 3 |

What it changes in planned work, and what would be built twice:

- **By this order** the wake beside each channel (step 1, a line a
  source, about a dozen) becomes the send itself in step 3. The other
  order, the queue first, puts the large change before the measured
  gain. The writer comes after the one owner: before it, the reader
  would need the writer's word across two threads, built and removed.

- **W4 of the words machinery (#1687, v0.6.0-dev.92)** splits. Its pure
  `focus` and `enter`, their laws, and one function that picks the frame
  a key saw are built now. Its wait across two threads and the two
  processes of its model are not built: they become the kept keys of
  step 3. Built as planned, about a third of W4 (its author's estimate)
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
7. A key read while a frame that gives is made and its word has not
   come: **it counts as older and goes to the prompt**. The other way
   keeps the key until the word comes. A count in the terminal tests
   decides.
8. The reader's turn while a question stands: **20 ms**.
9. After `ctrl+g`, keys typed before the frame that gives go to the
   prompt (question 3), and the frame still gives, because the operator
   asked. The outside reviewer holds that typing should take the request
   back. **It stays**; a second `ctrl+g` takes it back.
10. Where the prompt's editor lives when the step is in the view crate:
    **it moves with it**.
11. How long a standstill is: **as it ships with step 0**.
12. A key or a press takes the keyboard from a box in its step, and the
    terminal shows the box with the keyboard until the next frame. The
    outside reviewer would hold the keys of that moment until the frame
    is written. **They go to the prompt**: no key reaches a box by it,
    and a held key would be a second queue.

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
- 2026-12-27: the reader's rule. It waits with no timer while no
  question stands, is woken when one comes, looks in short turns while
  one stands, and a key from a wait with no timer counts as old. The
  budget of 0 wakeups is for rest.
- 2026-12-27: a review inside the project and the first round of an
  outside review. Taken: making a frame and its word are two events, and
  the word gives only what its frame drew; a key to the prompt takes the
  keyboard back; a box that is gone keeps its keys until a frame without
  it; the stamp has a model of its own; the writer joins what happens
  once and owns every byte; the writer comes after the one owner; ten
  more planted mistakes and seven more laws; six more sources in the
  closed list; #1828 and #1829. Not taken: one queue for the workers
  already in step 1; a wake that is not kept; typing after `ctrl+g` that
  takes the request back (question 9).
- 2026-12-27: a second reading inside the project, the owner's rulings
  on it, and the second round of the outside review. A frame that draws
  the box as waiting takes the keyboard, and an old `ctrl+g` counts as
  no key, so that what answers is what the terminal shows
  (`answer_is_drawn`). The Enter after an answer is guarded as it
  ships, and only the Enter: the draft's rule that a box that is gone
  keeps every key is withdrawn. A standstill, and a continue after a
  stop of any kind, count as the terminal given back; a box that
  `ctrl+g` gave keeps the keyboard. A guard that ships is kept or named
  as left out. From the outside review: a look at a channel takes all
  that waits; the time of a look is taken before it (a planted mistake
  in the model); the guard counts a frame on its way. Not taken: keys
  held until a frame is written (question 12).
- 2026-12-27: a last reading inside the project and the owner's ruling.
  Two guards of step 0 were neither kept nor named and are kept: an
  Enter that is held down stays dropped (each dropped Enter holds the
  guard 300 ms), and the Enter after a `ctrl+g` that did nothing is
  nobody's. After a lend and after a stop and continue a box that
  `ctrl+g` gave keeps the person's word but takes keys only from a new
  frame of its own; a standstill alone stays as ruled. The reader rests
  only after a look that is not before the guard's end, which the owner
  tells it. A box takes no second answer. "Ships" names step 0.
- 2026-12-27: accepted at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards).
  Reason: the referee's verdict is accept; the waits and the two races
  were measured, and each step ships alone behind a counted gate. First
  release: v0.6.0-dev.91.7.8; the order is in
  `docs/writfold/release-plan.md`.
