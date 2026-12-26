# A goal

Mocks of 26 December 2026, not built: what `/goal` shows, from the command to the closing row, for [#460](https://github.com/writfold-dev/writfold/issues/460). The behaviour is in the accepted [goal RFC](https://github.com/writfold-dev/writfold/blob/rfc/goal/docs/rfcs/2026-12-26-a-goal-holds-the-session.md) ([#1599](https://github.com/writfold-dev/writfold/issues/1599)) and its steps [#1600](https://github.com/writfold-dev/writfold/issues/1600) to [#1604](https://github.com/writfold-dev/writfold/issues/1604); where a picture and the RFC differ in what happens, the RFC wins. [One picture](goal/overview.svg) shows the whole of it.

**The idea.** You state an end once. From then on one row over the status line says what the session holds to, one word says whose move it is, and the only thing that stops you is one question: is it reached?

**Decided on 26 December 2026**

- **[At work](#line): A, a row for the goal.** It is there only while a goal is open. It names the goal, and what is left stands under the same roof as the plan and the context. It costs the transcript one row; [B](#lineb), not chosen, saves that row and loses which goal it is.
- **[The claim](#claim): A, the box of every question**, opened on No, so Enter alone never ends the goal, and `1` only moves to Yes, as at the question for a folder: no single key ends it. The same places as today, and no new kind of box to build. [B](#claimb), not chosen, is shorter, but no single key answers it.

**Where things stand**

| What | Where | Sign without colour |
|---|---|---|
| The goal and what is left of its requests | a row of its own over the three rows of the status line, in their columns | the word `goal`, the number; `!` when low |
| Whose move it is | the third row, where the [waiting page](waiting.md) has it | `working`, `waiting`, `asking`, `held` |
| Why it stands | beside `held`, and in the row that closes the turn | the words |
| An early end | two rows in the transcript, the harness’s own | `◆`, `early end 2 of 8` |
| Reached or dropped | two rows in the transcript | `◆`, `Goal reached`, `Goal dropped` |

**Widths.** The goal’s words end in `…` before the column of what is left: 73 cells at 117 columns, 48 at 80, 28 at 60. Below 60 columns, and with fewer than 14 rows, the row is not shown: the word stands in the place for news, and `/goal` says the rest. No other row moves, because the row is added on top.

**The title and the bell** are those of [#1589](https://github.com/writfold-dev/writfold/issues/1589): `harbor · working`, now also `waiting` and `held`. The goal’s words are not in the title: a title is short, and other programs show it.

**Other words than the RFC’s.** The RFC’s words are right for a builder; some read badly for a person. The pictures have the words on the right. Nothing else about the behaviour changes. The RFC and its issues have taken these words over, and what the second table assumes.

| The RFC | Drawn here | Why |
|---|---|---|
| `/goal end` | `/goal drop` | The goal is itself called the end, so `/goal end` reads as “the end is reached”, which is `/goal done`. `/work drop` is the word the product has |
| `end` in the box | `goal` | The same |
| 300 model requests, for every turn until it is reached | 300 model requests in all, however many turns it takes | The first can be read as 300 for each turn |
| It changes nothing that is asked or refused | What the agent may do does not change | Says it from your side |
| the model | the agent | What the other boxes and rows say |
| `held: allowance` | `held  out of requests` | The words of the closing row of [#1581](https://github.com/writfold-dev/writfold/issues/1581) |
| `held: ended early` | `held  ended early, 8 times` | Says how often it tried |
| `held: stopped`, `failed`, `declined` | `stopped by you`, `a request failed`, `prompt refused` | Who or what did it; the closing rows say it so |
| `held: withheld` | `a result was not recorded` | `withheld` says nothing to an operator |
| `held: resumed`, `unwoken` | `opened again`, `nothing wakes it` | The same |
| `these three are merged · 212 of 300 left` in a sentence | the same parts in columns | A dotted row moves when a value changes; the status line has none since [#1380](https://github.com/writfold-dev/writfold/issues/1380) |
| `no, go on` with a line to type | `No, go on` and `No, because …` | A line of its own that begins with No cannot be read as a yes |
| a refused stop as `✗ refused at stop` | `◆ Goal still open: the agent goes on` | Nothing failed, and there is nothing for you to do |
| `/goal more N goes on` | `/goal more 100 goes on` | A command that can be typed as it stands |

**What the RFC does not say and the pictures assume**

| # | Assumed here | Where |
|---|---|---|
| 1 | The claim’s box opens on No (decided, see above). Other questions open on their first answer, which is here the one that ends the goal | [the claim](#claim) |
| 2 | The number typed after `r` is taken with Enter and Esc goes back to the one before | [the box](#set) |
| 3 | The row of an early end counts them, and names the call that failed or came after the check | [an early end](#early) |
| 4 | The row that closes a goal says how many requests it took | [reached](#reached) |
| 5 | `/goal more` names 100 wherever it is offered | [out of requests](#spent) |

**What changes when this is accepted**: [statusline.md](statusline.md) and [language.md](language.md) (a fourth row while a goal is open, and the word), and [waiting.md](waiting.md) (the reasons of `held`). No new tone and no new sign.

The project, the pull requests, the commands and all figures are examples.

Generated by [`render.py`](render.py) from [`src/goal.txt`](src/goal.txt); do not edit the SVGs.

| Screen | State |
|---|---|
| [/goal with words](#set) | planned |
| [/goal with words, at eighty columns](#set80) | planned |
| [/goal with words, at sixty columns](#set60) | planned |
| [/goal until a command passes](#until) | planned |
| [What the first step shows](#step0) | planned |
| [At work, A: a row for the goal (chosen)](#line) | planned |
| [At work, A: a row for the goal, at eighty columns](#line80) | planned |
| [At work, A: a row for the goal, at sixty columns](#line60) | planned |
| [At work, B, not chosen: no row for it](#lineb) | planned |
| [At work, B, not chosen: no row for it, at eighty columns](#lineb80) | planned |
| [At work, B, not chosen: no row for it, at sixty columns](#lineb60) | planned |
| [A question in between](#side) | planned |
| [An early end, refused](#early) | planned |
| [The agent says it is reached, A: the box of every question (chosen)](#claim) | planned |
| [The claim, A, at eighty columns](#claim80) | planned |
| [The claim, A, at sixty columns](#claim60) | planned |
| [The agent says it is reached, B, not chosen: two answers](#claimb) | planned |
| [The claim, B, not chosen, at eighty columns](#claimb80) | planned |
| [The claim, B, not chosen, at sixty columns](#claimb60) | planned |
| [After your answer](#answered) | planned |
| [Waiting for an outside job](#waits) | planned |
| [Out of requests](#spent) | planned |
| [Held, with the reason](#held) | planned |
| [Reached](#reached) | planned |
| [/goal alone](#show) | planned |

<a id="set"></a>
## /goal with words

**Planned.** The box and its two entrances: [#1600](https://github.com/writfold-dev/writfold/issues/1600). The bound in requests: [#1602](https://github.com/writfold-dev/writfold/issues/1602), step 2; step 0 has [another line there](#step0). Drawn at 117 columns.

Three facts, each on its own row: the goal in your words, what says that it is reached, and how much it may spend. Enter approves, because you typed the command yourself; Esc leaves everything as it was. While a turn runs the key reads `enter approve`, and that turn is held from then on.

![/goal with words](goal/set.svg)

On a light terminal with the light table of tones:

![/goal with words, on a light terminal with the light table](goal/set-paper.svg)

<a id="set80"></a>
## /goal with words, at eighty columns

**Planned.** As above. Drawn at 80 columns.

The same rows. Nothing wraps yet.

![/goal with words, at eighty columns](goal/set80.svg)

On a light terminal with the light table of tones:

![/goal with words, at eighty columns, on a light terminal with the light table](goal/set80-paper.svg)

<a id="set60"></a>
## /goal with words, at sixty columns

**Planned.** As above. Drawn at 60 columns.

A long value goes on under itself, so the names on the left stay in one column.

![/goal with words, at sixty columns](goal/set60.svg)

On a light terminal with the light table of tones:

![/goal with words, at sixty columns, on a light terminal with the light table](goal/set60-paper.svg)

<a id="until"></a>
## /goal until a command passes

**Planned.** The command as the check: [#1600](https://github.com/writfold-dev/writfold/issues/1600). The bound in requests: [#1602](https://github.com/writfold-dev/writfold/issues/1602), step 2; step 0 has [another line there](#step0). Drawn at 117 columns.

The command is shown whole, as in every box, because its exit is what ends the goal. The agent runs it as any other command, so your rules and your mode hold for it. With a command nobody has to be there at the end.

![/goal until a command passes](goal/until.svg)

On a light terminal with the light table of tones:

![/goal until a command passes, on a light terminal with the light table](goal/until-paper.svg)

<a id="step0"></a>
## What the first step shows

**Planned.** [#1600](https://github.com/writfold-dev/writfold/issues/1600), for v0.6.0-dev.91.7. Drawn at 117 columns.

Step 0 has no allowance of its own and no word for the state. So the box names today’s bound of early ends, the row of the goal has no number, and the third row keeps all its keys. Nothing moves when the later steps fill those places.

![What the first step shows](goal/step0.svg)

On a light terminal with the light table of tones:

![What the first step shows, on a light terminal with the light table](goal/step0-paper.svg)

<a id="line"></a>
## At work, A: a row for the goal (chosen)

**Planned.** The row of the goal: [#1600](https://github.com/writfold-dev/writfold/issues/1600). What is left: [#1602](https://github.com/writfold-dev/writfold/issues/1602). The word: [#1604](https://github.com/writfold-dev/writfold/issues/1604). The title is built with [#1589](https://github.com/writfold-dev/writfold/issues/1589). Drawn at 117 columns.

The goal stands over the three rows of today, right under the prompt, and only while it is open. Its words have the room of two columns; what is left stands in the column where the plan and the context say theirs, with the same meter and the same thresholds. The word `working` stands where the [waiting page](waiting.md) puts it. The title says whose move it is and no more, as today.

![At work, A: a row for the goal (chosen)](goal/line.svg)

On a light terminal with the light table of tones:

![At work, A: a row for the goal (chosen), on a light terminal with the light table](goal/line-paper.svg)

<a id="line80"></a>
## At work, A: a row for the goal, at eighty columns

**Planned.** The row of the goal: [#1600](https://github.com/writfold-dev/writfold/issues/1600). What is left: [#1602](https://github.com/writfold-dev/writfold/issues/1602). The word: [#1604](https://github.com/writfold-dev/writfold/issues/1604). The title is built with [#1589](https://github.com/writfold-dev/writfold/issues/1589). Drawn at 80 columns.

The meters go, as for the other two shares. The numbers keep their column.

![At work, A: a row for the goal, at eighty columns](goal/line80.svg)

On a light terminal with the light table of tones:

![At work, A: a row for the goal, at eighty columns, on a light terminal with the light table](goal/line80-paper.svg)

<a id="line60"></a>
## At work, A: a row for the goal, at sixty columns

**Planned.** The row of the goal: [#1600](https://github.com/writfold-dev/writfold/issues/1600). What is left: [#1602](https://github.com/writfold-dev/writfold/issues/1602). The word: [#1604](https://github.com/writfold-dev/writfold/issues/1604). The title is built with [#1589](https://github.com/writfold-dev/writfold/issues/1589). Drawn at 60 columns.

The words have 28 cells and end in `…` after that. The word takes the place of the second key.

![At work, A: a row for the goal, at sixty columns](goal/line60.svg)

On a light terminal with the light table of tones:

![At work, A: a row for the goal, at sixty columns, on a light terminal with the light table](goal/line60-paper.svg)

<a id="lineb"></a>
## At work, B, not chosen: no row for it

**Planned.** Not chosen, kept for comparison. Drawn at 117 columns.

The transcript keeps its row. But the line says only that there is a goal and not which one, and after an hour that is the question. The number is in a place where no other number stands.

![At work, B, not chosen: no row for it](goal/lineb.svg)

On a light terminal with the light table of tones:

![At work, B, not chosen: no row for it, on a light terminal with the light table](goal/lineb-paper.svg)

<a id="lineb80"></a>
## At work, B, not chosen: no row for it, at eighty columns

**Planned.** Not chosen, kept for comparison. Drawn at 80 columns.

The unit of the number has no room any more.

![At work, B, not chosen: no row for it, at eighty columns](goal/lineb80.svg)

<a id="lineb60"></a>
## At work, B, not chosen: no row for it, at sixty columns

**Planned.** Not chosen, kept for comparison. Drawn at 60 columns.

Nor has the number.

![At work, B, not chosen: no row for it, at sixty columns](goal/lineb60.svg)

<a id="side"></a>
## A question in between

**Planned.** The answer and the quiet row: [#1600](https://github.com/writfold-dev/writfold/issues/1600). What is left, and the count to 8: [#1602](https://github.com/writfold-dev/writfold/issues/1602); until then it is 2. The word: [#1604](https://github.com/writfold-dev/writfold/issues/1604). Drawn at 117 columns.

You ask, it answers, and it goes back to the work by itself. The answer ends as any answer; one quiet row of the harness says why the turn did not. The question spent from the goal’s requests: 212 were left, now 205.

![A question in between](goal/side.svg)

On a light terminal with the light table of tones:

![A question in between, on a light terminal with the light table](goal/side-paper.svg)

<a id="early"></a>
## An early end, refused

**Planned.** [#1600](https://github.com/writfold-dev/writfold/issues/1600). The count to 8: [#1602](https://github.com/writfold-dev/writfold/issues/1602); until then it is 2. Drawn at 117 columns.

The first row says what happens, the second why. It is a row of the harness (`◆`) and not a red refusal, because nothing went wrong and you have nothing to do. The note that the agent gets with it is under `ctrl+o`. The last case is the one refusal that is an owed step of the project, so it keeps its red sign and its `next:`.

![An early end, refused](goal/early.svg)

On a light terminal with the light table of tones:

![An early end, refused, on a light terminal with the light table](goal/early-paper.svg)

<a id="claim"></a>
## The agent says it is reached, A: the box of every question (chosen)

**Planned.** The box: [#1600](https://github.com/writfold-dev/writfold/issues/1600). What is left and the count of claims: [#1602](https://github.com/writfold-dev/writfold/issues/1602). The word: [#1604](https://github.com/writfold-dev/writfold/issues/1604). Drawn at 117 columns.

The question, the goal as you stated it, and the agent’s reason in its own words and marked so. The three rows stand where Yes, No and Other stand in every box. It opens on No: Enter alone never ends the goal. `1` only moves to Yes, as at the question for a folder, and Enter there gives the yes; `2` and `3` are the keys of every box. The third row begins with `No`, so nothing you type there can be taken for a yes. No request is spent while it waits.

![The agent says it is reached, A: the box of every question (chosen)](goal/claim.svg)

On a light terminal with the light table of tones:

![The agent says it is reached, A: the box of every question (chosen), on a light terminal with the light table](goal/claim-paper.svg)

<a id="claim80"></a>
## The claim, A, at eighty columns

**Planned.** The box: [#1600](https://github.com/writfold-dev/writfold/issues/1600). What is left and the count of claims: [#1602](https://github.com/writfold-dev/writfold/issues/1602). The word: [#1604](https://github.com/writfold-dev/writfold/issues/1604). Drawn at 80 columns.

The same rows.

![The claim, A, at eighty columns](goal/claim80.svg)

On a light terminal with the light table of tones:

![The claim, A, at eighty columns, on a light terminal with the light table](goal/claim80-paper.svg)

<a id="claim60"></a>
## The claim, A, at sixty columns

**Planned.** The box: [#1600](https://github.com/writfold-dev/writfold/issues/1600). What is left and the count of claims: [#1602](https://github.com/writfold-dev/writfold/issues/1602). The word: [#1604](https://github.com/writfold-dev/writfold/issues/1604). Drawn at 60 columns.

The reason goes on under itself.

![The claim, A, at sixty columns](goal/claim60.svg)

On a light terminal with the light table of tones:

![The claim, A, at sixty columns, on a light terminal with the light table](goal/claim60-paper.svg)

<a id="claimb"></a>
## The agent says it is reached, B, not chosen: two answers

**Planned.** Not chosen, kept for comparison. Drawn at 117 columns.

Two rows, and the line to type is on the No itself, as the design says it in words. It is shorter. But letters and digits are text as soon as it opens, so no key answers at once, and it is one more kind of box to learn and to build.

![The agent says it is reached, B, not chosen: two answers](goal/claimb.svg)

On a light terminal with the light table of tones:

![The agent says it is reached, B, not chosen: two answers, on a light terminal with the light table](goal/claimb-paper.svg)

<a id="claimb80"></a>
## The claim, B, not chosen, at eighty columns

**Planned.** Not chosen, kept for comparison. Drawn at 80 columns.

The same rows.

![The claim, B, not chosen, at eighty columns](goal/claimb80.svg)

<a id="claimb60"></a>
## The claim, B, not chosen, at sixty columns

**Planned.** Not chosen, kept for comparison. Drawn at 60 columns.

The same rows.

![The claim, B, not chosen, at sixty columns](goal/claimb60.svg)

<a id="answered"></a>
## After your answer

**Planned.** [#1600](https://github.com/writfold-dev/writfold/issues/1600); the numbers: [#1602](https://github.com/writfold-dev/writfold/issues/1602). Drawn at 117 columns.

The answer is the result of the call, as for any question. After a no the turn goes on with it; after a yes one row of the harness closes the goal. Esc gives no answer: the goal stays and the turn goes on.

![After your answer](goal/answered.svg)

On a light terminal with the light table of tones:

![After your answer, on a light terminal with the light table](goal/answered-paper.svg)

<a id="waits"></a>
## Waiting for an outside job

**Planned.** The word and the wake: [#1604](https://github.com/writfold-dev/writfold/issues/1604), after [#989](https://github.com/writfold-dev/writfold/issues/989) and [#950](https://github.com/writfold-dev/writfold/issues/950). Drawn at 117 columns.

The turn has ended, the prompt is free, and nothing is spent. `waiting` is said only when the end of the task starts a turn by itself. The word and the row of the task are those of the [waiting page](waiting.md); only the row of the goal is new.

![Waiting for an outside job](goal/waits.svg)

On a light terminal with the light table of tones:

![Waiting for an outside job, on a light terminal with the light table](goal/waits-paper.svg)

<a id="spent"></a>
## Out of requests

**Planned.** The allowance and `/goal more`: [#1602](https://github.com/writfold-dev/writfold/issues/1602). The word: [#1604](https://github.com/writfold-dev/writfold/issues/1604). The closing row is that of [#1581](https://github.com/writfold-dev/writfold/issues/1581). Drawn at 117 columns.

The goal stays open; it just has nothing left to spend. The closing row and the row of the goal both name the one command that takes it up again. A prompt alone does not, so the words `a prompt goes on` of a plain turn are not said here.

![Out of requests](goal/spent.svg)

On a light terminal with the light table of tones:

![Out of requests, on a light terminal with the light table](goal/spent-paper.svg)

<a id="held"></a>
## Held, with the reason

**Planned.** [#1604](https://github.com/writfold-dev/writfold/issues/1604). Drawn at 117 columns.

With a goal open the session never says `idle`. When it stands still it says `held` and why, in a few words, in the place where the word always is. The terminal rings once, as for a question.

![Held, with the reason](goal/held.svg)

On a light terminal with the light table of tones:

![Held, with the reason, on a light terminal with the light table](goal/held-paper.svg)

<a id="reached"></a>
## Reached

**Planned.** [#1600](https://github.com/writfold-dev/writfold/issues/1600); the numbers: [#1602](https://github.com/writfold-dev/writfold/issues/1602). Drawn at 117 columns.

One row says that it is over, one says by whom or by which call. The row of the goal is gone from the status line and the three rows under it stand where they stood. Nothing starts by itself after this until you type.

![Reached](goal/reached.svg)

On a light terminal with the light table of tones:

![Reached, on a light terminal with the light table](goal/reached-paper.svg)

<a id="show"></a>
## /goal alone

**Planned.** [#1600](https://github.com/writfold-dev/writfold/issues/1600). What is left, the count to 8 and `/goal more`: [#1602](https://github.com/writfold-dev/writfold/issues/1602). The word: [#1604](https://github.com/writfold-dev/writfold/issues/1604). Drawn at 117 columns.

What stands, in the words of the box, then every way to end or extend it. It opens no screen, costs no request, and the agent does not see it.

![/goal alone](goal/show.svg)

On a light terminal with the light table of tones:

![/goal alone, on a light terminal with the light table](goal/show-paper.svg)
