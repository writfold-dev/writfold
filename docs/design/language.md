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
  line is given the time, so the golden frames give it a fixed one. Nothing else ticks: a duration in
  the transcript (`3.4 s`) comes from the call's outcome event.
- **What the operator typed is always in sight.** A message sent during a turn stands dim over the
  prompt until the model has it, and goes back to the editor if it will not be sent.
- **A hint shows only while its key does something.** The second status line lists live keys only.
- **A field the harness does not know is left out**, not shown as `n/a`.

## The frame

Top to bottom, as in Claude Code: the closed blocks, the open block, the prompt between two rules,
the boxed status line, and under it the agent rows. See [screens.md](screens.md#01-launch)
and the diagram in the RFC's "The frame".

- **The session has the whole screen**, the prompt and the status box on its last rows. The
  transcript scrolls above them. Nothing under the prompt changes height for a passing word: a row
  more would move the text under the pointer.
- **Closed blocks never change**; only the open block, the prompt and the status box repaint. Inline
  (`[screen] mode = "inline"`) closed blocks are written to the shell's scrollback once.
- **Selecting copies**, and the status line says so. Selected cells are shown reversed, so they read
  on any fill and without colour.
- **The status box is two lines**, open on the right: facts first (model, branch, `ctx N%` with its
  meter, agents, `owes:`, uncertain calls, session id), then what the session is doing (`»`) and
  its live keys. Neither line wraps.
- **Agent rows exist only while a child does.** No lone `main` row.
- **The pager and an opened agent take the whole screen.** Leaving either gives the session back
  as it was.

## A call, its result, its receipt

- **The head is `● Tool(subject)`**, the tool's name bold, anything after the subject dim. The
  glyph says the state: amber running, green returned, red failed or refused.
- **A running call shows its last four rows** under `⎿`, with `… N earlier lines` above. Reason:
  the open block has a fixed height, so the frame stays still.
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
whole sentence is printed instead. A refusal is never folded. The second showing says `2nd time,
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
- **Open on the right**, like the status box: `╭─ title`, `│ rows`, `╰─ keys`.

## Colour means something

Ten tones, no decoration; the table is in [palette.md](palette.md).

- **Accent (coral)** is the harness's own voice: the prompt `❯`, the model's text bullet, `»`.
- **Green, red, yellow** are outcomes: returned, failed or refused, owed or `next:`.
- **Periwinkle** is only for what the harness did itself (`◆`).
- **Amber** is a child agent or a call still running; **dim** is secondary text; **faint** is
  chrome (gutters, rules, corners).
- **Plain text keeps the terminal's own foreground** and bold is bold in that foreground, so a
  light terminal stays readable.
- Fills mark rows, not words: the band behind a sent prompt or a focused row, green and red behind
  a diff.
- **Nothing is said by colour alone.** A refusal has its `✗`, a diff row its sign, the focus its
  `❯`, a receipt its coverage word, an owed thing the word `owes`.

Adding a tone needs an RFC change: the palette is closed on purpose.

## Meters and day cells

Planned, in the [usage limits RFC](../rfcs/2026-12-22-usage-limits-and-activity.md); drawn in
[commands.md](commands.md#usagelimits).

- **A meter is `▰▱`**, amber on faint, as the context meter is. It shows a share the provider
  stated and nothing else. No cell is lit at 0 and all are lit only at 100%, so the meter never
  says "empty" or "full" unless the number does. Colour marks no threshold.
- **A day is one cell whose height is its level**: `·` for none, then `▁ ▃ ▅ ▇`. The level is
  read without colour, and a legend states its bounds as numbers. In ASCII the levels are
  `1 2 3 4`.
- **Unknown is blank, not zero.** A day before the record began, or a limit no response stated,
  is left out.
- **A time is written as a time** (`resets 22 Dec 17:40`), never as a countdown: a printed block
  does not change.

## The model's text, and what a receipt leads with

Planned, in the [markdown RFC](../rfcs/2026-12-22-markdown-in-the-transcript.md) and the
[receipts RFC](../rfcs/2026-12-22-receipts-that-say-what-happened.md); the first is drawn in
[commands.md](commands.md#markdown).

- **Markdown is laid out, not decorated.** A heading and `**bold**` are bold and lose their marks.
  Inline code keeps its backticks, faint: the ticks are the sign that it is code, so no tone is
  spent on it. A fenced block keeps every space behind a faint `│` and is never wrapped by word;
  a row that is cut goes on behind `┆`. A table is aligned when it fits. There is no syntax
  colouring.
- **Without attributes the marks stay.** `NO_COLOR` cannot draw bold, so `##` and `**` are shown
  as written. The layout is the same.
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
- **No chrome row wraps.** The status box drops, in order: the session id, the agent count, the
  meter's cells (`ctx N%` stays), then cuts the branch with `…`. `owes:` and `uncertain` are
  never dropped. The second line drops whole hints from the right, never half a hint. An agent row
  cuts what the agent is doing and keeps the request count and the mail flag.
- **A box wraps inside its left edge**, and a command is never cut: the operator must see all of
  what they approve.
- **`NO_COLOR` or a dumb terminal** writes no escape sequence. **A non-UTF-8 locale or
  `WRITFOLD_ASCII=1`** maps every glyph to ASCII, one cell for one cell (`●` `*`, `✗` `x`,
  `❯` `>`, `⎿` `|`, box corners `+`, `▰▱` `#.`). The full map is in the RFC's "No colour and
  ASCII". Both are drawn in [screens.md](screens.md#31-no-colour-ascii).

## Keys

One owner has the keys at a time: the prompt, the agent list (which includes an opened agent), the
box, or the pager. The table is in the RFC's "Keys". The habits to keep:

- `Esc` interrupts at the prompt and goes back everywhere else; `q` also goes back.
- `↑ ↓ j k` move; `Enter` opens or confirms; `Ctrl+O` is the pager; `Ctrl+C` clears the draft and
  on an empty one, twice, leaves.
- Destructive actions take two keys and fix their target first: `x` then `y` stops the agent that
  was focused at `x`, by identity, not by row.
- Moving, opening and closing never produce an engine event: they change what the operator sees
  and nothing any agent sees.
