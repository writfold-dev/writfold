---
rfc: "2026-12-27-a-place-in-the-transcript"
title: "A place in the transcript: a block and an offset that survive a resize, a copy that takes text, and a painter that cuts rows and keeps no grid"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-27
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/1792"
milestone: "v0.6.0-dev.93"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A place in the transcript

A draft, for [#1792](https://github.com/writfold-dev/writfold/issues/1792),
beside [one owner of the screen](2026-12-27-one-owner-of-the-screen.md).
It answers the part of an outside read of the terminal interface that is
about drawing: styles on the text before it is wrapped, a transcript
that keeps its place through a resize, and a grid of cells with a cut
and a difference by cell in place of rows of text. Each claim was tested
against `origin/main` at `707844390` (v0.6.0-dev.91.7.2).

## Summary

1. **A place is a block, a part of it, and an offset in that part's
   text.** The top of
   the window and both ends of a selection are places. Rows are found
   from a place for the width at hand and are never kept across a width.
   So a resize, a block that grows, a fold and a replaced block each
   have a stated answer.
2. **A copy takes the laid lines, never cells or painted rows.** This is
   a law: the function that copies is given lines with their joins and
   their gutters marked, as today, and its two ends are places.
3. **The painter cuts every row at the width**, by whole glyphs, and the
   last column is used (step C5 of the layout kernel).
4. **A transcript that moves is scrolled**, not written again.
5. **Styles are spans over a block's text**, cut by the wrap as the text
   is.
6. **No grid.** Rows of text with spans stay the unit between layout and
   terminal. What a grid would give is taken by 3 and 4; what it would
   lose is 2.

## Motivation

Counted in process over a session of 100, 1,000 and 5,000 blocks, and
measured on the published program on a pseudo-terminal of 120 by 50.

**A change of width loses the place.** In full screen it throws the laid
rows away and lays the session again: 241,526 allocations, 32.6 MB and
12 ms at 5,000 blocks, 4.2 KB written. That cost is small. But a window
that was scrolled up is at the end afterwards, and the selection is
gone, in every run. A change of height keeps both. Inline has no place
to lose: what left the live region belongs to the terminal.

**A frame that scrolls writes the window again.** A token is 118 bytes
and a key 85. But 600 streamed words (3.6 KB of text) cost 115,649 bytes
in full screen and 61,306 inline, because each frame in which the
transcript moves up a row writes every row: 4,611 bytes at p95 in full
screen. The difference between frames is taken row by row at the same
index.

**The painter does not cut.** The layout leaves the last column free so
that no row reaches the edge. A row whose width it misjudges wraps at
the terminal and moves every row under it. It misjudges joined emoji
where the terminal joins them: 4 cells or 1 where tmux 3.8a draws 2
(#1771).

**Colours are found in finished rows.** The painter looks for a gutter
(`+ `, `- `, `│ `, `┆ `) in a row to find the code in it.

What does not hold: that every frame clones the session (only open
blocks; #1800), and that frames are kilobytes (only those that scroll).

## Behaviour

### A place

`(block, part, offset)`: the block's id, which of its texts (its head,
its body, its answer, its result), and a count of bytes into that text
as the session holds it. The window has one place (its top row's first
byte), or it follows the end, which is a state and not a place. A
selection has two.

Three things this asks of the text and its rows:

- **The text is only added to while it streams.** A place counts in the
  text the session holds, not in a drawn form of it: a tab is one byte
  in it at any time, and the end of a stream does not replace the text
  by one of another length.
- **A row says which bytes it shows.** Rows of prose, code and output
  are a cut of the text: in order, apart, and with what stood between
  them they are the text. The join between two rows says how many bytes
  stood there, not only that it was a space.
- **A unit that is laid as a whole is one step.** The rows of a table
  are not a cut of its text: a cell that wraps puts later bytes above
  earlier ones. Every row of such a unit carries the unit's bytes, and a
  place inside it is the unit's start.

| What happens | The place |
|---|---|
| The width changes | Unchanged. The first row that shows it is found again for the new width, and that row is the window's top. |
| The block grows while it streams | Unchanged: text is added after it. What a selection copies is the same bytes for as long as they are shown. |
| The block is folded (a call's head, a running call's last four rows) | Unchanged: it is a place in the text, not in the rows. It is drawn on the row that says how much is folded. A selection is drawn only where its text is shown. |
| The part's text is replaced by one that begins with it | Unchanged. |
| It is replaced by another text (a running call by its result) | The window's place stays if it still fits, else it is the end of the part. A selection is dropped, and the status line says so once: the same offsets would be other words. |
| The block is gone (a rewind, a cut of the context) | The start of the next block that is left. A selection that lost an end is dropped, with the same notice. |
| The height changes | Unchanged, as today. |

Following the end is kept through all of these: a window that followed
the end before a resize follows it after. The pager's transcript opens
at the window's place; where that is a folded block, at the block's
start. Its other pages (help, a request, a text) have no blocks and keep
a row, as today.

### A copy

A selection copies what is shown between its two places: the laid lines
with their joins, without gutters, without the padding of a fill and
without the rows the layout added, as `select.rs` does today for one
width. It is never made from cells or from what was painted. Text that a
fold hides is not copied, and a tab is copied as a tab. Where rows are a
cut of the text this is the text between the two offsets, byte for byte,
at every width (`cut_joins`); where marks were taken out for the screen
(`**`, a link's address) it is what the screen shows. The change is that
the two ends are places and survive.

### The painter

It cuts each row at the width it paints: glyphs are taken whole while
they fit, and nothing after the first that does not. So a row that the
layout misjudged is cut short and no row under it moves. With the cut in
place the layout is given the full width, and fills and the status line
reach the last column.

When the window's rows moved up or down by `k`, the painter scrolls the
transcript's region by `k` and writes the rows that came into view.
The scroll is written inside the frame, with four things kept: the
margins are set and cleared in it; the cursor is placed again after
them, because setting them moves it; the style is reset before the
scroll, because the rows that come in take the background that is set;
and what scrolls out must not reach the terminal's own scrollback, which
is tested in the terminals of the gate before the scroll is on.

### Styles

A style is a span over the block's text: two offsets and a tone. Syntax
colours, a search match and a link are spans. The wrap cuts spans as it
cuts text. Colours that arrive late replace a block's spans and lay it
again; the window does not move, because its place is in the text. A
selection is a span too: it is drawn with its row, so the colours under
it stay, and its cells begin and end at the borders of glyphs.

## The grid, and why not

The read proposes a grid of cells under everything: each part draws into
a rectangle of `width × height` cells, the grid cuts what does not fit,
and the terminal is sent the cells that differ from the frame before.

What it would give, and where this RFC takes it without a grid:

| A grid gives | Here |
|---|---|
| Nothing is drawn outside its rectangle | The painter's cut (`clip_cells`, `drawn_inside`). Parts are bands of whole rows today; side-by-side parts come with the layout kernel's rows (`row::place`), which answer cells and not strings. |
| A difference by cell | By row, plus the scroll. A changed row is 85 to 118 bytes; a difference by cell inside it would save tens of bytes on a few rows. Not worth a second representation; counted again after the scroll. |
| The last column | The cut. |
| A style over a style (a selection that keeps the colours under it) | The selection is a span like the others and is drawn with its row (#1801). Today it is drawn again over the row, without colour. |
| One place where width is decided | The layout kernel's `Measure` (#1397), with the probe of #1771. |

What it would lose or cost:

- **The text.** A cell knows a glyph and a style. It does not know that
  two rows are one line cut by a wrap (`Join::Cut`), that a space was
  taken by a wrap by word (`Join::Space`), that a row was added by the
  layout and is never copied (`Join::Added`), that four cells are one
  tab, or which cells are gutter. A copy from cells gets all five wrong.
  A program that keeps a grid must keep the laid lines beside it for the
  copy, as the row painter does. The grid is one more thing that must
  agree with them, not a replacement for one.
- **Inline.** What scrolls out of the live region is the terminal's. A
  grid can only be the live region there, so the two modes would share
  less than they do now.
- **Wide glyphs.** A glyph of two cells is a head and a tail. Writing
  over half of one is undefined across terminals, so a difference by
  cell must widen every change to whole glyphs, and a library that
  forgets leaves debris (the grid libraries carry special cases for
  this). The row painter has the same duty wherever it writes less than
  a row, which today is the selection.
- **Work a frame** is not a reason either way: comparing 6,000 cells is
  cheap and allocates nothing, and today's unchanged frame of 50 rows
  makes 155 allocations that it does not need.

Others, from their documents and source, not run. ratatui redraws a
buffer of cells every frame and writes the difference; a copy of text is
the application's to build, and a version of Codex's interface that took
scrolling and selection into its own hands on top of it re-renders its
transcript off screen to make one. notcurses is planes of cells with a
render thread; it is a C library. Ink redraws its changed region as
text, by rows. Textual has a compositor of regions and writes changed
spans of rows. Two of the four keep rows. None of them is taken as a
dependency: the part that would be used is the cut and the difference,
about 200 lines here, and each brings its own model of state.

So: the grid is not needed once the painter cuts and the kernel lays
rows. If side-by-side parts ever need to overlap (a floating list over
the transcript), that part alone gets a rectangle and the cut; it does
not need a second representation of the screen.

## Proof obligations

The decisions here are arithmetic over rows and offsets, so they follow
the layout kernel: proved in its proof project, not in Core's.

**Lean: [`Place.lean`](2026-12-27-a-place-in-the-transcript/Place.lean)**,
core Lean 4.35, 19 theorems, checked; 14 planted mistakes
([`place_mutants.py`](2026-12-27-a-place-in-the-transcript/place_mutants.py)),
each refused at the law it names and at a ground case.

| Law | Says |
|---|---|
| `clip_cells` | The cut never draws past the width. |
| `clip_is_a_beginning` | What is drawn is the beginning of what was given: no glyph cut in half, none skipped. |
| `clip_fits` | A row that fits is drawn whole, its last column too. |
| `drawn_inside`, `paint_outside` | A part's rows change no cell outside its rectangle, whatever rows it gives. |
| `patch_diff`, `diff_same`, `diff_is_a_change` | The frame before with the changes put is the frame; an unchanged frame writes nothing; every cell written differs in glyph or style. |
| `locate_some`, `locate_sums` | The heights sum: every row of the transcript is in exactly one block, and the rows before the block and the row in it give the row back. The same function finds the row of an offset from the lengths of a block's rows. |
| `place_survives_the_width` | A place in a part's text is in a row of it however the text is cut into rows; with `locate_sums` the rows before it and the bytes into it give the offset back, so it is the same byte. |
| `place_survives_growth`, `copy_survives_growth` | Text added after a place changes neither the byte at the place nor what a selection before it copies. These are laws of the text; that the rows already laid stay is #1800's. |
| `kept_selection_copies_the_same`, `changed_text_drops_the_selection` | A selection is kept only when the new text begins with the old, and then it copies the same; any other change of the text drops it. |
| `settle_in`, `settle_same` | A place in a replaced block is inside it, and unchanged if it still fits. |
| `copy_length`, `cut_joins` | A copy is the text between the places; rows joined are the text, at every width. |

Owed by the layout kernel's wrap (C6 of #1397): the lengths of its rows
and of what stood between them sum to the text. In the model a row's
length counts what the wrap took after it. The present wrap does not
meet this where two spaces stand at a wrap: its join says a space, and
the text had two (found by reading in an outside review of this draft;
a test first, #1798). Until the wrap is proved, a property test over
random text and widths.

Still to draft: the scroll (`the frame before, moved by k and patched,
is the frame`), the rows of a unit that is laid as a whole, and the
difference over a terminal in which writing half of a wide glyph clears
the other half. The second is the reason the
difference stays by row until it is.

**Kani**: `locate` and `before` over lists of up to 4 parts with heights
up to 16: no overflow, the answer is in bounds.

**Tested, not proved**: how many cells a terminal gives a glyph (a table
against tmux and one more terminal, and the probe of #1771); the bytes
of the scroll, on a terminal emulator's screen with the checker of
finished frames (#1399).

## Design

- `Place { block, part, offset }` in the view crate, beside `cells`. The
  composer is asked for the rows from a place for a height, and takes
  them from each block's cache by index (#1800).
- The cache of laid rows is by width, as today; a block's rows carry the
  bytes they show (the offset of the first, and how many), which is what
  `locate` needs; the join carries how many bytes stood before the row.
- `Selection` holds two places. `Selection::text` is unchanged in what
  it produces.
- The painter's `clip` and the scroll are in the app's `surface`, where
  bytes are made.

## Compatibility and reversibility

Nothing a setup can notice but that the last column is used and that a
resize keeps the place. Each part can be taken back alone.

## Alternatives

- **Keep row numbers and map them through a resize.** A row at one width
  is not a row at another; the map is the place.
- **A grid** (above).
- **Anchor by line of the block's text** instead of an offset. A long
  line wrapped into forty rows would jump to its start.
- **Copy what is hidden by a fold too.** A copy would then hold what the
  screen did not show. Refused; the pager shows it whole and copies it.

## Evidence and tests

Budgets, held by [#1806](https://github.com/writfold-dev/writfold/issues/1806):

| | Today | Budget | Step |
|---|---|---|---|
| the place after a change of width | lost | kept; the selection copies the same bytes | #1798 |
| allocations for a change of width at 5,000 blocks | 241,526 | no more | #1798 |
| bytes a word, 600 streamed words | 193 full screen, 102 inline | 42 | #1807 |
| a row at any width from 20 to 300 moves no row under it | not held | held | #1799 |
| allocations a key, open answer of 4,000 paragraphs | 4,156 | 250 | #1800 |
| bytes and allocations for a key and a token | 85 and 167; 118 and 195 | no more | every step |

## Rollout

| Step | What | When |
|---|---|---|
| 1 | The painter's cut and the last column (#1799) | after the checker of frames (#1399) |
| 2 | An open block laid for the window (#1800) | any time |
| 3 | Places: the window and the selection (#1798) | after 2; before search (#1802) |
| 4 | The scroll (#1807) | any release, alone: it is in the painter and waits for nothing here; it is what a person over SSH feels first |
| 5 | Styles as spans (#1801) | with the kernel's wrap (C6), so that it is not built twice |

What it changes in planned work:

- **The layout kernel (#1397)**: C5 is step 1 here and gets its laws.
  C6 (the wrap) owes one more law and carries spans. Built before C6,
  spans would be cut by the old wrap and then again by the new one.
- **Pictures (#1575, #1401)**: a picture is a block whose height is
  known; `locate` needs nothing else. A place inside a picture is its
  start.
- **The subagent view**: an opened agent's screen is a transcript with a
  place of its own.
- **`/show-plan` (#1653)** and the provider screens are lists, not
  transcripts: untouched.
- **Search (#1802)**: a match is a place and a span; built before places
  it would be rows and would break on a resize.

## Unresolved questions

Each with the default that is taken if nobody decides otherwise.

1. A selection across a fold: **copies what is shown**, as today.
2. A selection whose block is gone: **dropped, with one notice**.
3. The difference by cell inside a changed row: **not built**; counted
   again after the scroll.
4. When the scroll is on: **when the terminal answers the query for
   synchronized updates**, else rows as today. A terminal's name is not
   a ground: it does not reach a session over SSH or inside a
   multiplexer. A setting turns it off.
5. A place inside a unit whose rows are not a cut of its text (a table):
   **the unit's start**. A selection that ends inside one holds the
   whole unit after a resize.
6. The pager opened where the window's top is a folded block: **at the
   block's start**, though the block is longer there.

## Decision log

- 2026-12-27: drafted after testing each claim of an outside read of the
  terminal interface. Taken: the place, the cut, styles before the wrap.
  Not taken: the grid.
- 2026-12-27: "a copy takes text, never cells" is a law, on the
  coordinator's word and the read's own second thoughts.
- 2026-12-27: the first round of an outside review. Taken: a place names
  the part of the block; the text is only added to while it streams; a
  row says which bytes it shows and a join how many stood between; a
  table is one step; a selection over replaced text is dropped; a copy
  is the laid lines, so marks that the screen does not show are not in
  it; four conditions for the scroll, and a query in place of a
  terminal's name; the selection as a span; three planted mistakes. Two
  of the reasons against the grid are withdrawn (work a frame, and the
  rows beside it). Not taken: the grid itself, which the review also
  leaves out.
- 2026-12-27: accepted at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards).
  Reason: a place that survives a change of width, with its laws, and no
  grid. First release: v0.6.0-dev.93; the order is in
  `docs/writfold/release-plan.md`.
