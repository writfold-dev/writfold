# Working, waiting, idle

A proposal of 25 December 2026, not built: one word on the status line says whether the agent works, waits or is idle, and the rows under it say what runs in the background. It comes from field experience: a session that has nothing left to do but to wait for checks looks the same as one that has finished. It joins the rows of [#950](https://github.com/writfold-dev/writfold/issues/950) and the rules of [background tasks](../rfcs/2026-12-23-background-tasks.md), and adds a third kind of row, a watch: a job outside this machine whose end wakes the agent. [One picture](waiting/onepage.svg) shows the main frames and the three styles that were compared. This page says how it looks; the behaviour is designed apart from it, and where that design and a picture differ, the design wins.

**Recommended: style A, a word and one phrase**, in the middle column of the third row, where today only the end of the keys reaches.

- **It has a place that already means this.** The middle column says how the session runs: the mode, the model, and now the state. It has the form of the mode over it, a coloured word and a few dim ones, in the same cells.
- **One number at most.** The rows right under the line name the kinds, so the line does not count them again. That is the rule of [statusline.md](statusline.md), and it holds.
- **Each word says whose move it is.** That is what the operator wants to know from across the room.
- **With nothing beside the turn there is no word**, and the line is the one of today, cell for cell.

**The words**

| Word | Tone | Means | The phrase |
|---|---|---|---|
| `working` | `Amber`, as a call that runs | A model is at work, main or a child. Nothing to do | `3 running`: all that runs beside main |
| `waiting` | `Host`, as what Writfold will do by itself | No model is at work. It goes on by itself when something ends | `for 2 jobs`, or the one by its name: `for watch 2` |
| `asking` | `Warn`, as a box that stops you | It cannot go on without your answer | `3 running` |
| `idle` | `Dim` | Nothing happens until you type, though something may run | `1 running`, `1 to tell with your prompt` |
| none | | Nothing runs beside main; the working line or the box says the rest | |

A dev server that nobody waits for makes a session `idle`, not `waiting`. So does a job that will no longer wake the agent.

**The signs that were asked for**, and what stands for each. No sign is new: a gear, a cloud, an hourglass and an emoji take one cell in one terminal and two in the next, and would move the columns after them.

| Asked for | Here |
|---|---|
| running, agents, external, each with a count | one number on the line; a row for each, named `reviewer`, `task 1`, `watch 1` |
| waiting | the word `waiting` and what for |
| ready, the agent has not looked yet | `1 to tell with your prompt`. While a turn runs or a wake is allowed the agent is told at once, so there is nothing to count |
| idle | the word `idle` while something runs, else no word |

**The rows** are one table of three kinds, in this order: agents, tasks, watches.

| Column | Agent | Task | Watch |
|---|---|---|---|
| Sign | as today | `○` runs, `●` ended with exit 0 or stopped, `✗` failed | the same, and `✓` where the outside service said that it passed |
| Name | `reviewer` | `task 1` | `watch 1` |
| State, 14 cells | `working`, `waiting`, `asks you` | `running`, `exit 101`, `stopped by you` | `9 of 16 done`, `passed`, `2 failed`, `stopped by you` |
| What | the call that runs | the command | what is watched |
| How long | seconds, as today | whole minutes | whole minutes |
| How much | requests and tokens | lines | empty |

The state stands before the what, so the eye goes from the name to the state in one step, and a cut takes the end of the what. Where the what would have fewer than ten cells the state has no column: it leads the words (`9 of 16 · PR 41 checks`), and an agent’s row has its call alone, unless it asks you. A list of agents alone stays as it is built, without this column.

**Widths**

| Width | The word | The keys beside it |
|---|---|---|
| 96 and more | the middle column | `esc`, `↓ list` |
| 80 to 95 | the middle column; `1 to tell` in place of the long phrase | `esc`, `↓ list` |
| 60 to 79 | the 20th cell, in place of the second key, without `for`; in the place for news while a box, a list or a stop has the keys | `esc` |
| 40 to 59 | the place for news, after what is owed or low and before an update | `esc` |
| fewer than 14 rows | the middle column; below 80 the place for news | `esc`, and `↓ list` from 80 |

`↓ list` is today’s `↓ agents` under a name that holds for all three kinds. While the word stands it is the only key beside `esc`, so there is room before the word; `shift+tab` and `ctrl+o` still act and are in `/help`.

**What the pictures assume**, and what the [behaviour design](../rfcs/2026-12-23-background-tasks.md#the-pictures) decided on 25 December 2026. Where a line says changed, the frames still show the assumption and follow when this is built.

| # | Assumed here | Where it shows | Decided |
|---|---|---|---|
| 1 | The agent starts a watch with a call, here named `Watch`. It returns at once and does not hold the turn open. Watches are numbered from 1 in a session, apart from tasks | [step 1](#step1) | **Changed.** No `Watch` call and no third kind: `run` with `background` and `"wake": true`. One numbering and a task's limits; the rows are agents, then tasks |
| 2 | A watch knows a count of parts (`9 of 16`) and how it ended (`passed`, `2 failed`). It ends when all parts have ended, not at the first failure | [step 5](#step5), [opened](#opened) | **Changed.** No count of parts and no `passed` or `2 failed`. The state is `running` or the exit, and the task's last line of output stands where the count was |
| 3 | The end of a watch wakes the agent under the rules a task has: only when no turn runs, at most three times after your last prompt, tasks and watches counted together, never after a stop. When several end together it is one wake | [step 4](#step4) | Kept, with a new count: a wake for a wait started in a turn you began is not counted; three for waits started in woken turns |
| 4 | The harness knows which tasks are waited for, so a server does not make the session `waiting`. How is open: the agent may say it when it starts the task. A watch is always waited for | [style A](#stylea), [the words](#words) | Kept: the mark `wake`, given at the start; a task without it is not waited for |
| 5 | The first row of a woken turn is the host’s and names what ended. The dim row under it counts the wakes | [step 4](#step4), [ASCII](#ascii) | Kept. The count is shown for counted wakes only |
| 6 | A job that ends while you type wakes the agent all the same; the draft stays. Sending it sets the count of wakes back to nothing and ends no watch | [typing](#typing) | **Changed in its first half.** The wake waits while a key came within the last 60 seconds (`waiting · goes on when you pause or send`); then the agent is woken and the draft is not touched |
| 7 | After the last wake nothing starts by itself; what ends is told once, with your next prompt | [the last wake](#lastwake) | Kept. **The word there is `held`**, in the tone of what is owed, with the reason and what to do; `idle` is for an unmarked task with nothing owed |
| 8 | A row that ended stays until your next prompt | [step 7](#step7), [the last wake](#lastwake) | Kept |
| 9 | `x` then `y` on a watch ends the watching only. The outside job goes on, and the agent is not woken for it | [stopping](#stopping) | Kept |
| 10 | `esc` while it waits does what it does at an idle prompt: it ends no watch | [step 3](#step3) | Kept |
| 11 | A list of the three kinds shows up to eight rows before it folds, where the terminal has 30 rows or more; else four, as today | [rows](#rows) | Kept |
| 12 | How long is an age in whole minutes, as [#950](https://github.com/writfold-dev/writfold/issues/950) says and [statusline.md](statusline.md) draws. [status.md](status.md) and [language.md](language.md) still say a time of day | [rows](#rows) | Kept |
| 13 | With fewer than 14 rows the list is not shown until `↓` | [short](#short) | Kept |

**What changes when this is accepted**: [language.md](language.md) says that the status line does not say what the session is doing. It would say so while something runs beside main, and only then. [palette.md](palette.md) gets one more use for `Amber`, `Host` and `Warn`.

**Open in the look**

- In a plain turn, with nothing beside it, the working line over the prompt says that it works and the status line has no word. The word could stand there too; it would cost the names of two keys in every turn.
- `waiting` has the periwinkle of the mode `confirm`, two rows over it. The words and the rows differ, but at the edge of the eye they are one colour.

The project, the pull requests, the commands and all figures are examples.

Generated by [`render.py`](render.py) from [`src/waiting.txt`](src/waiting.txt); do not edit the SVGs.

| Screen | State |
|---|---|
| [Style A, a word and one phrase: recommended](#stylea) | planned |
| [Style B, a count for each kind](#styleb) | planned |
| [Style C, counts in fixed cells](#stylec) | planned |
| [The four words](#words) | planned |
| [It opens two pull requests and watches their checks](#step1) | planned |
| [It goes on with other work](#step2) | planned |
| [Nothing is left to do, so it waits](#step3) | planned |
| [One ends well, and it wakes by itself](#step4) | planned |
| [The other fails, and it wakes again](#step5) | planned |
| [It waits for the one that is left](#step6) | planned |
| [Everything is done: your move](#step7) | planned |
| [Agents, tasks and watches in one table](#rows) | planned |
| [The focus on a watch](#focus) | planned |
| [A watch, opened](#opened) | planned |
| [Stopping one](#stopping) | planned |
| [You type while it waits](#typing) | planned |
| [It asks while others run](#asking) | planned |
| [After the last wake](#lastwake) | planned |
| [Nothing runs beside it](#nothing) | planned |
| [At eighty columns](#eighty) | planned |
| [At sixty columns](#sixty) | planned |
| [At forty columns](#forty) | planned |
| [Without colour, in ASCII](#ascii) | planned |
| [Without colour, in ASCII, at sixty columns](#ascii60) | planned |
| [A short terminal](#short) | planned |
| [A short terminal, at sixty columns](#short60) | planned |

<a id="stylea"></a>
## Style A, a word and one phrase: recommended

**Planned.** A proposal. Drawn at 119 columns.

The word is in the column that says how it runs, under the mode and the model, and it has their form: a coloured word, then a few dim ones. The phrase says one thing only: how much runs, or what it waits for. The kinds are named by the rows right under it.

![Style A, a word and one phrase: recommended](waiting/stylea.svg)

<a id="styleb"></a>
## Style B, a count for each kind

**Planned.** For comparison. Drawn at 119 columns.

The same word, then every count that is not zero. The rows under it say the same again, a count moves when the one before it goes, and below 96 columns there is no room for more than one.

![Style B, a count for each kind](waiting/styleb.svg)

<a id="stylec"></a>
## Style C, counts in fixed cells

**Planned.** For comparison. Drawn at 119 columns.

Every kind has its cells, so nothing moves. But zeros are always there to be read, the column is full to its last cell, and three numbers pull the eye away from the word.

![Style C, counts in fixed cells](waiting/stylec.svg)

<a id="words"></a>
## The four words

**Planned.** A proposal. Drawn at 119 columns.

Each word says whose move it is. Working: a model is at work, nothing to do. Waiting: nobody is at work and it goes on by itself. Asking: it cannot go on without your answer. Idle: nothing happens until you type. The first three have a tone, idle is dim.

![The four words](waiting/words.svg)

<a id="step1"></a>
## It opens two pull requests and watches their checks

**Planned.** A proposal. Drawn at 119 columns.

A watch is a call like any other. It returns at once, and its row stands under the line from then on.

![It opens two pull requests and watches their checks](waiting/step1.svg)

<a id="step2"></a>
## It goes on with other work

**Planned.** A proposal. Drawn at 119 columns.

The word stays, the number becomes three. The new row is a task, on this machine, so it stands before the watches. Nothing else on the line has moved.

![It goes on with other work](waiting/step2.svg)

<a id="step3"></a>
## Nothing is left to do, so it waits

**Planned.** A proposal. Drawn at 119 columns.

The turn has ended and the prompt is free. The word turns to waiting, in the tone of what Writfold does by itself. The task ended during the turn and was told then; its row stays until your next prompt.

![Nothing is left to do, so it waits](waiting/step3.svg)

<a id="step4"></a>
## One ends well, and it wakes by itself

**Planned.** A proposal. Drawn at 119 columns.

The first row of the turn is the host’s, with its sign and in its tone, and never on the band of a message you sent. The dim row says how often this has happened since you last spoke.

![One ends well, and it wakes by itself](waiting/step4.svg)

<a id="step5"></a>
## The other fails, and it wakes again

**Planned.** A proposal. Drawn at 119 columns.

The red is on the row and in the words. On the line nothing is red: a failed check is work for the agent, not for you. It reads the log, repairs the cause and watches again.

![The other fails, and it wakes again](waiting/step5.svg)

<a id="step6"></a>
## It waits for the one that is left

**Planned.** A proposal. Drawn at 119 columns.

With one thing to wait for the phrase names it, by the name its row has.

![It waits for the one that is left](waiting/step6.svg)

<a id="step7"></a>
## Everything is done: your move

**Planned.** A proposal. Drawn at 119 columns.

Nothing runs, so the word is gone and the line is the one of today. The rows of what ended stay until your next prompt, so whoever comes back sees what happened.

![Everything is done: your move](waiting/step7.svg)

<a id="rows"></a>
## Agents, tasks and watches in one table

**Planned.** A proposal. Drawn at 119 columns.

One list, three kinds, always in this order: agents, tasks on this machine, jobs outside it. Read across: who, what, its state, how long, how much. Each has one column, so one look down the state column finds the row that failed.

![Agents, tasks and watches in one table](waiting/rows.svg)

<a id="focus"></a>
## The focus on a watch

**Planned.** A proposal. Drawn at 119 columns.

↓ enters the list and ↑ ↓ move through all three kinds. The keys are those of the agent list; the word stays where it is.

![The focus on a watch](waiting/focus.svg)

<a id="opened"></a>
## A watch, opened

**Planned.** A proposal. Drawn at 119 columns.

Enter opens it as it opens an agent. The first row is where you are, the second how fresh this is. Then each check with its own words, the failed first, then what runs, then what ended well.

![A watch, opened](waiting/opened.svg)

<a id="stopping"></a>
## Stopping one

**Planned.** A proposal. Drawn at 119 columns.

x asks, y stops, as for an agent. For a watch only the watching ends: the job is not ours, and the row says that it goes on. What a stop ends was fixed when x was pressed.

![Stopping one](waiting/stopping.svg)

<a id="typing"></a>
## You type while it waits

**Planned.** A proposal. Drawn at 119 columns.

The prompt is yours at any time. If a job ends while you type, the turn starts above and the draft stays as it is, with its cursor. What you send then is a message to a running turn, as today.

![You type while it waits](waiting/typing.svg)

<a id="asking"></a>
## It asks while others run

**Planned.** A proposal. Drawn at 119 columns.

The box wins: it is large, it stands where you type and it has the only filled word on the screen. The line and the row of the child say the same in yellow. What runs beside it is dim and changes nothing about that.

![It asks while others run](waiting/asking.svg)

<a id="lastwake"></a>
## After the last wake

**Planned.** A proposal. Drawn at 119 columns.

It does not go on by itself any more, so the word is idle and not waiting, although a job still runs. One row says why, in the tone of the host. What ends now is counted on the line and goes with your next prompt.

![After the last wake](waiting/lastwake.svg)

<a id="nothing"></a>
## Nothing runs beside it

**Planned.** A proposal. Drawn at 119 columns.

Without a child, a task or a watch the line has no new part, idle or in a turn, and has all its keys. In a turn the working line over the prompt says that it works.

![Nothing runs beside it](waiting/nothing.svg)

<a id="eighty"></a>
## At eighty columns

**Planned.** A proposal. Drawn at 80 columns.

The word keeps the middle column. Its words are short enough to need no other form here; of the keys, esc and the one for the list stay.

![At eighty columns](waiting/eighty.svg)

<a id="sixty"></a>
## At sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The middle column is gone, so the word takes the place of the second key and loses its “for”. In the rows the state leads the words, so a cut never takes it.

![At sixty columns](waiting/sixty.svg)

<a id="forty"></a>
## At forty columns

**Planned.** A proposal. Drawn at 40 columns.

Only one place is free, the one for news. The word stands there, after what is owed or low. A row keeps its name, its state and how long.

![At forty columns](waiting/forty.svg)

<a id="ascii"></a>
## Without colour, in ASCII

**Planned.** A proposal. `NO_COLOR` with `WRITFOLD_ASCII=1`. Drawn at 119 columns.

The word and its place say it, so no sign is needed. Every sign in the rows has its letter already.

![Without colour, in ASCII](waiting/ascii.svg)

<a id="ascii60"></a>
## Without colour, in ASCII, at sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The same words in the same places.

![Without colour, in ASCII, at sixty columns](waiting/ascii60.svg)

<a id="short"></a>
## A short terminal

**Planned.** A proposal. Fewer than 14 rows, where the line is one row. Drawn at 119 columns.

The rows of the list have no room, so here the number on the line is all there is. The key opens the list.

![A short terminal](waiting/short.svg)

<a id="short60"></a>
## A short terminal, at sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The word stands in the place for news.

![A short terminal, at sixty columns](waiting/short60.svg)
