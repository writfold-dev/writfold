---
rfc: "2026-12-18-harness-final-design"
title: "The harness's final design: one look and one set of keys for every screen"
status: accepted
implementation: in-progress
authors: [Fable]
created: 2026-12-18
updated: 2026-12-24
issue: "https://github.com/writfold-dev/writfold/issues/556"
milestone: "Harness: backlog"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The harness's final design

The harness has been drawn four times: by the code on main, by the
[machinery](2026-12-18-harness-machinery.md),
[subagents](2026-12-18-subagents-and-tools.md) and
[operator decisions](2026-12-18-operator-decisions.md) RFCs, by the
Screens and Decisions pages of the site, and by three alternative layouts
(Quiet, Workshop and Ledger). They disagree in places. This RFC is the one
design an implementer builds from. Where two sources conflict it decides,
and says why in one line.

Mocks of every state, in session order:
[writfold.dev/harness.html](https://writfold.dev/harness.html). The boxes
in detail: [decisions.html](https://writfold.dev/decisions.html). The
alternatives, kept as an archive:
[harness-ideas.html](https://writfold.dev/harness-ideas.html).

No product code changes with this RFC. The gaps between it and main are
slices with issues, listed at the end.

## Summary

- The presentation is Workshop's: a call's head, its result in parts, a
  visible diff, one receipt line. The way an agent is opened is Ledger's:
  only the transcript is swapped; the prompt, the status box and the agent
  rows stay where they are.
- (Amended 22 December 2026, #873: the session has the full screen by
  default. What follows is `[screen] mode = "inline"`.) The renderer stays
  as built: an inline live region over the terminal's own scrollback, the pager and the opened agent on the alternate screen,
  Claude Code's palette.
- The screen says only what the harness knows. The transcript has no clock.
  (Amended 22 December 2026: a [working line](2026-12-22-talk-while-it-works.md)
  with the time and tokens stands over the prompt during a turn.) A key hint is shown only while its key does something.
- A rule's deny stays a deny. A step that is only *owed* may be passed
  once by the operator, after two refusals. That is already the proved
  law. This RFC adds that such an approval meets nothing: the step stays
  owed until it is met, and the turn cannot end as done before then.

## Priorities

In this order. A later one never overrides an earlier one.

1. **Correct and deterministic.** What the screen says is true, and the
   same events paint the same frame.
2. **Like Claude Code.** Its palette, glyphs, prompt, numbered dialogs and
   agent list, wherever rule 1 allows.
3. **Fast.** The machinery RFC's budgets, unchanged.

## Determinism

A frame is a pure function of four things: the view events so far, the
log of keys, the terminal's width and height, and the theme chosen at
start.

- Nothing on screen reads a clock, the environment or the terminal after
  start. A duration shown (`3.4 s`) comes from the call's outcome event.
- A block that is closed never changes. It is written to the scrollback
  once.
- Every reducer of keys (the prompt, the list, the box) is pure. Focus is
  an identity (an agent, a request), never a row number.
- Moving, opening and closing produce no engine event. They change what
  the operator sees and nothing any agent sees.
- The check is a set of golden frames: a tape of events and keys in, rows
  out, at 100 and 60 columns and in ASCII (#557).

## The frame

Top to bottom:

```text
(scrollback: closed blocks, written once, the terminal's to scroll)
● open block: streaming text, or a running call's last 4 rows        live
──────────────────────────────────────────────────────────────────
❯ To main │ the draft                                                prompt
──────────────────────────────────────────────────────────────────
╭─ fable-5.2 · fix/timeout-default · ctx 18% ▰▰▱▱▱▱▱▱ · 3 agents     status
╰─ » 2 spawns running · ↓ agents · esc interrupt · ctrl+o output
  ● main        waiting on 2 spawns · 19.4k tokens                   agents
    ○ reviewer    Read(src/config.rs) · 1/20 · 3.2k tokens
```

- **The live region** is at most 12 transcript rows, then the prompt (one
  to six rows between two rules), the two-line status box, then the agent
  rows. As built.
- **The operator's box** takes the place of the prompt and its rules while
  a request is open. The draft is kept and comes back.
- **Agent rows** show only while a child exists. With no child the status
  line says enough, and there is no lone `main` row.
- (Amended 22 December 2026.) The status box gains a first line that says
  where the session is (#949), an agent row puts its numbers at the right
  edge (#947), and a background task is a row after the agents (#950). See
  "The status box", "Subagents" and "Background tasks"; the frames are in
  [`docs/design/status.md`](../design/status.md) and
  [`docs/design/agents.md`](../design/agents.md).
- **The alternate screen** is used for two things: the pager (Ctrl+O) and
  an opened agent. Leaving either gives the inline session back unchanged.
  (Since #873 the session itself has it too, by default. Amended
  22 December 2026: `/usage` is a third such view, #961.)

## Glyphs and tones

As built in `theme.rs` and `line.rs`. Nothing is added to the palette.

| Glyph | Means | Tone |
|---|---|---|
| `❯` | the prompt; the focus lane of a row or an option | accent |
| `●` | model text (accent); a call: running (amber), returned (green), failed or refused (red); the root agent (green) | by state |
| `◆` | something the harness did itself: an injection, a delivery | host |
| `⎿` | a row under a head | faint |
| `✗` | a refusal; a stopped agent | bad |
| `○` `✓` | a child at work; a child done | faint, good |
| `✉ N` | N mails wait for this agent's next request | accent |
| `»` | what the session is doing | accent, or warn when something is owed |
| `▰▱` | the context meter, eight cells; a share on `/usage` | amber, faint |
| `▪ ■` `·` | a day of the `/usage` calendar: a light or a heavy quarter; none | four steps of amber, faint |
| `▁ ▃ ▅ ▇` | the same day where four tones cannot be told apart | amber |
| `╭─ ╰─ │` | the status box and the operator's box, open on the right | faint |

Fills: the band behind a sent prompt, green and red behind diff rows, the
band behind a focused row. `next:` is always yellow. A receipt takes the
tone of its coverage.

## Blocks

**Prompt.** `❯ text` on the band, bold. Committed when sent.

**Text.** `● ` in the accent, the text plain, wrapped by word. While it
streams it is the open block; the second status line says `writing`.

**Call and result.** The head is `● Tool(subject)`, the tool's name bold,
anything after the subject dim (`· outside`, `· network`). While it runs
the glyph is amber and its last four output rows show under `⎿`, with
`… N earlier lines` above them. When it returns the glyph turns green, or
red if the call failed.

**Receipt.** A result ends in one line:

```text
  ⎿ partial · L90–L95 · 178 lines left · #4
  ⎿ complete · run:cargo@4f2a91c+worktree · #3
  ⎿ unknown · run:gh@5c3e7b1 · approved once by you (#27) · #28
```

Coverage first, then the extent or source, what is left, how it was
approved, and the ledger record's number. It is a pure function of the
trailer the model was given (`# coverage=… source=… record=…`). Complete
is green, partial amber, unknown dim. A trailer that does not parse is
printed as it is. The pager prints the trailer itself under the receipt
line, byte for byte.

**Edit.** Each replaced row with its line number, on the red or green
fill:

```text
● Edit(src/config.rs)
      92 -         .unwrap_or(Duration::from_millis(50))
      92 +         .unwrap_or(Duration::from_millis(5))
  ⎿ complete · L92 · 1 exact replacement · sha256 9d0c…41aa → 3fa9…e1b2 · #6
```

An edit that was not applied has a red head, the reason in red, and
`unknown · nothing written`.

**Refusal.** Under the head of the call it refused, four parts in one
order:

```text
● Edit(src/config.rs)
  ⎿ ✗ refused at pre-tool by rule guidelines-first
    owes  a read of docs/rust.md, reported by the harness
    rule  .writfold/guards/guidelines-first.toml
    next: read docs/rust.md
```

What was refused and by which rule (red); what is owed, or the rule's own
sentence (plain); the rule's file (dim); one `next:` line (yellow, always
last, always present). The parts are fields from Core's judged rows, never
cut out of a sentence. If a part is missing, Core's whole sentence is
printed in its place. A refusal is never folded. The second showing of the
same refusal says `2nd time, the same call`. A refusal with no call (stop,
session start, prompt) has no head and starts at `✗`.

**Host block.** `◆ Kind(name) · why`, its rows under `⎿`, and a receipt.
Session start, a skill, a prompt lookup, delivered mail, a reconciled
journal.

**Notice.** `· text`, dim. One line the harness says about itself.

## The status box

```text
╭─ model · branch · [confirm ·] ctx N% ▰▰▱▱▱▱▱▱ · N agents · owes: … · N uncertain calls     session id
╰─ » what it is doing · the keys that act now
```

- The fields are typed and in that order. A field the harness does not
  know is left out. `owes:` and `N uncertain calls` are yellow.
- `N uncertain calls` counts calls with an intent and no outcome: after a
  stop, an interrupt or a resume.
- The second line lists only live keys. Idle: `idle · ctrl+o output ·
  ctrl+c clear, twice to exit`. Working adds `esc interrupt`. With agent
  rows it adds `↓ agents`. In the list, an opened agent, a stop to confirm
  or a box, it shows that mode's keys instead.
- Neither line wraps. See "Narrow terminals".

**Amended 23 December 2026: a limit nearly used (#885).** When the newest
statement of limits puts a window at 90% or more and that window has not
ended, the second line gains `5 h 92%` in yellow after the agent count: the
window's length, or else the provider's name for it, and the stated share.
With several, the largest share. It goes when a later response states less,
or once the reset time has passed, at the next frame drawn for another
reason. No timer is added.

**Amended 22 December 2026: the place line (#949).** The box has three
lines:

```text
╭─ folder · branch · clean | N changed · ahead N · behind N                        session id
│  model · Using ChatGPT plan · [confirm|auto] · ctx N% ▰▰▱▱▱▱▱▱ · N agents · N tasks · owes: … · N uncertain calls
╰─ » what it is doing · the keys that act now
```

- **Why a line of its own.** The owner started a session in the home folder
  and the only sign was a missing branch. The folder, the branch and the
  tree's state do not fit beside the model, the sign-in words, the mode and
  the meter at 100 columns, and what warns must never be dropped to make
  room. A third line costs one row of transcript and keeps both lines
  whole.
- **The folder** is the session's working folder, the home folder written
  `~`, in the terminal's own foreground: it is the first thing read.
- **The branch** is dim, as before; a detached HEAD is `detached at
  4f2a91c`.
- **The changes** are `clean` or `N changed`: the paths `git status`
  lists. `ahead N` and `behind N` are against the upstream as last fetched,
  each only when it is not zero. The harness never fetches for it.
- **Read, never watched.** One `git status --porcelain=v2 --branch` off the
  screen's thread, when the session starts, after a call that can change
  the tree and when a turn ends. Never on a timer, so an idle session still
  asks for no wake. The line shows the last answer; a change made outside
  the session is seen after the next call or turn.
- **Not known is said.** `clean` is always written when it is known, so a
  missing count is "not known yet". A read that takes more than two seconds
  is abandoned, and the line reads `changes not counted` until one arrives
  in time. This is the one place where the rule "a field the harness does
  not know is left out" is not enough: leaving the count out of a huge tree
  for a whole session would read as clean.
- **A wrong place warns.** `not a repository`, and in the home folder `your
  home folder, not a project`, in the warning tone, in place of the branch.
- **Not chosen:** the folder at the right edge of the first line in place
  of the session id (it does not fit beside `owes:`), a folder name without
  its path (two checkouts of one project read alike), glyphs for ahead and
  behind (`↑ ↓` have word fallbacks in ASCII, and `+1 -2` reads as a diff),
  and a count that refreshes every few seconds (a timer in an idle session,
  and seconds of `git status` in a large tree).

## Keys

One owner has the keys at a time: the prompt, the agent list (which
includes an opened agent), the box, or the pager.

| Owner | Key | Does |
|---|---|---|
| Prompt | typing, `Enter`, `Alt+Enter` | edit, send to the addressee, a new line |
| Prompt | `Esc` | interrupt what is running |
| Prompt | `↓` on the draft's last row | to the agent list, when rows show; the draft stays |
| Prompt | `Ctrl+O` | the pager |
| Prompt | `Shift+Tab` | auto or confirm |
| Prompt | `Ctrl+C` | clear the draft; on an empty one, twice to leave |
| List | `↑` `↓` `j` `k` | move the focus |
| List | `Enter` | open the focused agent |
| List | `m` | one line of mail to the focused child |
| List | `x`, then `y` | stop the focused child |
| List | `Esc` `q` | back to the prompt |
| Opened agent | `↑` `↓` `j` `k` `PgUp` `PgDn` `g` `G` | scroll; it follows the end while at the end |
| Opened agent | `Tab` | the next agent |
| Opened agent | `m`; `x`, then `y` | mail; stop, as in the list |
| Opened agent | `Esc` `q` | back to main |
| Box | as in the operator decisions RFC | |
| Pager | `↑` `↓` `j` `k` `PgUp` `PgDn` `g` `G`; `Esc` `q` `Ctrl+O` | scroll; close |

Mouse reporting is on only while agent rows show (owner, 18 December). A
press on a row focuses it, a press on the focused row opens it, a press on
`main` returns. The wheel opens the pager. Shift-drag selects.

### The prompt editor's keys

Added 22 December 2026 (#917), under the owner's standing approval. The
prompt took characters, Enter, the arrows, Home, End, Backspace and Delete
and nothing else. These are the keys of a shell's line editor, as a fixed
table. There is no keymap language, and Vim motions stay their own issue
(#479).

| Key | Does |
|---|---|
| `Ctrl+A`, `Home` | to the start of the line |
| `Ctrl+E`, `End` | to the end of the line |
| `Ctrl+B`, `←`; `Ctrl+F`, `→` | one character back; forward |
| `Alt+B`, `Ctrl+←`; `Alt+F`, `Ctrl+→` | one word back; forward |
| `Ctrl+W` | delete back to the last blank |
| `Alt+Backspace`; `Alt+D` | delete the word before; after |
| `Ctrl+U`; `Ctrl+K` | delete to the start of the line; to its end |
| `Ctrl+Y` | put back what the last of those deleted |
| `Ctrl+D` | delete the character under the cursor; on an empty prompt, leave |
| `Alt+Enter`, `Ctrl+J`, `\` then `Enter` | a new line; the `\` goes |

- A line is a row the operator wrote, not a row the terminal wrapped.
  `Home` and `End` went to the ends of the whole text; they now go to the
  ends of the line.
- A word, for `Alt` and `Ctrl+←→`, is a run of letters, digits and `_`.
  `Ctrl+W` deletes to the last blank, as a shell does, so it takes a whole
  path.
- No key of this table is one of the prompt's others (`Ctrl+O`, `Ctrl+C`,
  `Shift+Tab`, `Esc`).

Nothing is proved: the editor is a pure function of its state and a key,
and no rule or record reads it. It is checked by property tests: the
cursor is always on a character boundary inside the text; a movement key
never changes the text; a delete followed by `Ctrl+Y` gives the text back.
Wide and combining characters are in the generator.

## The operator's box

As the operator decisions RFC sets out. Decided here:

- **Vertical, numbered, one focused row**, as Claude Code's dialogs are,
  with `y` and `n` on a permission box.
- **Every permission box starts on No.** A question starts on its first
  option. So Enter on a box nobody has read never widens anything.
- **The box shows the thing itself.** For `run`, the command's exact
  bytes. For an edit, the replacement rows.
- **After the answer** the box is gone and the call is one block. Its
  receipt says `approved once by you (#N)` or `approved for this session
  by you (#N)`. A refusal by the operator is a refusal block: `✗ refused
  by the operator`, the operator's words if any, and a `next:` line.
- **A run outside the sandbox is never `complete`.** What it changed
  outside the work tree was not observed, so its coverage is `unknown`.

The four permission boxes, in the order a command should ask: the network;
one named folder; outside the sandbox; and an owed step (below).

## Subagents

**Rows.** `glyph name  doing · requests/budget · tokens · ✉ N`. Children
are indented under their parent in spawn order. Tokens show only when the
provider reported them. Past four rows the list follows the focus and a
count line says what is folded. As built, plus the request count and the
mail flag.

**Amended 22 December 2026: the numbers at the right edge (#947).** The
owner, using it: the tokens "are not displayed on the right properly", and
a row should read as Claude Code's does, the name, what it is doing now,
then the time and the tokens at the right.

```text
  ● main          waiting on 2 agents                                         4m 12s · 19.4k tokens
    ○ reviewer    Read(src/config.rs)                                 3/20 ·    48s ·  3.2k tokens
    ○ tester      ✉ 1 · Run(cargo test -p harbor timeout)             7/20 · 1m 05s · 12.4k tokens
```

- **The right side** is the request count (when a budget is known), the
  time and the tokens, each right-aligned in a column as wide as its widest
  cell among the rows shown. A cell a row does not have is blank.
- **The time** is the agent's own: for a child from its spawn to the end of
  its turn, where it stops; for main the turn's, the one the working line
  shows. The edge gives it, as it gives a running call's, so a tape gives a
  fixed one. The rows are painted with the working line, which already
  paints while any child runs: no timer is added.
- **The tokens** are the provider's total over the same span: a child's
  since its spawn, main's since the turn began. Not reported is blank.
- **The words** say one state: `waiting for the operator` (amber) or
  `asked · 2nd in line`; the head of the call that runs; `waiting on
  reviewer` or `waiting on N agents` when every call it runs is a spawn;
  `writing`; `thinking`; `starting`; or how it ended: `done`, `stopped by
  you`, `ended with work owed`. The task a child was given is not on the
  row. It is long, it would flicker in and out as calls come and go, and it
  is the first row of the opened agent.
- **The name** is the last part of the agent's address, so a second
  reviewer is `reviewer#2`, the name mail uses.
- **The mail flag** moves before the words (`✉ 1 · `), so that cutting the
  words never cuts it and the numbers keep their column.
- **The count line** carries the folded rows' tokens in the tokens column.
- **Elsewhere, the same pair in the same order.** The first row of an
  opened agent ends with its time and tokens. The row of a finished spawn
  that holds the host's line about the child is laid out from its fields:
  `tester · 4 calls · 1 uncertain · 3/20 requests · 1m 05s · 9.9k tokens`;
  the time is the spawn call's measured time and is left out when the view
  did not measure it (a resumed session). The pager shows the line as the
  model got it.

This replaces "Tokens go first" under "Narrow terminals": see there.

**The prompt is addressed.** While agent rows show, the prompt reads
`❯ To main │`. With no child it is the bare `❯`.

**Opened.** `Enter` on a row swaps the transcript for that agent's, on the
alternate screen, with the prompt, status box and rows drawn at the bottom
where they were. The first row is a breadcrumb: `main › tester · working ·
given: read, edit, run`. The draft is still addressed to main. The second
status line reads `tester · rows 1–10 of 10, following` and the keys.

**Mail.** `m` readdresses the prompt for one line: `❯ To tester ✉ │`.
`Enter` sends it; `Esc` cancels and the draft to main comes back. In the
recipient's transcript: `◆ Mail(operator → tester) · queued: delivered
with tester's next request`, and later `◆ Mail(operator → tester) ·
delivered with this request`. The sender's side of agent mail is its call,
`● Mail(reviewer → tester)`. The recipient's row carries `✉ N` from send
to delivery.

**Stop.** `x` asks on the second status line: `stop tester?
Run(cargo test -p harbor timeout) is running · y stop · any other key
keeps it`. `y` stops that agent. The target was fixed at `x`, by identity.
The parent's spawn call then reads:

```text
● Spawn(tester)
  ⎿ stopped by the operator
    Run(cargo test -p harbor timeout) was interrupted. Effects unknown. No result was recorded.
  ⎿ agent=tester calls=4 reads=1 edits=2 runs=2 uncertain=1 requests=3/20 tokens=9.9k
  ⎿ unknown · agent:2 · #19
```

**Finish.** A child's report is its last message, then the host's line
from the journal, then a receipt. When the root's turn ends, the rows go,
and the status line keeps `N uncertain calls`.

**Background tasks** (added 22 December 2026; the view is #950, and it
waits for #951, which decides what a task is). A command an agent left
running is a row after the agent rows, in the same list and under the same
keys: `○ task 1  npm run dev -- --port 4010 … since 14:02 · 214 lines`.
`Enter` opens its output, `x` then `y` stops it. The status box counts
them (`N tasks`). A task shows the time of day it started and not a count
of seconds: it outlives the turn, and a row that ticked would wake an idle
session every second. Nothing runs in the background today, so nothing of
this is built before #951. (Decided 23 December 2026 by
[background tasks](2026-12-23-background-tasks.md): Esc ends the turn and
not the main agent's tasks, so the rows stand under an idle prompt; a
task that ended while the session was idle may wake the model, at most
three times.)

**A child asks.** The box's head is the agent's address (`main/tester
asks`), its right side `1 of 2`, and its last row names what is next in
line. The rows say `waiting for the operator` and `asked · 2nd in line`.

## The pager

As built: the whole transcript on the alternate screen, every agent's
rows (a child's marked `name │`), nothing folded, one status line at the
bottom. Added: each receipt line is followed by the trailer the model was
given.

## Narrow terminals

The design is drawn at 100 columns and holds at 60.

- Transcript rows wrap by word under their own gutter. A refusal's parts
  wrap; they are never cut.
- The prompt wraps by cell.
- No chrome row wraps. The status box's first line drops, in order: the
  session id, the agent count, the meter's cells (`ctx N%` stays); then it
  cuts the branch with `…`. `owes:` and `uncertain` are never dropped.
- The second line drops whole hints from the right. A hint is never cut in
  the middle.
- An agent row cuts what the agent is doing, and keeps the request count
  and the mail flag. Tokens go first.
- (Amended 22 December 2026, #947: the numbers stay and the words go.) An
  agent row cuts its words with `…`; when they would have fewer than ten
  cells the word `tokens` goes from every row, then the request count,
  then the rest of the words. The time and the token count are whole from
  40 columns, the mail flag at every width.
- (Amended 22 December 2026, #949.) The place line drops, in order: the
  session id, ahead and behind, the folder down to its last name, the
  branch cut with `…` to twelve cells, the count of changes, the branch;
  then the folder is cut. The facts line drops the meter's cells first,
  then the count of tasks, the count of agents, `ctx`, the mode, the plan;
  then the model is cut. A warning is never dropped.
- (Amended 24 December 2026, [approval modes](2026-12-24-approval-modes.md),
  drawn in [`docs/design/modes.md`](../design/modes.md).) The mode stands
  first on the facts line, as its name and the words that say what it asks,
  in every mode. The line gives way one step at a time until it fits with
  one cell free at the right edge: the meter's cells; the way of paying; the
  counts of agents and tasks; the words of the mode (its name and `network
  on` stay); `ctx N%`; the effort; the model, cut and then dropped; and last
  the dim share left, so `weekly N% left` is still there at 80 columns. The
  words of `OPEN · no sandbox · nothing is asked` never shorten. The name of
  the mode, `network on`, `owes:`, `uncertain` and a yellow or red share
  left are never dropped. This replaces the order for the facts line in the
  item above, and the place of `Using ChatGPT plan` in the decision of 22
  December below.
- A box wraps its text inside its left edge. A command is never cut.

## No colour and ASCII

`NO_COLOR` or a dumb terminal writes no escape sequence. A locale without
UTF-8, or `WRITFOLD_ASCII=1`, maps every glyph to ASCII, one cell for one
cell where it can: `●` `*`, `○` `o`, `◆` `+`, `✗` `x`, `✓` `v`, `❯` `»`
`›` `>`, `⎿` `│` `|`, `╭` `╰` `+`, `─` `-`, `▰` `#`, `▱` `.`, `▪` `o`, `■` `#`, `▁ ▃ ▅ ▇` `1 2 3 4`, `←` `<-`, `…` `~`,
`·` `-`, `✉` `@`.

Nothing is said by colour alone. A refusal has its `✗`, a diff row its
sign, the focus its `❯`, a receipt its coverage word, an owed thing the
word `owes`.

Added 22 December 2026 with #948: `┼` `+` and `▎` `>`. With #884, for a day cell of `/usage`: `▪` `o`, `■` `#`, `▁ ▃ ▅ ▇` `1 2 3 4`;
in ASCII the calendar writes the digits `1` to `4` itself.

## Conflicts, decided

| Question | Sources | Decided | Why |
|---|---|---|---|
| Layout | Quiet, Workshop, Ledger | Workshop's results, Ledger's switching | Results in parts can be checked; one transcript at a time keeps each frame a function of one stream |
| Split view | Workshop | No | Two live streams in one frame, and too little room for each |
| A number on every event | Ledger | No | The receipt's record number is already the reference |
| Opening an agent | Code: the pager, filtered. Ledger: swap above a fixed prompt | The alternate screen, with the prompt, status and rows drawn fixed | Main's history is in the terminal's scrollback and cannot be swapped out of it inline |
| The trailer or a receipt line | Code and Screens: the trailer. Ideas: a sentence | A receipt line computed from the trailer; the trailer in the pager | The operator reads coverage at a glance, and the bytes the model got are one key away |
| The trailer's colour | Code: always green | By coverage | Green on `coverage=unknown` says more than is known |
| A refusal's shape | Code: one sentence. Screens: head and sentence. Ideas: three short lines | Head, then four parts from Core's fields | The parts are data Core already has; a sentence cut by the view could be cut wrong |
| The approval dialog | Ideas: three inline buttons, `←→`. RFC: a numbered box | The numbered box | It is Claude Code's, it has room for the command, and it starts on No |
| Where a permission box starts | RFC: on No for `outside` only | On No for every permission box | One rule for the hand |
| A spinner or elapsed time | Claude Code has both | Neither in the transcript; both in the working line (amended 22 December 2026, #874) | The owner could not tell a slow model from a hung tool. The line is never committed, so the same events still give the same transcript |
| Key hints | Code: the same in every state | Only keys that act now | `esc interrupt` on an idle session is not true |
| Typing in an opened agent | Subagents RFC: typing mails it. #530: the draft stays to main | `m` starts mail; other letters scroll or do nothing | A slip of the hand must not mail an agent, and the scroll keys stay |
| Stop in an opened agent | Code: `Ctrl+X`. List: `x` | `x` then `y` in both | Letters are not text in either place, so one key serves |
| Entering the list | Code: `↓` on an empty prompt | `↓` on the draft's last row | Claude Code's rule; the draft is kept either way |
| The mail flag | Subagents RFC: `✉ 1 from reviewer` | `✉ N` | It survives a narrow row; the sender is in the transcript |
| A lone `main` row | Decisions page: shown | Not shown | As built: rows appear with the first child |
| Passing a rule-refused edit | Ideas: "Allow just this edit". RFC: a deny stays a deny | Both, for different refusals | See the next section |

## An owed step may be passed once; a deny may not

**The conflict.** An alternative mock lets the operator allow a
rule-refused edit once ("Allow just this edit before the changelog
entry?"). The operator decisions RFC says a rule's deny stays a deny in
every mode. The lead's proposal: allow a once-only operator override,
recorded as the operator's decision and never the agent's, with the
rule's obligation still owed until met.

**The laws already tell two refusals apart.** `Calculus.SitePolicy` has
`Refusal.rule` and `Refusal.owed`. A refusal is *owed* only when every
refusing rule offers a way past (`refusal::kind`); when unsure, it is a
rule's deny.

- `deny_rule_never_escalates`: a rule's own deny is a deny however often
  it is shown. `vendor/` is never edited by hand. No box, no approval.
- `escalate_asks_after`: a refusal for something owed becomes a question
  once it has been shown twice, and "answering that question is an
  approval of this exact call".

The mock's refusal is of the second kind: `changelog-entry` owes an entry;
it does not forbid the edit. So the proposal is right for owed refusals,
and for those it is already the proved law (#483, with the box of #551).
It is wrong for a rule's deny, and it is not adopted there.

**Decision.** Adopt the proposal for owed refusals only. No proved law
changes. `rule_deny_stays` and `approval_never_lifts_deny` stand as
written: the owed path reaches the operator as an `ask` from `escalate`,
never as a deny that an answer lifted.

**What is added.** The proposal's last clause was not yet a law: the
obligation is still owed. Two statements, to be proved in #544 before the
box is wired:

| Law | Statement |
|---|---|
| `approval_meets_nothing` | An operator's answer records no witness. The set of things a rule can read as met is the same after `Answered(k, a)` as before it, for every answer. So the rule that refused refuses the next call it matches. |
| `passed_owed_not_settled` | A turn in which an owed step was passed by approval ends `Settled` only if that step has since been met: the rule's requirement, judged again with no approval, passes. Otherwise it ends `Unsettled` with that step owed, under the stop site's existing bound. |

As they will be written (not yet compiled):

```lean
namespace Calculus.Approval

/-- What rules read as met. An answer is not in it. -/
theorem approval_meets_nothing (met : Met) (k : Consult) (a : Answer) :
    (step (st with met) (.answered k a)).met = met

/-- `passed` holds the owed steps an approval passed this turn. -/
theorem passed_owed_not_settled (st : State) (h : ∃ o ∈ st.passed, ¬ st.met.has o) :
    st.ended ≠ some .settled

end Calculus.Approval
```

Mutants that must break them: an approval that records the owed witness;
a turn that settles with a passed step unmet; a passed step dropped from
`passed` by anything but being met.

**On screen.**

- The box is titled `main asks to pass an owed step`. It shows the exact
  call (for an edit, its rows), the rule, what is owed, and `adds  this
  exact call passes once · the entry is still owed · recorded as yours`.
  The choices are once, no, and no with words. There is no session form.
  It starts on No.
- The call's receipt reads `approved once by you (#N) · still owes
  changelog-entry`.
- The status line shows `owes: changelog-entry` until the rule passes by
  itself.
- The same call, sent again, asks again at once. Another call the rule
  matches is refused, as before.
- A session with no operator never asks: the refusal stays a refusal
  (`no_operator_never_asks`). A child's owed refusal reaches the
  operator only if that child may ask at all (#552). By default it may
  not.
- The journal line is an `OperatorAnswer`. Nothing in the ledger says the
  agent met the step, because it did not.

## What this changes in the other RFCs

- **Operator decisions.** Every permission box starts on No. The laws
  `approval_meets_nothing` and `passed_owed_not_settled` join
  `Calculus.Approval` (#544). The box for an owed step shows the call's
  own rows.
- **Subagents and tools.** In the key table: `m` starts mail in the list
  and in an opened agent, and typing there does not; stop is `x` then `y`
  in both; `↓` enters the list from the draft's last row. The opened view
  keeps the prompt, status box and rows. The mail flag is `✉ N`.
- **Machinery.** Nothing. The renderer's layers and budgets stand.

## The gaps, as slices

In order. Each issue holds its acceptance checks. Tracker: #556.

| # | Slice | Issue | Accepted when |
|---|---|---|---|
| 1 | Golden frames: events and keys in, rows out, at 100 and 60 columns and in ASCII | #557 | Every state the code reaches has a golden file; a changed glyph fails with a row diff |
| 2 | Refusals under their call's head, in four parts | #558 | Each refusal ends in one `next:`; the words equal what the model got; a missing part prints Core's sentence |
| 3 | Receipt lines by coverage, the trailer in the pager, numbered diff rows | #559 | The line names the trailer's own coverage and `left`; the pager's trailer row is byte-equal |
| 4 | The status box: typed fields, live keys, the narrow rule | #560 | At every width from 40 to 120 no line wraps and `owes` or `uncertain` is whole; every hint names a handled key |
| 5 | ASCII and no colour: every glyph mapped, nothing by colour alone | #561 | The ASCII golden frames hold only ASCII; paired states differ with tones removed |
| 6 | The picker, finished: the addressed prompt, `↓` from the last row, `x` then `y`, the opened view with its fixed rows, click | #530 | The reducer tests and PTY tests listed there; a stop's target survives a roster change between `x` and `y` |
| 7 | A stop ends the process and writes the stop receipt | #529 | The spawn call reads as above; the status line counts the uncertain call |
| 8 | Mail: `m`, the addressed mail prompt, the two host blocks, `✉ N` | #528 | The flag is set at send and cleared by the request that carries the mail |
| 9 | The approval laws, with `approval_meets_nothing` and `passed_owed_not_settled` | #544 | Proved with their mutants before any box is wired |
| 10 | The operator queue; answers in the journal | #546 | As that issue says |
| 11 | The box: starts on No, shows an edit's rows, wraps at 60 columns | #551 | Golden frames of the four permission boxes and the question, at both widths |
| 12 | `run`'s reach ladder; the `ask` tool; modes; children asking | #547, #549, #550, #552 | As those issues say; their frames match this RFC |

Slices 1 to 5 need no new engine event except the refusal's fields
(slice 2). They can land before any provider work. An interactive session
on a real model (#453, #454) is not a gap of this design; every frame
here is reachable from the scripted engine.

## Open questions for the owner

Each has the default this RFC takes.

1. **The receipt line replaces the trailer in the live region.** Default:
   yes, with the trailer in the pager. The other choice keeps the trailer
   on screen as built and adds nothing.
2. **No spinner and no elapsed time.** (Changed by the owner on 22 December
   2026: see #874.) Default: none. A ticking clock
   could be made an event at a cost of a frame a second while idle.
3. **`m` before mail, in an opened agent too.** Default: yes. The
   subagents RFC had typing mail the agent at once.
4. **A passed owed step blocks a settled end.** Default: yes
   (`passed_owed_not_settled`). The lighter choice only shows it in the
   status line and the checkpoint draft.
5. **Two refusals before the box.** Default: keep the proved limit of 2.
   Asking on the first refusal would show more boxes and teach the hand
   to approve.
6. **Partial coverage is amber.** Default: yes. Amber is also a running
   call and a child's name; yellow is taken by `next:`.
7. **The Screens page is now one slider.** A context cut and deliver are
   not drawn there. Default: draw them when #457 and #469 start.

## Alternatives

- **Quiet as it stands.** Rejected: receipts in a sentence hide what a
  result covered, which is the thing the harness exists to show.
- **Ledger as it stands.** Rejected: a number on every row costs four
  cells of every line for a reference the receipt already gives.
- **Swap the transcript inline, with no alternate screen.** Rejected: it
  would have to erase scrollback the terminal owns.
- **Let an approval mark the owed step as met.** Rejected: the record
  would then say the agent did something it did not do.
- **Let an approval pass a rule's deny, once.** Rejected: it is what
  `deny_rule_never_escalates` exists to prevent, and it would make every
  absolute rule a question.

## Decision log

- 2026-12-18: Owner asked for one final design from the code, the RFCs,
  the Screens and Decisions pages and the three alternative layouts, with
  correctness and determinism first, then fidelity to Claude Code, then
  performance. Decided as set out here.
- 2026-12-18: Taken from the alternatives, as recorded on #530:
  Workshop's presentation and Ledger's switching; the addressed prompt;
  stop in two keys with an honest receipt; the mail flag; receipts that
  state coverage; the count of uncertain calls. Not taken: the split view
  and a number on every event.
- 2026-12-18: The override conflict. Adopted for owed refusals only, where
  it was already the proved law; not for a rule's deny. Added
  `approval_meets_nothing` and `passed_owed_not_settled` to #544.
- 2026-12-18: Owner asked that every final mock be shown in one slider
  like the home page's. The Screens page is that slider: 26 screens in
  session order, each marked built, partial or planned.
- 2026-12-18: Accepted under the owner's accept-by-default rule and the
  owner's blanket approval of the same day. The owner reviews, amends or
  rejects afterwards.
- 2026-12-22: The [daily commands](2026-12-22-daily-commands.md) and
  [sessions](2026-12-22-sessions-in-daily-use.md) RFCs add three things to
  this design, each drawn in [`docs/design/commands.md`](../design/commands.md)
  and each amending the tables here in the change that builds it: one list
  under the prompt for every command that lists something (#847); a field
  `Using ChatGPT plan` after the model in the status box, dropped after the
  mode and before the model is cut (#560); and the tree gutters `├ │ └` as
  faint chrome with an ASCII form (#855). No tone is added.
- 2026-12-24: The [approval modes](2026-12-24-approval-modes.md) RFC moves
  the mode to the front of the facts line and changes the order in which
  the line gives way ("Widths", amended item). The share of the plan left
  outlasts the mode's words; the words of `OPEN` never shorten.
- 2026-12-24: The owner, using the harness: the status box is not well
  organized, it shows the command, and its parts have one colour and one
  style. The owner chose three columns from the mocks of
  [`statusline.md`](../design/statusline.md) (#1380). When it is built it
  replaces "The status box", the facts line's order in "Narrow terminals"
  and the amendment of the same day above: three rows without a frame,
  left where the session is, in the middle how it runs, right what is
  left; no command, no state word, no session id and no counts on it; the
  keys in the terminal's own colour with `esc` first; one place for news.
  Both shares say what is left, the context's as a share of the cut. What
  each width shows depends on the width alone. The words of `OPEN` stand
  from 80 columns and its yellow name at every width, which reverses
  "never shorten". The model's name is bold and no longer `Accent`; the
  mode and the effort take tones the palette has, and a light table of the
  same tones is planned for a light terminal. No tone is added.
- 2026-12-22: `/usage` becomes a screen of its own on the alternate
  screen, with tabs, a fifth owner of the keys beside the prompt, the
  agent list, the box and the pager
  ([usage RFC](2026-12-22-usage-limits-and-activity.md), #961). A box that
  needs the operator closes it. The palette gains three steps of heat
  under `Amber` for a day cell (#884), and the glyphs `▪ ■` and `▁ ▃ ▅ ▇`.
  The start in a wrong folder (#952, policy #936) and the words around a
  copy (#953) are drawn in [`start.md`](../design/start.md) and
  [`select.md`](../design/select.md).
- 2026-12-22: The owner, using the harness: a row's tokens are not at the
  right, there is no time, and the status box does not say the folder or
  the state of the work tree. Amended here: an agent row's numbers at the
  right edge and never cut before its words (#947, which reverses "tokens
  go first" of 18 December); a place line on the status box (#949); a
  background task as a row of the agent list (#950, after #951). Frames:
  [`agents.md`](../design/agents.md), [`status.md`](../design/status.md).
  Accepted under the owner's standing approval.
