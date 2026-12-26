---
rfc: "2026-12-26-the-plan-on-a-screen"
title: "The plan on a screen: `/show-plan` draws what `plan status` says, read only, and follows the plan while a turn runs"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/1653"
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The plan on a screen

Accepted under the standing approval, for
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
- **Its read stores nothing.** It answers from the KB's stored index as
  it is, takes no lock the agent's verbs want, and says how old that
  index is.
- **It ends up laid by the layout kernel's cells**
  ([RFC](2026-12-24-layout-kernel.md)): one list of column starts for all
  rows, a window that keeps the current step in view, and cut marks. The
  first version is laid by the view's present list, and the kernel's
  step for screens lays it again.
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
| Under `/goal plan` (accepted, not built): what reaches it, and what the plan says to it now | `goal::plan::verdict`, the function the stop asks |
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

- **One read, in the process,** on the reader's thread: what `plan
  status --gates --json` answers, asked of `writfold-kb` directly. The
  keys never wait for it.
- **It judges, and it runs nothing.** A read compares receipts with the
  present bytes, as `plan status` does. No gate's command runs and no run
  record is written.
- **It does not refresh the KB's index** (next section). It answers from
  the stored index as it is and says how far behind that is.
- **Measured:** on a scratch KB (a plan of six steps with a splice, a
  stale and a failed gate, 2,000 files in the gates' scope), `kb plan
  status --gates` took 18 to 21 ms as a whole process with
  v0.6.0-dev.91.4, and the fold alone (`kb runs --plan`) 13 ms.
- **When a read is slow** (more than a fifth of a second), the screen
  first draws the fold alone, with the current step's gates as `judging`,
  and the judged frame when it comes.
- **Every judged word has its time.** The last row says `judged
  14:02:07`, and beside it how old the index is when it is behind.

## A read beside a turn that writes

Today every verb that reads, `plan status` included, first brings the
KB's index to the present state and stores that
([readers do not write](2026-12-24-readers-do-not-write.md) ends it for
hooks first and commands second). A screen that reads again while the
agent works would do so beside the agent's own `kb` calls. What that
means, from the code and a measurement:

- **It does not take the KB's write lock.** That lock (`kb-write.lock`,
  `write/atomic.rs`) is taken by the verbs that write KB files: `plan
  advance`, `checkpoint`, `gate run`. A read never asks for it, so a read
  cannot hold a verb's write of a file back.
- **It does write the index, and holds the index's own lock for it.**
  The refresh is one immediate transaction on the index's SQLite file
  (`index/refresh.rs`), held while the changed files are read and
  derived and until the commit. Other readers go on reading meanwhile;
  only the commit shuts them out. Another process that wants to refresh
  meanwhile waits half a second (`index/busy.rs`) and then answers from
  the stored index as `index=behind:N`.
- **Measured, with a writer beside it** (v0.6.0-dev.91.4, a scratch KB,
  `kb checkpoint` as the writer, `kb plan status --gates` as the reader,
  each a whole process timed on its own):

  | Case | Reader | Writer |
  |---|---|---|
  | The usual one: each write changes one file (40 writes, readers in a loop) | median 22 to 24 ms; 239 of 241 reads found the index fresh and stored nothing | median 27 ms alone, 28 ms beside three readers; most 35 |
  | 24,000 small committed files under the KB, index fresh | 88 to 100 ms | 91 to 95 ms |
  | The same after a change of commit that changes all of them, each alone | 725 to 915 ms, and it stores the refresh; the write lock is held for 660 to 730 ms of that, and readers are shut out for 2 ms at the commit | 825 to 1,328 ms: it does the refresh itself |
  | The same, the writer started 200 ms after the reader | 925 and 931 ms, as alone | 1,001 and 1,005 ms against 91 with the index fresh: its own look at the change, and two waits of up to half a second |
  | The same, the writer started 700 ms after the reader | 920 and 924 ms | 489 and 491 ms |
  | The write lock held by a third process for 3 s, index fresh | 206 ms, as with the lock free | 809 to 819 ms against 458 ms with the lock free, and it answers `index=behind:1` |

  The writer's wait has a bound, and it is two waits of half a second:
  a verb that writes opens the index before its write and again after
  it.
- **So: yes, it can make the agent wait, about a second at most.** In
  the usual case there is nothing to wait for: the agent's own verb has
  refreshed the index before the screen reads, and the screen stores
  nothing. After a large change (a pull, a change of branch) the first
  to read does the refresh. If that is the screen, the agent's verb
  waits behind it, up to twice half a second, and may then answer
  `index=behind`, with its own write not yet in the index. Against doing
  the refresh itself the agent loses nothing. But then it is a screen on
  a clock that takes a lock the agent's verb wants, and a screen that
  says `read only` writes a shared file. None of that is needed to draw
  a plan.
- **The rule: the screen's read stores nothing.** It opens the stored
  index as a hook's read does (`index::peek`: no refresh, no write
  transaction, half a second at most for a commit in flight). The plan's
  events are files and are read as files; a gate is judged from its
  receipts and the present bytes. The run's record, the premises and the
  KB's digest are the stored index's.
- **It says how old the index is.** When files differ from the stored
  index, the last row says so: `judged 14:02:07 · index 3 files behind`.
  When the index is being built, or a commit in flight does not end
  within the half second, an open screen keeps its frame and the last
  row says `index busy`; a screen that is opening draws the fold from
  the run's folder, with the words that need the index as `not judged`.
  The next read tries again. The agent's next `kb` verb refreshes the
  index, as it does today, and the read that follows that call (the
  first of the moments below) finds it fresh.
- **In `writfold-kb`** this is one option of the request, "the stored
  index only", honoured where a session is opened. It adds no verb and
  no flag for the model. When readers do not write lands, it is what
  every read does and the option goes.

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

That is where the screen ends up, in two moves. **S1 is laid by the
view's present list**, as `/usage` is, over the view's module `cells`
([#1398](https://github.com/writfold-dev/writfold/issues/1398)), so that it waits for no proof. `row::place` and `cut::keep`
come with [#1400](https://github.com/writfold-dev/writfold/issues/1400); `table::columns` and `window::follow` are the
layout RFC's step C4, "a screen at a time", with this screen as their
first user, proved in the cells' proof project. **C4 lays the screen
again**, as #1400 lays the status line again, and from then the screen
adds up no cells of its own. The frame checker of [#1399](https://github.com/writfold-dev/writfold/issues/1399) covers it
from the day it exists; until then one test of this screen says the
same.

## Proof obligations

No kernel and no law of its own. What holds it:

- **It says what `plan status` says.** A test over every golden fixture
  of the plan's tests: the screen's rows carry the step paths, standings,
  flags and gate words of `plan status --gates --json`, in its order, and
  no other.
- **It writes nothing.** A test opens the screen on a fixture, sends
  every key it knows, and compares the KB's tree, the run's folder, the
  session's journal, and the index's file and pointer with what they
  were. The same with a KB that moved since the index was stored: the
  index is unchanged and the last row says how many files it is behind.
- **It costs no request.** The same test counts requests.
- **The frame checker** (#1399) over the screen, at widths 20 to 200, in
  every state of the fixtures, plain and ASCII. Until it exists, one test
  of this screen: no row wider than the width, no control character in a
  row.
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
| S1, [#1654](https://github.com/writfold-dev/writfold/issues/1654) | `/show-plan`: the read that stores nothing, the list, the keys, the pager, the states with no plan | the view's `cells` ([#1398](https://github.com/writfold-dev/writfold/issues/1398)) | v0.6.0-dev.91.7.3 |
| S2, [#1655](https://github.com/writfold-dev/writfold/issues/1655) | It follows the plan while a turn runs: the four moments above | S1 | v0.6.0-dev.91.7.3 |
| S3 | The goal's sentence under `/goal plan` | S1, and [#1652](https://github.com/writfold-dev/writfold/issues/1652) | with it, v0.6.0-dev.92 |
| Later | Laid by `table::columns` and `window::follow` | the layout RFC's step C4 ([#1397](https://github.com/writfold-dev/writfold/issues/1397)) | with C4 |

The releases are the milestones of the issues on the day of acceptance;
where they move, the issue holds.

## Decided

Under the standing approval, with the defaults of the draft:

1. **The name** is `/show-plan`, and the screen's title says `the run's
   plan`, since `plan` on the status line is the provider's plan.
2. **Read only.** A skip by the operator may come later, as a design of
   its own.
3. **No band** with the session's agents and tasks under the list.
4. **The layout** is the view's present list now, and the cells' C4
   functions when that step comes.
5. **The screen's read stores nothing** and says how old its index is.
   (Decided on review, from the measurement above.)

## Decision log

- 2026-12-26: drafted. The screen is a drawing of `plan status --gates`;
  read only; nothing hangs on the spine; no branching; no kernel of its
  own.
- 2026-12-26: on review, measured a reader beside a writer. A read takes
  no KB write lock, but it stores the index's refresh under the index's
  own lock, and a writer that comes meanwhile waits for it. The screen's
  read stores nothing and dates its index.
- 2026-12-26: the figures of that measurement corrected. The first ones
  said a writer waited 1.3 seconds behind a reader's refresh. That was
  wrong twice: the reader's end was read only after the writer had
  returned, so the two seemed to end together, and the scratch tree held
  24,000 uncommitted files, so most of the writer's time was its own
  look at them. Timed apart on committed files, the writer's wait is
  bounded as designed, at two waits of half a second. The rule does not
  change.
- 2026-12-26: accepted under the standing approval. S1 is laid by the
  view's present list and needs no proved cell; C4 lays it again.
