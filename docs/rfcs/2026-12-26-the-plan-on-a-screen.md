---
rfc: "2026-12-26-the-plan-on-a-screen"
title: "The plan on a screen: `/show-plan` draws what `plan status` says, read only, and follows the plan while a turn runs"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/1653"
milestone: null
supersedes: []
superseded_by: []
blocked_on:
  - "the questions under Left open, each with a default"
---

# RFC: The plan on a screen

Proposed, for
[#1653](https://github.com/writfold-dev/writfold/issues/1653). What
it looks like is drawn in `docs/design/show-plan.md`
([#1648](https://github.com/writfold-dev/writfold/pull/1648)). This text
says what the screen may truthfully show, where it reads it, and what it
may do. Where a picture and this text differ in what is shown as a fact,
this text holds.

## Summary

`/show-plan` opens the run's plan on a screen of its own, as `/usage`
does for what a session used.

- **It draws what `kb plan status --gates` says, and nothing else.** Every
  word on it is a row of that verb. It adds no record, no state and no
  kernel of its own.
- **It is read only.** No step is advanced or skipped and no gate is run,
  attested or waived from it. Enter opens the record a row names.
- **It follows the plan while a turn runs.** A step the agent closes
  appears within a second, and so does one another session closes.
- **It costs no request and tells the agent nothing.**
- **It is laid by the layout kernel's cells**
  ([RFC](2026-12-24-layout-kernel.md)): one list of column starts for all
  rows, a window that keeps the current step in view, and cut marks. It
  adds up no cells of its own.
- **One spine.** The plan is an ordered list with children before their
  parent ([run graph](../guide/run-graph.md)). The screen draws that list.
  It draws no branching, because there is none, and it hangs no subagent
  and no background task on a step, because no record says which step
  they work on.

## Motivation

A run's plan is shown today as one line (`kb resume`, the session start)
or as the rows of `kb plan status --gates`, each a path and a receipt's
path. An operator who wants to see where the run stands, which gate holds
the current step and whether what is done still holds, reads paths. The
plan is also what a goal over it reads (the amendment of
[the goal's RFC](2026-12-26-a-goal-holds-the-session.md) for
[#1646](https://github.com/writfold-dev/writfold/issues/1646)), and an
operator who approves such a goal should be able to look at the same plan.

## What is true to show

Everything in the first table is in `plan status --gates --json` today:
a row for each step with its `more` entries, the plan's row, and the
trailer.

| Fact | Read from |
|---|---|
| The steps in the plan's order, children before their parent, and each step's depth | the fold; the depth is in the path, four levels at most |
| How a step stands: `done`, `skipped`, `current`, `later` | the fold |
| How a done step was closed: `passed`, `attested`, `waived`, and when | its done record |
| What met each gate of a done step when it was advanced, and the receipt or statement | its done record |
| A skip's reason, name and time | its skip record |
| Whether a done step still holds: `stale`, and the gate or premise that no longer does | judged at the read |
| The current step's gates: `open`, `satisfied`, `stale`, `failed`, `unknown`, `attested`, `waived`, `not defined` | judged at the read |
| A failed or unknown gate's receipt: its path, exit code, how it ended (exit, timeout, killed), duration, time | the receipt |
| The plan's own next command for the current step | `next:` |
| A later step's gates, by name, not judged | the template's snapshot |
| A loop: `round 2 of at most 5` (and `at least N`), the steps of earlier rounds, `spent` | the fold |
| A step's premises: `held`, `moved`, `adopted`, `unresolved` and why | judged at the read |
| `locked`, `template-moved`, `policy-moved`, `out-of-order`, `two-plans`, `repeated`, and event files that are `invalid` | the fold and the pins |
| A revised order: who, why, the record | the revision |
| The plan's word (`incomplete`, `closed-incomplete`, `policy-moved`, `complete-stale`, `complete-with-exceptions`, `complete`) and its counts | `policy::summary` |
| The place, `step 3 of 7`: the current step's position in the whole list, children, skipped steps and earlier rounds included | the trailer |
| That the plan does not read as one order (two revisions merged) | `plan status` refuses; the screen shows its sentence and no step |

From the session, not from the plan:

| Fact | Read from |
|---|---|
| The goal, as the status line's row has it | the session |
| Under `/goal plan` (proposed): what reaches it, and what the plan says to it now | `goal::plan::verdict`, the function the stop asks |
| The session's own agents and background tasks, now | the scene, as the agent rows have them |

**Not facts today, and not drawn:**

| | Why |
|---|---|
| Who works on a step | No record binds a session, a subagent or a task to a step. Writfold records what met a step, never who did it or how |
| Requests, tokens or time spent on a step | The journal has requests with times and the plan has records with times. Joining them by time is a guess about which request served which step |
| A later step's gates as they stand | They are not judged before the step is current. Showing a standing would say that something is owed |
| Progress as a share | `step 3 of 7` is a place. The list grows when a template is spliced, so a bar would move backwards |

## Subagents and background tasks

They are not hung on the spine.

- **Nothing says so.** A child is started by a call, not by a step. It may
  work across two steps, or on nothing the plan names. Drawing it under
  the current step would be an inference from the clock.
- **The plan is not a schedule.** "Writfold records; the agent walks." A
  spine with workers on it reads as an assignment, and there is none.
- **What is true is shown where it is true.** The session's agents and
  tasks are on the agent rows. The screen may carry
  the same rows as a band of its own under the list, with no line to any
  step. Default: no band; the rows are one key away.

A record that would make it a fact (a child's start naming the step that
was current) is not proposed. It would be written by the harness for
every child of every session to feed one screen, and it would still say
"started while", not "works on".

## No branching

The plan has exactly one current step or none (`Plan.lean`,
`current_least`), and every verb is checked against it. Nothing in the
screen needs more: a loop is a step with rounds, a splice is children, a
revision is another order of the same list. Two steps open at once would
be a change of the plan's kernel, not of a screen, and nothing asks for
it.

## Where it reads, and what a read costs

- **One call, in the process:** the look the prompt line's `/kb` uses
  (`tools::Kb::look`), for `plan status --gates --json`, on the reader's
  thread. The keys never wait for it.
- **It judges, and it runs nothing.** A read compares receipts with the
  present bytes, as `plan status` does. No gate's command runs and no run
  record is written. (Like every verb that reads today, it may refresh
  the KB's index; that ends with
  [readers do not write](2026-12-24-readers-do-not-write.md).)
- **Measured:** on a scratch KB (a plan of six steps with a splice, a
  stale and a failed gate, 2,000 files in the gates' scope), `kb plan
  status --gates` took 18 to 21 ms as a whole process with
  v0.6.0-dev.91.4, and the fold alone (`kb runs --plan`) 13 ms.
- **When a read is slow** (more than a fifth of a second), the screen
  first draws the fold alone, with the current step's gates as `judging`,
  and the judged frame when it comes.
- **Every judged word has its time.** The last row says `judged
  14:02:07`.

## While a turn runs

The screen can be open while the agent works. It reads again:

1. when a `kb` or a `run` call of the session ends (the post-tool site
   sees it);
2. when a turn ends;
3. on `r`;
4. once a second while it is open, if the names of the files in the
   run's `plan/` folder changed. That is a listing, no file is read, and
   it is how another session's write is seen.

It never judges again on a clock alone. So a `stale` word can be older
than the last edit of a file, and the time on the last row says how old.
A row that did not change is not drawn again, and a value that changes
moves no other start (the kernel's `Still`).

A box that needs the operator (a question, an approval, a claim) behaves
over this screen as it does over `/usage`.

## What the operator may do

| Key | Does |
|---|---|
| up, down, `j`, `k`, page keys | move; the window follows (`window::follow`) |
| Enter | opens what the row names, in the pager: a gate's receipt or statement, a step's done or skip record, a later step's template snapshot |
| `r` | reads again |
| Esc, `q` | leaves |

Nothing else. In particular the screen does not advance, skip, splice,
revise or repin, and it does not run, attest or waive a gate. It shows the
plan's own `next:` line as text.

- **Running a gate from the screen** would be a command started with
  nobody's call behind it: a new entrance to the authority. The agent's
  own `run` and the operator's shell have one already.
- **A skip by the operator** from the screen would be a true `--by`, and
  it may come later. It is not in this RFC: the first version writes
  nothing, so there is nothing to get wrong.

Opening the screen costs no request, the agent is not told and sees
nothing, and the session's journal gets no line.

## With no plan

| | The screen says |
|---|---|
| The session has no run | `this session has no run` |
| The run has no plan | `this run has no plan: it owes every gate defined for the repository`, and the templates the KB and the repository hold (name, description, number of steps), with `writfold kb plan set NAME` as text |
| Every step is closed | the list, and the plan's word |

The prompt line's `/kb` runs only verbs that read, so the screen names
the shell's command and sets nothing.

## The goal on the screen

- **Today** (step 0 to 4 of the goal): the goal's row stands over the
  list as the status line has it. No sentence joins the two. For `/goal
  gates` the screen may say `reads this plan's gates, not its steps`.
- **With `/goal plan`** (the amendment for #1646): one sentence from the
  goal's own verdict, the function the stop asks, so the screen cannot
  say another thing than the stop does: `reached when every step is done
  on a passing check and none is skipped`; with a step owed, the step;
  with a step skipped, attested or waived, `the agent asks you when every
  step is closed`, and those steps marked. It never says `reached when
  every step is closed`: a skip closes a step.

## Layout

The screen measures its texts and asks `writfold-cells`:

| Part | Function | Law |
|---|---|---|
| The columns (mark and name, state, gates) | `table::columns` | Aligned, Within, Still |
| A row's parts, and which give way on a narrow terminal | `row::place` | Apart, Stays, Gives way in order |
| A long step name or gate list | `cut::keep`; a name is cut at its start, so the step's own name stays | Whole or marked |
| The scrolled list | `window::follow`; on opening the focus is the current step | In the window |

The indent is two cells a level and four levels at most
(`plan::MAX_DEPTH`), so the name's column has a known least width. From
140 columns the mocks put the open step beside the list; below 60 columns
the gates' column gives way first.

`row::place` and `cut::keep` come with
[#1400](https://github.com/writfold-dev/writfold/issues/1400).
`table::columns` and `window::follow` are the layout RFC's step C4, "a
screen at a time": this screen is their first user, and they are proved
in the cells' proof project with it. If the layout RFC's stop rule ends
the proofs after C3, the screen is laid by the view's present list and
the frame checker of
[#1399](https://github.com/writfold-dev/writfold/issues/1399) covers it.

## Proof obligations

No kernel and no law of its own. What holds it:

- **It says what `plan status` says.** A test over every golden fixture
  of the plan's tests: the screen's rows carry the step paths, standings,
  flags and gate words of `plan status --gates --json`, in its order, and
  no other.
- **It writes nothing.** A test opens the screen on a fixture, sends
  every key it knows, and compares the KB's tree (the index aside), the
  run's folder and the session's journal with what they were.
- **It costs no request.** The same test counts requests.
- **The frame checker** (#1399) over the screen, at widths 20 to 200, in
  every state of the fixtures, plain and ASCII.
- **The goal's sentence** is `goal::plan::verdict`'s: one test for each
  verdict, comparing the screen's sentence with the stop's note.
- **A read is off the keys.** A test with a look that blocks: the keys
  still move the focus.

## Alternatives

- **A graph of boxes and arrows.** There is one spine. Arrows would cost
  cells and say nothing the order does not say.
- **The steps as rows of the status line, always there.** The goal's row
  carries the place, and `kb resume` the line. A plan of 25 steps does
  not fit under a prompt.
- **Acting from the screen** (advance, run a gate). See above: it would
  be a writer and an entrance. The first version is a reader.
- **Agents and tasks on the steps.** See above: it needs a record that
  nothing else wants.
- **A page in a browser.** The operator is in the terminal, and the plan
  changes while they look.
- **A judgment on a clock.** It would hash the scope every few seconds
  for a word the last row already dates.

## Steps

| Step | What | Depends on | Release |
|---|---|---|---|
| S1, [#1654](https://github.com/writfold-dev/writfold/issues/1654) | `/show-plan`: the read, the list, the keys, the pager, the states with no plan | #1400; `table::columns` and `window::follow` come with it | proposed: v0.6.0-dev.92 |
| S2, [#1655](https://github.com/writfold-dev/writfold/issues/1655) | It follows the plan while a turn runs: the four moments above | S1 | proposed: v0.6.0-dev.92.1 |
| S3 | The goal's sentence under `/goal plan` | S1, and [#1652](https://github.com/writfold-dev/writfold/issues/1652) | with it |

## Left open

Each has a default, so nothing waits:

1. **The name.** `plan` is also the word for the provider's plan on the
   status line. Default: `/show-plan`, as asked, and the screen's title
   says `the run's plan`.
2. **Read only.** Default: yes. A skip by the operator may come later.
3. **A band with the session's agents and tasks under the list.**
   Default: no.
4. **Laid by cells' C4 functions, proved with this screen.** Default:
   yes, if the layout RFC's stop rule lets C4 start; otherwise the
   present list and the checker.

## Decision log

- 2026-12-26: drafted. The screen is a drawing of `plan status --gates`;
  read only; nothing hangs on the spine; no branching; no kernel of its
  own.
