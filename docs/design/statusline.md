# The status line

Decided on 24 December 2026 and built: the three rows under the prompt, in three columns. What is still planned is said on its frame: an update ([#1381](https://github.com/writfold-dev/writfold/issues/1381)), several providers. [One picture](statusline/overview.svg) shows it beside the two variants that were not chosen. What a builder needs is in [[#1380](https://github.com/writfold-dev/writfold/issues/1380)](https://github.com/writfold-dev/writfold/issues/1380); where a picture and that text differ, the text wins.

**Variant A, three columns.** Left where I am, in the middle how it runs, right what is left. Every part has its own column, so the eye learns one place for each, and nothing moves when a value changes. It needs the same three rows as today.

**What each place holds**

| | Left | Middle | Right |
|---|---|---|---|
| Row 1 | the folder, its last name bold | the mode and what it asks | the plan: what is left of it |
| Row 2 | the branch and the changes | the model and its effort | the context: what is left before a cut |
| Row 3 | the keys that act now, `esc` first | | one place for news; with no news, the way of paying |

**Both shares say what is left.** `weekly 38% left` and `context 74% left`: the same word, both meters empty, and both turn yellow from 20% left and red from 5%. The context’s share is of the cut and not of the window, because the cut is where the room ends: by default it is at 70% of the window. Where no cut is set it is of the window. At 0% the next request cuts it.

**What goes away**

- **What the session is doing**: `idle`, `thinking`, `Run(…)`, `waiting on 2 agents`, `waiting for the operator`. The working line over the prompt, the call in the transcript, the agent rows and the box say it. The working line is not part of the transcript, so it also says it while the transcript is scrolled or a pager is open over it.
- **How a turn ended.** The line that closes a turn says it: `Worked for 1m 42s`, `Stopped by you after 1m 42s`, `Failed after 1m 42s`, `Ended with work owed after 1m 42s`. Today it says `Worked for` whatever happened.
- **The commands** of a running call, of a stop that waits for its answer, and of an owed step: [where they come from](#commands). A stop asks `Stop tester?` and no more: the row of that agent is in focus right under the line and says what runs.
- **The session id**. `/status` and `/resume` have it.
- **The counts of agents and tasks**. Their rows stand right under the line.
- **`ctrl+c clear, twice to exit` and `ctrl+t child`**. `/help` has them.
- **The frame and the dots.** Space parts the groups, and the text starts in the column of the prompt’s text.

**Colour** (the tones of [palette.md](palette.md); none is new)

| Part | Tone | Without colour |
|---|---|---|
| Mode | `confirm` in `Host`, `auto` in `Good`, `flow` on `TabWait`, `OPEN` on `ModeOpen` | the word; `[flow]`, `[OPEN]` |
| What the mode asks | `Dim`; `no sandbox, nothing is asked` in `Warn`; `network on` in `Plain` | the words |
| Folder | `Dim`, its last name `Strong` | the place |
| Branch, count of changes | `Plain`, `Dim` | the place |
| Model | `Strong` | the place |
| Effort | `Dim` up to low, `Plain` medium, `Amber` high, `Accent` xhigh and max | the word |
| A share | label `Dim`, number `Plain`, `left` `Dim`, cells `Amber` on `Faint`; all but the label `Warn` from 20% left and `Bad` from 5% | the number and `!` |
| Keys | the key `Plain`, what it does `Dim` | the key is the first word |
| News | `Host` for what Writfold did, `Warn` for what is owed or failed, `Good` for a copy, `Dim` for the way of paying | the words, `◆` and `!` |

**Widths.** What is shown depends on the width alone, never on a value. `W` is the terminal’s full width in cells; the painter clips every row at `W`, so the last column is used without wrapping.

| Width | Rows | The right column | The middle column |
|---|---|---|---|
| 117 and more | three columns | 32 cells: label, `!`, number, `left`, meter | 37 cells: the mode and its words; the model and its effort |
| 96 to 116 | three columns | 20 cells: no meter | the same |
| 80 to 95 | three columns | 20 cells | 21 cells: the mode without its words; `no sandbox` and `network on` stay |
| 60 to 79 | two columns: the mode and the model go under the place | 20 cells | none; the folder and the branch share a row, the folder as its last name where its path does not fit |
| 40 to 59 | one column and the place for news | the place for news only, on row 3; a low share stands there | none |
| below 40 | as at 40, each row cut at the edge | | |

The right column starts at `W − 33` with a meter and at `W − 21` without. The middle column starts at `W − 74` from 117 columns, at `W − 61` from 96 and at `W − 45` from 80, and never right of the 67th cell, so on a wide terminal it stays near the left. The left column starts in the third cell and ends three cells before the middle one.

**A short terminal.** With fewer than 14 rows the line is [one row](#short): the mode, the keys, the place for news. It depends on the height alone.

**What gives way inside a cell**, so that nothing else moves

- The path loses its beginning (`…/crates/client`), then is its last name. It changes only with the folder.
- A branch that fits beside its count is whole. One that does not is cut at its end to the room a count of three digits leaves, so the cut does not move when the count does. `ahead` and `behind` stand last and are shown where they fit.
- A model that does not fit beside its effort loses the end of its id (`openai/gpt-6.3…  high`); the provider and the effort stay. The model's own effort ([below](#effort)) is the exception: it goes before the name is cut.
- A number has four cells (`100%`) and one before them for the `!`.
- A plan that states no limit, and an API key without one, leave the first row of the right column empty. The context stays on the second.
- Keys go whole. At the prompt `ctrl+o output` goes first, then `↓ agents`, then `shift+tab mode`; elsewhere from the right. `esc` never goes. `↓ agents` stands last, so no key moves when an agent starts.

**The place for news** holds the first of these that applies, in the longest form that fits:

1. `ctrl+c again to exit`
2. a selection: `selecting 3 lines`, `✓ copied 3 lines`, `✓ sent 3 lines`
3. `2 paths go with it`
4. `! work is owed  /status`, `! 2 uncertain calls  /status`, `! work owed, 2 uncertain`
5. where the right column has no rows (below 60 columns, a short terminal): `! weekly 4% left`, then `! context 4% left`
6. where the middle column has no room for them (below 80 columns, a short terminal): `no sandbox`, then `network on`
7. a low share of another provider that an agent of this turn uses: `! kimi 4% left`
8. an update: `! update failed  /status`, `◆ restart to update to 0.6.1`, `downloading 0.6.1`, `◆ updated to 0.6.1`
9. in an opened agent: `rows 1–10 of 10, following`
10. the way of paying: `Using ChatGPT plan`, `API key`

A copy that failed takes all of row 3 until a key, as today, because its reason has to be read.

**`Using ChatGPT plan` stays on the line.** OpenAI’s guidelines for Sign in with ChatGPT ([UI and UX guidelines](https://developers.openai.com/siwc/ui-ux-guidelines), read on 24 December 2026) say: “When requests use the user’s ChatGPT plan, display **Using ChatGPT plan** near the composer or model selector”, with a link to manage the use. The line is right under the prompt, so the words keep the place they have in the mocks. While news stands there they are in the header of `/model`, in `/status` and in `/usage`, each with the address `https://chatgpt.com/settings/usage`.

**With several providers** the first row of the right column is the share of the provider whose model stands beside it, that of the main agent. A model of another provider is written with it (`kimi/k3.1-pro`). The share of a provider that only a child uses is in `/usage`; once it is low it gets the place for news.

**The rows of the agents** under the line keep their own columns. They are a table whose widths follow the names in it, and the line’s columns follow the width of the terminal. They share the two edges: a row starts in the third cell, as the line does, and its numbers reach the right edge.

**A light terminal.** On white the tones of today have between 1.8:1 (`Warn`, `Amber`) and 3.3:1 (`Dim`), so `auto`, `confirm`, a low number and the news are hard to read there. That holds for every screen of the harness. The answer is a [light table of the same tones](palette.md#a-light-terminal), each darkened to 4.5:1, chosen by `[screen] theme`. The pictures “with the light table” show it.

**Changed with this page**: [language.md](language.md) (the frame, the meters, the widths, the keys), [palette.md](palette.md) (the tones of the mode, the model and the effort; the light table) and the [final-design RFC](../rfcs/2026-12-18-harness-final-design.md) (an amendment of 24 December 2026).

**Taken from Claude Code**: a mode that is always named, one place at the right end of a row for news such as an update, a colour that changes at a threshold, and an update that installs itself and waits for a restart. Its public pages give the red line for a failed update and the grey of its manual mode; the colours of its other modes and the exact look of its restart notice are not in them.

The project, the paths, the model names and all figures are examples.

Generated by [`render.py`](render.py) from [`src/statusline.txt`](src/statusline.txt); do not edit the SVGs.

| Screen | State |
|---|---|
| [Idle](#idle) | built |
| [A long command runs](#working) | built |
| [Where a command stands on the line today](#commands) | built |
| [A question is open](#question) | built |
| [Subagents and a background task](#agents) | built |
| [The four modes](#modes) | built |
| [The effort by strength](#effort) | built |
| [The plan, nearly used up](#plan) | built |
| [The context, nearly full](#context) | built |
| [A new version](#update) | planned |
| [One place for news](#newsorder) | built |
| [An API key instead of a plan](#apikey) | built |
| [A slider or a list is open](#slider) | built |
| [Nothing jumps](#still) | built |
| [A long path and branch](#long160) | built |
| [A long path and branch](#long119) | built |
| [A long path and branch](#long80) | built |
| [A long path and branch](#long60) | built |
| [Idle](#idle200) | built |
| [Idle](#idle160) | built |
| [Idle](#idle80) | built |
| [Idle](#idle60) | built |
| [Idle](#idle40) | built |
| [The other states at 80 columns](#states80) | built |
| [The other states at 60 columns](#states60) | built |
| [The other states at 48 columns](#states48) | built |
| [A short terminal](#short) | built |
| [The keys, state by state](#keys) | built |
| [Several providers](#provider) | planned |
| [Without colour, in ASCII](#ascii119) | built |
| [Without colour, in ASCII](#ascii80) | built |
| [Without colour, in ASCII](#ascii60) | built |
| [Today](#today) | planned |
| [A, three columns](#varianta) | planned |
| [B, three rows](#variantb) | planned |
| [C, two rows](#variantc) | planned |
| [The three at 80 columns](#variants80) | planned |
| [The three at 60 columns](#variants60) | planned |
| [B, every state](#allb) | planned |
| [C, every state](#allc) | planned |

<a id="idle"></a>
## Idle

**Built.** The recommended variant, under the end of an answer. Drawn at 119 columns.

Left the place, in the middle how it runs, right what is left: of the plan, and of the context before it is cut. `idle` is gone: with no working line over the prompt that is plain. The session id is gone too; it belongs in `/status` and `/resume`.

![Idle](statusline/idle.svg)

On a light terminal:

![Idle, on a light terminal](statusline/idle-light.svg)

On a light terminal with the light table of tones:

![Idle, on a light terminal with the light table](statusline/idle-paper.svg)

<a id="working"></a>
## A long command runs

**Built.** The command stands in the transcript already. Drawn at 119 columns.

Today the call is written on the last row, and a long one pushes every key off it, also `esc interrupt`. Proposed: the call is not repeated, and the keys stay where they were.

![A long command runs](statusline/working.svg)

<a id="commands"></a>
## Where a command stands on the line today

**Built.** Six places, all from the code of join/91.2. Drawn at 119 columns.

A running call (`scene/agents.rs:61` and `:66`, written by `status.rs:380`), a stop that waits for its answer (`openview.rs:75`), and the next step of an owed gate (`status.rs:189` and `scene.rs:391`), which is on two rows at once. The question of a stop names the agent only: its row is in focus right under the line and says what runs.

![Where a command stands on the line today](statusline/commands.svg)

<a id="question"></a>
## A question is open

**Built.** The box has the keys and names them on its own last row. Drawn at 119 columns.

The line repeats none of them. It names the one key the box does not: where the whole request is. That somebody is waited for is said by the box.

![A question is open](statusline/question.svg)

<a id="agents"></a>
## Subagents and a background task

**Built.** The rows under the line stay as they are. Drawn at 119 columns.

The rows are the count, so the count goes. `↓ agents` comes last, so no other key moves when an agent starts.

![Subagents and a background task](statusline/agents.svg)

<a id="modes"></a>
## The four modes

**Built.** Each has a colour of its own, a word and what it asks. Drawn at 119 columns.

`open` keeps its yellow ground, which nothing else has. Without colour the two modes that ask less than the default have brackets. Shift+Tab changes the two words and moves nothing.

![The four modes](statusline/modes.svg)

On a light terminal:

![The four modes, on a light terminal](statusline/modes-light.svg)

On a light terminal with the light table of tones:

![The four modes, on a light terminal with the light table](statusline/modes-paper.svg)

<a id="effort"></a>
## The effort by strength

**Built.** The warmer, the stronger. The word says it without colour. Drawn at 119 columns.

It stands right after the model, without the word `effort`. When no effort is sent the model’s own is in use, and it is written quietly ([#1573](https://github.com/writfold-dev/writfold/issues/1573)): `(medium)`, in parentheses, where the provider has said the level, else `default`. The parentheses tell it from a level that was set, with or without colour. The word is the one a response reported for a request with no effort, else the `default_reasoning_level` of the plan’s list; nothing is guessed. It may take one cell of the space before the shares, and stands one cell from the name where only that fits (80 columns); where it still does not fit, it goes and the name stays whole.

![The effort by strength](statusline/effort.svg)

<a id="plan"></a>
## The plan, nearly used up

**Built.** Calm, yellow from 20% left, red from 5% left. Drawn at 119 columns.

The meter empties. A `!` stands before the number once it is low, in a cell that is always kept free. Used up, the reset takes the place of the word and the meter. A shorter window that is low takes the place of the week, as today.

![The plan, nearly used up](statusline/plan.svg)

<a id="context"></a>
## The context, nearly full

**Built.** The same words, direction and thresholds as the plan. Drawn at 119 columns.

What is left before the context is cut, as a share of the cut and not of the window: by default the cut is at 70% of the window, so 18% of the window used is 74% left. The meter empties as the plan’s does, yellow from 20% left and red from 5%. Today `a context cut is due` stands on the last row and moves the keys. While a turn runs at the limit, the field reads `cut at the turn’s end`, at every width that has the column.

![The context, nearly full](statusline/context.svg)

<a id="update"></a>
## A new version

**Planned.** Only drawn. How it is fetched and checked is designed later. Drawn at 119 columns.

One place, the end of the last row, where the way of paying stands otherwise. In the tone of what Writfold did itself. It interrupts nothing and needs no key.

![A new version](statusline/update.svg)

<a id="newsorder"></a>
## One place for news

**Built.** The first that applies stands there. Drawn at 119 columns.

Ctrl+C, a copy, picked paths, work owed or uncertain calls, a low share of another provider, an update, the way of paying. Today a copy and Ctrl+C take the front of the last row and push the keys to the right.

![One place for news](statusline/newsorder.svg)

<a id="apikey"></a>
## An API key instead of a plan

**Built.** No plan, so nothing stands there. Drawn at 119 columns.

Where the provider states no limit the place stays empty, and the context does not move up. Where it states one, that window stands there as a plan’s does.

![An API key instead of a plan](statusline/apikey.svg)

<a id="slider"></a>
## A slider or a list is open

**Built.** Only the keys change. Drawn at 119 columns.

`esc` is always first and always in the same place: it interrupts, goes back or closes. Enter comes next, so both stay on a narrow terminal. Every state is in [the table of keys](#keys).

![A slider or a list is open](statusline/slider.svg)

<a id="still"></a>
## Nothing jumps

**Built.** Six moments of one session, one under the other. Drawn at 119 columns.

Every part has its own column. What grows has cells kept free for it: three digits and the `!`. Only a change of the model, of the branch or of the terminal’s width moves anything.

![Nothing jumps](statusline/still.svg)

<a id="long160"></a>
## A long path and branch

**Built.** Everything is shown. Drawn at 160 columns.

The last folder and the count of changes are always kept.

![A long path and branch](statusline/long160.svg)

<a id="long119"></a>
## A long path and branch

**Built.** The path loses its beginning, the branch its end; ahead and behind go first. Drawn at 119 columns.

The last folder and the count of changes are always kept.

![A long path and branch](statusline/long119.svg)

<a id="long80"></a>
## A long path and branch

**Built.** The meters and the words of the mode are gone. A branch that is cut keeps room for a count of three digits. Drawn at 80 columns.

The last folder and the count of changes are always kept.

![A long path and branch](statusline/long80.svg)

<a id="long60"></a>
## A long path and branch

**Built.** The middle goes under the left. The folder is its last name. Drawn at 60 columns.

The last folder and the count of changes are always kept.

![A long path and branch](statusline/long60.svg)

<a id="idle200"></a>
## Idle

**Built.** The middle stays at the 67th column and the right at the edge. Drawn at 200 columns.

The same parts in the same places.

![Idle](statusline/idle200.svg)

<a id="idle160"></a>
## Idle

**Built.** The middle stays near the left, so the eye does not have to travel. Drawn at 160 columns.

The same parts in the same places.

![Idle](statusline/idle160.svg)

<a id="idle80"></a>
## Idle

**Built.** The meters go below 117 columns, the words of the mode below 96. Drawn at 80 columns.

The same parts in the same places.

![Idle](statusline/idle80.svg)

<a id="idle60"></a>
## Idle

**Built.** Below 80 columns the middle goes under the left. The right stays. Drawn at 60 columns.

The same parts in the same places.

![Idle](statusline/idle60.svg)

<a id="idle40"></a>
## Idle

**Built.** Below 60 columns the right column has no rows of its own. Drawn at 40 columns.

The same parts in the same places.

![Idle](statusline/idle40.svg)

<a id="states80"></a>
## The other states at 80 columns

**Built.** The same order of giving way for every state. Drawn at 80 columns.

Keys go whole, `ctrl+o` first and `esc` never. The `!` with its number and the name of the mode are never dropped. The meters and the words of the mode are gone; the numbers keep their column.

![The other states at 80 columns](statusline/states80.svg)

<a id="states60"></a>
## The other states at 60 columns

**Built.** The same order of giving way for every state. Drawn at 60 columns.

Keys go whole, `ctrl+o` first and `esc` never. The `!` with its number and the name of the mode are never dropped. `no sandbox` and `network on` stand in the place for news while nothing else needs it.

![The other states at 60 columns](statusline/states60.svg)

<a id="states48"></a>
## The other states at 48 columns

**Built.** The same order of giving way for every state. Drawn at 48 columns.

Keys go whole, `ctrl+o` first and `esc` never. The `!` with its number and the name of the mode are never dropped. The right column has no rows of its own: a low share stands in the place for news, a share that is not low is in `/usage` and `/status`. One key stays.

![The other states at 48 columns](statusline/states48.svg)

<a id="short"></a>
## A short terminal

**Built.** Fewer than 14 rows: one row, so the transcript keeps its room. Drawn at 119 columns.

The mode, the keys and the place for news. The place, the model and the two shares are in `/status`; a low share stands in the place for news. It depends on the height alone, as the rest depends on the width alone.

![A short terminal](statusline/short.svg)

<a id="keys"></a>
## The keys, state by state

**Built.** One row for each state that has the keys. `esc` is first wherever it acts. Drawn at 119 columns.

The key in the terminal’s own colour, what it does dim, three cells between two pairs. The same act has the same word: `close` for a list or a slider, `back` for the agent list and a screen, `move` in a list, `scroll` in a text.

![The keys, state by state](statusline/keys.svg)

<a id="provider"></a>
## Several providers

**Planned.** The share is that of the provider of the model named beside it. Drawn at 119 columns.

A model of another provider than the one signed in to first is written with its provider. The first row of the right column is that provider’s share, or empty where it states none. A child’s provider gets the place for news once its share is low; `/usage` lists them all.

![Several providers](statusline/provider.svg)

<a id="ascii119"></a>
## Without colour, in ASCII

**Built.** `NO_COLOR` with `WRITFOLD_ASCII=1`. Drawn at 119 columns.

The place, the word and the `!` say what the colour says elsewhere. The key is always the first word of its pair.

![Without colour, in ASCII](statusline/ascii119.svg)

<a id="ascii80"></a>
## Without colour, in ASCII

**Built.** `NO_COLOR` with `WRITFOLD_ASCII=1`. Drawn at 80 columns.

The place, the word and the `!` say what the colour says elsewhere. The key is always the first word of its pair.

![Without colour, in ASCII](statusline/ascii80.svg)

<a id="ascii60"></a>
## Without colour, in ASCII

**Built.** `NO_COLOR` with `WRITFOLD_ASCII=1`. Drawn at 60 columns.

The place, the word and the `!` say what the colour says elsewhere. The key is always the first word of its pair.

![Without colour, in ASCII](statusline/ascii60.svg)

<a id="today"></a>
## Today

**Planned.** For comparison. Drawn at 119 columns.

As the code of join/91.2 lays it out.

![Today](statusline/today.svg)

<a id="varianta"></a>
## A, three columns

**Planned.** Recommended. Drawn at 119 columns.

One question a column: where am I, how does it run, what is left. Read down, not along.

![A, three columns](statusline/varianta.svg)

<a id="variantb"></a>
## B, three rows

**Planned.** Closest to today. Drawn at 119 columns.

One question a row, in today’s frame, and what is left at the right edge. The smallest change. The middle of the rows stays empty on a wide terminal, and a longer folder pushes the branch along.

![B, three rows](statusline/variantb.svg)

<a id="variantc"></a>
## C, two rows

**Planned.** The transcript gains a row. Drawn at 119 columns.

The state on the first row, what you can do on the second. Calm, but the branch is cut early and little fits below 100 columns.

![C, two rows](statusline/variantc.svg)

<a id="variants80"></a>
## The three at 80 columns

**Planned.** A and B are nearly the same from 80 columns down. Drawn at 80 columns.

C has to give up the keys or the way of paying first.

![The three at 80 columns](statusline/variants80.svg)

<a id="variants60"></a>
## The three at 60 columns

**Planned.** A and B are nearly the same from 80 columns down. Drawn at 60 columns.

C has to give up the keys or the way of paying first.

![The three at 60 columns](statusline/variants60.svg)

<a id="allb"></a>
## B, every state

**Planned.** The same states as for A. Drawn at 119 columns.

The rows of today for the same states are in the frames of variant A.

![B, every state](statusline/allb.svg)

<a id="allc"></a>
## C, every state

**Planned.** The same states as for A. Drawn at 119 columns.

The rows of today for the same states are in the frames of variant A.

![C, every state](statusline/allc.svg)
