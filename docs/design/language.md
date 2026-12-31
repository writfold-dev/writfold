# Design language

The rules a harness screen follows, each with its reason. The decided design is the
[final-design RFC](../rfcs/2026-12-18-harness-final-design.md) and, for the boxes that ask the
operator, the [operator decisions RFC](../rfcs/2026-12-18-operator-decisions.md); this page is the
short form. If a rule here and an RFC disagree, the RFC wins and this page is wrong: fix it.

The priorities, in order, from the RFC: the screen is correct and deterministic; it looks like
Claude Code wherever that does not cost the first; it is fast.

## Say only what the harness knows

- **One line moves, and it is not in the transcript.** While a turn runs, a working line stands over
  the prompt: `✢ Thinking… (15m 20s · ↓ 30.6k tokens)`, a tip under it. It answers whether something
  is happening and what it costs. The tokens are the provider's own count, never an estimate. The
  line is given the time, so the golden frames give it a fixed one. The agent rows under the status
  box show a time too, and are painted with this line, so they add no timer. Nothing in the
  transcript ticks: a duration there (`3.4 s`) comes from the call's outcome event.
- **What the operator typed is always in sight.** A message sent during a turn stands dim over the
  prompt until the model has it, and goes back to the editor if it will not be sent.
- **A hint shows only while its key does something.** The second status line lists live keys only.
- **A field the harness does not know is left out**, not shown as `n/a`.

## The frame

Top to bottom, as in Claude Code: the closed blocks, the open block, the prompt between two rules,
the frameless three-column status line, and under it the agent rows. See [screens.md](screens.md#01-launch)
and the diagram in the RFC's "The frame".

- **The session has the whole screen**, the prompt and the status box on its last rows. The
  transcript scrolls above them. Nothing under the prompt changes height for a passing word: a row
  more would move the text under the pointer.
- **Closed blocks never change**; only the open block, the prompt and the status box repaint. Inline
  (`[screen] mode = "inline"`) closed blocks are written to the shell's scrollback once.
- **Selecting copies**, and the status line says so. Selected cells are shown reversed, so they read
  on any fill and without colour. The line counts while the button is held; after,
  it says `copied` when a program took the text and `sent` when only the terminal was asked, which
  cannot answer; a failure is red, says why and stays until a key. A copy holds the text without
  the gutters around it, and a wrapped line is one line again. See [select.md](select.md).
- **A 2-row sticky prompt bar pins the active turn's prompt while scrolled**
  ([#1907](https://github.com/writfold-dev/writfold/issues/1907),
  [#1908](https://github.com/writfold-dev/writfold/issues/1908);
  [RFC](../rfcs/2026-12-29-sticky-prompt.md)). In full-screen mode and the `Ctrl+O` output pager,
  once a prompt block scrolls strictly above the viewport (`viewport >= 8`), row 0 shows its first
  line on `Fill::Band` behind an accent `❯ ` lead with a right-aligned width-tier badge (`TURN N · K
  above` at `>= 100`, `TN · K above` at `80–99`, `TN · +K` at `60–79`, `TN` below 60; `PRE-CUT` /
  `REWOUND` in `Tone::Warn`) and row 1 draws a full-width faint `─` hairline rule. Fixed-coordinate
  projection keeps every body row `r` at screen row `r - top` with zero jitter, and 2-row arrival
  clearance yields whenever the next prompt begins within `[top, top + 2)`. Clicking row 0 jumps to
  the pinned prompt unpinned; rows `0..2` are non-selectable chrome. Drawn in [sticky.md](sticky.md).
- **The status line is three rows in three columns, without a frame**
  ([#1380](https://github.com/writfold-dev/writfold/issues/1380)). Left where the session is (the
  folder, the branch, the changes), in the middle how it runs (the mode and what it asks, the model
  and its effort), right what is left (of the plan, and of the context before a cut). The third row
  has the keys that act now and, at its right end, one place for news. It says nothing a row over or
  under it says: not what the session is doing, no command, no count of agents, no session id. Every
  part has its own cells, so a value that changes moves nothing. Drawn in
  [statusline.md](statusline.md), which has the widths and the list of news.
- **How a turn ended is said by the line that closes it**: `Worked for 1m 42s`,
  `Stopped by you after 1m 42s`, `Failed after 1m 42s`, `Ended with work owed after 1m 42s`.
- **The place is read, never watched.** The state of the work tree is read after a call that can
  change it and when a turn ends, with a limit of two seconds, and never on a timer. `clean` is
  said, so a missing count means it is not known; a tree too large to count says `changes not
  counted`. A folder that is not a repository, and the home folder, are said in the warning tone.
- **Agent rows exist only while a child does.** No lone `main` row.
- **The pager, an opened agent and `/usage` take the whole screen.** Leaving any of them gives the
  session back as it was: the transcript where it was scrolled, the draft and its cursor. A box
  that needs the operator closes `/usage` and is shown: a decision is never hidden behind a view.
- **A screen has a tab row and a key line.** `/usage` (#961): the first row is its name
  and its tabs, the selected one bold behind `▸`; the last row lists the keys that act, as the
  pager's does. What is between them scrolls. A tab that has nothing to show is not listed.

## Rows under the status box

Drawn in [agents.md](agents.md) and [status.md](status.md#tasks); the background tasks are planned (#950).

- **A row reads left to right: who, what it is doing now, and the numbers at the right edge.**
  The numbers are the request count (when a budget is known), the time and the tokens, each
  right-aligned in its own column, so they line up down the rows.
- **The words say one state**: the call that runs, `waiting on N agents`, `writing`, `thinking`,
  `waiting for the operator`, or how it ended. The task a child was given is not on the row; it is
  the first row of the opened agent.
- **The time is the agent's own**: for a child from its spawn to the end of its turn, where it
  stops; for main the time of the turn. The tokens are the provider's count over the same span. A
  count that was not reported is blank, never zero.
- **Mail that waits is a flag before the words** (`✉ 1 · `), so cutting the words never cuts it.
- **The same pair, in the same order, wherever an agent's cost is shown**: the row, the first row
  of an opened agent, and the last row of a finished spawn in the transcript (`time · tokens`).
- **The rows are a table** (planned; today the words start right after the model). Left to right:
  glyph, name, model, words, numbers. Each column has one left edge on every row, the numbers one
  right edge.
  - The model column holds what differs from main's model: `gpt-6.2-sol·high` on main's provider,
    `kimi/k3.2-flash` on another. The cell is empty for main, for an agent on main's model and
    effort, and for a task. The words start after the column on those rows too.
    The table of `/usage` is a record, so there main's row names its model too, with the effort if one
    is set: the model of its last request. A child's cell is empty there only when it ran on that
    model and effort.
  - It is as wide as its longest name, at most 26 cells, with two cells after it. When no agent of
    the turn differs from main there is no column, and the rows are as they are without models.
  - A name that is too long loses the end of its id: `openai/gpt-6.3…·high`. The provider and the
    effort stay; the effort goes only when fewer than three letters of the id would be left.
  - **Widths only grow during a turn.** They are taken over every agent of the turn, also one that
    ended or is folded, so nothing moves when an agent ends or the focus scrolls. A spawn with a
    longer name moves the words once. The same holds for the number columns and for a narrower form
    once taken (see [Widths](#widths)). They are measured anew when main's turn ends and when the
    terminal changes its size.
  - The name column is 12 cells, and wider when a name needs it.
  - A task's start stands right-aligned under the requests and the time together, its lines under
    the tokens. With no agent in the list the tasks have only their own columns.

  Drawn in [providers.md](providers.md#children), with a task in
  [providers.md](providers.md#childrentasks).
- **A background task is a row of the same list**, after the agents: its number, the command, and
  at the right edge when it started and how many lines it has written. It shows a time of day, not
  a count of seconds, because it outlives the turn and an idle session paints nothing.

## A call, its result, its receipt

- **The head is `● Tool(subject)`**, the tool's name bold, anything after the subject dim. The
  glyph says the state: amber running, green returned, red failed or refused.
- **A head is a head** (#1310). It shows the command's first line, on two rows at most; a first
  line longer than that ends in `…`. When the command has more lines, one dim row under the head
  says how many, `… 39 more lines · Ctrl+O`, and is never part of a copy. The same for a call that
  runs, one that returned, one that was refused and a child's, so a block's height does not move
  while it runs. The pager shows the command whole, a row to a line, with `┆` on a row that goes on
  from the one above, as the box does. On an opened agent's screen the row names no key, because
  `Ctrl+O` goes back there. A line break is never drawn as `\n` in the transcript.
- **What a terminal would act on is shown as text** (#1315) in every row drawn from a model's or a
  program's words: a control character as `\x1b`, a direction override as `\u{202e}`, by the
  function the box uses. A line end keeps its meaning, a tab is drawn as four spaces (#1325: in a
  reply's fenced block and in output a copy of all four gives the tab back), and a carriage return
  at the end of a line is dropped. The model and the journal keep the bytes.
- **A running call shows its last four rows** under a quiet `│` continuation rail, with
  `│ … N earlier lines` above; `⎿` is reserved for the closing receipt, live running status and
  child cost. Reason: eliminates gutter stutter while keeping the open block fixed-height.
- **One receipt line ends every result**, and it says first what happened: `exit 1`, `edited`,
  `created · 51 lines`, `stopped by you`. A read, a search or a KB answer states its coverage
  first instead: `complete`, `partial` or `unknown`. Then come the extent or source, what is left,
  how it was approved, and the ledger number. `unknown` never stands for a command or an edit;
  what is not known is named (`changes unknown`, `changes not observed`).
- **A command that exits non-zero is red.** It is still not a gate result.
- The line is computed from what the model was given, so the screen cannot say more than the
  model knew. `Ctrl+O` shows the trailer itself. Complete is green, partial amber, unknown dim.
- **An edit shows whole rows** on red and green fills, with the line number and the sign, and
  only the rows that changed. Colour is never the only sign.

## A refusal

The call never ran. Under its head, four parts in one order:

1. what was refused and by which rule (red, starting with `✗`);
2. what is owed, or the rule's own sentence (plain);
3. the rule's file (dim);
4. one `next:` line (yellow, always last, always present).

The parts are fields from Core's judged rows, never cut out of a sentence; if one is missing, the
whole sentence is printed instead. A refusal's parts are never folded; its head is a head. The second showing says `2nd time,
the same call`. Reason: the model and the operator both act on the `next:` line, so it must be
there and in the same place every time.

**A deny is not a box.** A rule's deny stays a deny. Only an owed step may be passed once by the
operator, after two refusals, and it stays owed afterwards.

## A pass prints nothing

A call the rules let through shows no "allowed" row, no tick, no notice. Silence is the pass.
Reason: a screen that reports every non-event buries the refusals, which are the only rows the
operator has to act on. What the harness does itself shows as a host block (`◆`) with a receipt,
so the operator sees what the model was given without reading a log.

## Boxes replace the prompt

When the harness needs the operator (a question, a permission, an owed step passed once) a box
takes the prompt's place; the draft is kept and comes back. See [decisions.md](decisions.md).

- **Vertical, numbered, one focused row**, as Claude Code's dialogs are, with `y` and `n` on a
  permission box.
- **Every permission box starts on No.** A question starts on its first option. Enter on a box
  nobody read never widens anything.
- **The box shows the thing itself**: a command's exact bytes, an edit's replacement rows.
- **After the answer the box is gone** and the call is one block whose receipt says how it was
  approved (`approved once by you (#N)`). A run outside the sandbox is never `complete`: what it
  changed outside the work tree was not observed.
- **Open on the right**, with square Swiss corners: `┌─ tabs`, `│ rows`, `├───` before choices,
  `└─ keys`. High-blast-radius requests (`OUTSIDE` and `PUBLISH`) paint their open tab in
  `TabDanger` and their upper-left border rail (`┌─ `, `│`) in `Bad` crimson, with the `$ command`
  on `Band`.
- **A row of filled tabs** is the box's title ([#966](https://github.com/writfold-dev/writfold/issues/966), [approval.md](approval.md)),
  one per waiting request with uppercase micro-labels (`✓ COMMIT`, `! OUTSIDE`, `? QUESTION`,
  `REVIEW`); choices are `[1] YES`, `[2] NO`, `[3] OTHER` with `▸ ` focus; a wider grant is a
  checkbox apart from Yes; several answers are reviewed and sent together; the last row says what
  Enter does now.

## Colour means something

Ten tones for meaning, three for the model's text and three steps of heat for a day cell, no
decoration; the table is in [palette.md](palette.md).

- **Accent (coral)** is the harness's own voice: the prompt `❯`, the model's text chevron `▸`,
  focus `▸`, acting `/commands` and `/skills`, `PLAN`.
- **On the status line a tone names a level**: the mode is periwinkle for
  `CONFIRM`, green for `AUTO`, the grey fill for `FLOW` and the yellow fill for `OPEN`; the effort is
  dim, plain, amber and coral as it rises; a share is yellow and then red as it runs low. The word or
  the `!` says the same without colour. The model's name is bold and no longer coral.
- **Green, red, yellow** are outcomes: returned, failed or refused, owed or `next:`.
- **Periwinkle (`Host`)** is for what the harness did itself (`◆`), picked `@paths`, and `CONFIRM`.
- **Amber** is a child agent or a call still running; **dim** is secondary text; **faint** is
  chrome (gutters, rules, corners).
- **Plain text keeps the terminal's own foreground** and bold is bold in that foreground, so a
  light terminal stays readable.
- Fills mark rows, not words (the box's tabs are the one exception): the band behind a sent prompt or a focused row, green and red behind
  a diff.
- **Nothing is said by colour alone.** A refusal has its `✗`, a diff row its sign, the focus its
  `▸`, a receipt its coverage word, an owed thing the word `owes`. Inline code loses its backticks
  only where its tone can be drawn; without colour the ticks are the sign.

Adding a tone needs an RFC change: the palette is closed on purpose.

## Meters and day cells

From the [usage limits RFC](../rfcs/2026-12-22-usage-limits-and-activity.md); drawn in
[usage.md](usage.md). All of it is built.

- **A meter is `▪▫`**, amber on faint, as the context meter is. It shows a share the provider
  stated, or a share of counts the harness summed, and the row says which. A limit's meter shows
  what is **left** and empties; the context's shows what is used and fills in `/usage`. No cell is
  lit at 0 and all are lit only at 100%, so the meter never says "empty" or "full" unless the
  number does. Colour marks no threshold, but for what is left (next).
- **On the status line both shares use compact uppercase micro-labels** (`WK 38%`, `CTX 74%`) and
  square meters (`▪▫`), reclaiming ~10 cells at 60 columns so `↓ fleet` survives on narrow panes.
  Both are yellow from 20% left and red from 5%, with a `!` before the number. Changed files read
  `2Δ`, modes read `CONFIRM` / `AUTO` / `FLOW` / `OPEN`, and a quiet faint divider separates the
  status footer from the fleet rows (`WAIT` / `RUN` / `DONE` / `FAIL`).
- **In `/usage` the context meter fills, a limit's meter empties.** The meter of a provider's limit
  shows what is **left**, and the words `38% left` always stand beside it, so the two are never told
  apart by the cells alone. From 20% left the number and the cells are in the warning tone, and at 0%
  the row is red with its reset. Planned, as is the next rule; drawn in
  [providers.md](providers.md#usage).
- **What is left stands on the status line**, when it was stated: for the longest window of the
  session's provider (`WK 38%`, `CTX 74%`). A shorter window (`5H`) with less than 20% left takes
  its place. Below 60 columns only a low one shows, in the place for news (drawn in
  [statusline.md](statusline.md)).
- **A day is one cell, and its level is always in its shape.** With tones: a square, small for
  the lower two quarters and large for the upper two, in four amber steps (`▪ ▪ ■ ■`). Without
  colour or in sixteen colours: a bar whose height is the quarter (`▁ ▃ ▅ ▇`). In ASCII: the digit
  (`1 2 3 4`). A day with no use is `·`. A legend states the bounds as numbers. See
  [the three drawings](usage.md#cells).
- **Unknown is blank, not zero.** A day before the record began, or a limit no response stated,
  is left out, and the screen says in words why a section is empty.
- **A figure is a count.** A bold number over a dim label: tokens, requests, days with use, the
  busiest day. No rate, no average, no forecast.
- **A time is written as a time** (`resets 22 Dec 17:40`), never as a countdown: nothing on a
  screen has a timer of its own.
- **What changes by itself is named in one place.** The interface sleeps until something comes or
  until the nearest time at which a frame would differ: `Present::due` in
  `apps/writfold-agent/src/present/due.rs` names each of those times (the running line's beat, a
  call's and an agent's seconds, a box that takes the keyboard, a word that goes). A design with a
  new one adds it there. What a thread finds is no such time: it comes through `wake::channel`,
  which wakes the loop.
- **Numbers stand in columns**, right-aligned, in a table of a screen as on an agent row.

## The model's text, and what a receipt leads with

From the [markdown RFC](../rfcs/2026-12-22-markdown-in-the-transcript.md), which is built and drawn
in [commands.md](commands.md#markdown), and the
[receipts RFC](../rfcs/2026-12-22-receipts-that-say-what-happened.md).

- **Markdown is laid out, not decorated.** A heading and `**bold**` are bold and lose their marks.
  A fenced block keeps every space behind a faint `│` and is never wrapped by word; a row that is
  cut goes on behind `┆`. Code is coloured, in a fenced block that names its language and in the
  rows of a diff ([syntax.md](syntax.md), #1457): colour and nothing else, so the text, the widths
  and what a copy gives are the same without it.
- **Each construct has its look** (#948): inline code is in the `Code` tone and loses its
  backticks; `#` has a faint rule under it, `##` is bold, `###` and deeper are bold and dim;
  `*emphasis*` is slanted; a quote stands behind a faint `▎`; a link shows its address dim; a rule
  is a faint row; a table has a faint grid (`│`, `─┼─`), honours its alignment marks and wraps a
  cell inside its column.
- **Without attributes the marks stay.** `NO_COLOR` cannot draw bold, a slant or a tone, so `##`,
  `**`, `*` and the backticks are shown as written. The layout is the same.
- **A construct is laid out when its end has arrived.** While an answer streams, an open mark and
  a table that has not ended are shown as written, and a row that was laid out does not move.
- **A receipt leads with what happened**: `exit 1`, `edited · L43-L44`, `created · 51 lines`,
  `stopped by you`. Coverage is stated where it means something (a read, a search, a KB answer),
  and `unknown` never stands alone. A command that exits non-zero is red. When this is built it
  replaces "it states coverage first" above.
- **A call that waits for the operator is one amber row** (`⎿ waits for your answer`), not a
  refusal.

## Widths

- **Drawn at 100 columns, holds at 60.** Transcript rows wrap by word under their own gutter; a
  refusal's parts wrap and are never cut. The prompt wraps by cell.
- **No chrome row wraps.** The status line's three columns give way by the width alone
  ([#1380](https://github.com/writfold-dev/writfold/issues/1380)): from 117 columns everything; below
  117 no meters; below 96 no words of the mode (`no sandbox` and `network on` stay); below 80 the
  mode and the model go under the place; below 60 the two shares have no rows and a low one stands in
  the place for news. With fewer than 14 rows the line is one row at any width: the mode, the
  keys and the place for news. Never dropped from
  40 columns: the name of the mode, a low share with its `!`, and `esc`. `no sandbox` and
  `network on` stand from 80 columns always, and below where the place for news is free; the yellow
  ground of `OPEN` says the mode at every width. The table is in [statusline.md](statusline.md).
- **An agent row gives up its words, not its numbers** (#947). The words are cut, then the word `tokens` goes, then the request count. The time and the
  token count are whole from 40 columns, and the mail flag at every width.
- **With a model column (planned) the rows give way in this order**, the same step for all rows:
  1. the words, down to 10 cells;
  2. the model's id, until the column is 12 cells;
  3. the column shows the provider alone (`kimi`), and an empty cell then means main's provider;
     where every agent is on main's provider the column goes;
  4. the words `tokens` and `lines`;
  5. the column;
  6. the request count, below 48 columns.
- **A box wraps inside its left edge**, and a command is never cut: the operator must see all of
  what they approve.
- **`NO_COLOR` or a dumb terminal** writes no escape sequence. **A non-UTF-8 locale or
  `WRITFOLD_ASCII=1`** maps every glyph to ASCII, one cell for one cell (`●` `*`, `✗` `x`,
  `❯` `>`, `▸` `>`, `⎿` `|`, box corners `+`, `▪▫` `#.`, `┼` `+` and `▎` `>`). The full map is in the RFC's "No colour and
  ASCII". Both are drawn in [screens.md](screens.md#31-no-colour-ascii).

## Keys

One owner has the keys at a time: the prompt, the agent list (which includes an opened agent), the
box, the pager, or a screen (`/usage`). The table is in the RFC's "Keys". The habits to keep:

- `Esc` interrupts at the prompt and goes back everywhere else; `q` also goes back.
- **A row of keys names `ESC` first** ([#1380](https://github.com/writfold-dev/writfold/issues/1380),
  [#1918](https://github.com/writfold-dev/writfold/issues/1918)),
  then `ENTER`, then the keys that
  move, then the rest. A screen says where it is (`output · rows 7–9 of 12`) in the place for news, and
  loses the screen's name before the row count where that place is short. The key is in the terminal's own colour and what it does is dim, with three
  cells between two pairs and no dots. The same act has the same word wherever it is named:
  `ESC stop` while a turn runs, `ESC close` for a list or a slider under the prompt, `ESC back`
  for the agent list, an opened agent and a screen, `ESC cancel` for mail, `ESC keep` for a stop that
  waits; `↑↓ move` in a list and `↑↓ scroll` in a text. A box names its own keys on its last row; the
  status line then names only `^O whole request`. The rows of every state are drawn in
  [statusline.md](statusline.md#keys).
- `↑ ↓ j k` move; `Enter` opens or confirms; `Ctrl+O` is the pager (on a folded paste it opens that
  paste alone); `Ctrl+C` clears the draft and on an empty one, twice, leaves. `Alt+↑↓` (and `[` /
  `]` in the `Ctrl+O` output pager) jump to the previous or next user prompt, landing unpinned. In
  the pager, `/` searches smart-case across wrapped rows (`Enter` keeps the match, `n` / `N` move
  to the next or previous match, `Esc` cancels typing without moving); `/find TEXT` opens the pager
  at the first match from the prompt. On a folded paste, `Tab` unfolds it in place and folds it
  back.
- Resizing the terminal width re-wraps the transcript while keeping the scrolled top anchor and any
  active selection on the same block and logical offset (`Place`).
- Destructive actions take two keys and fix their target first: `x` then `y` stops the agent that
  was focused at `x`, by identity, not by row.
- Moving, opening and closing never produce an engine event: they change what the operator sees
  and nothing any agent sees.
