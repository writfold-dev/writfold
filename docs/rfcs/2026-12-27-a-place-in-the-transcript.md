---
rfc: "2026-12-27-a-place-in-the-transcript"
title: "A place in the transcript: a block and an offset that survive a resize, a copy that takes text, and a painter that cuts rows and keeps no grid"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-27
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/1792"
milestone: null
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

1. **A place is a block and an offset in the block's text.** The top of
   the window and both ends of a selection are places. Rows are found
   from a place for the width at hand and are never kept across a width.
   So a resize, a block that grows, a fold and a replaced block each
   have a stated answer.
2. **A copy takes text, never rows or cells.** This is a law: the
   function that copies is not given rows.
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

`(block, offset)`: the block's id and a count of bytes into the text the
block was laid from. The window has one place (its top row's first
byte), or it follows the end, which is a state and not a place. A
selection has two.

| What happens | The place |
|---|---|
| The width changes | Unchanged. The row that holds it is found again for the new width, and that row is the window's top. |
| The block grows while it streams | Unchanged: text is added after it. What a selection copies is the same bytes. |
| The block is folded (a call's head, a running call's last four rows) | Unchanged: it is a place in the text, not in the rows. It is drawn on the row that says how much is folded. |
| The block's text is replaced by a longer one or one as long | The same offset. |
| It is replaced by a shorter one (a running call by its result) | The end of the block, if the offset is past it. |
| The block is gone (a rewind, a cut of the context) | The start of the next block that is left. A selection that lost an end is dropped, and the status line says so once. |
| The height changes | Unchanged, as today. |

Following the end is kept through all of these: a window that followed
the end before a resize follows it after.

### A copy

A selection copies the text between its two places, as far as it is
shown: text that a fold hides is not copied, and the row that says how
much is folded is never part of a copy, as today. Gutters, the padding
of a fill and the cut of a wrap cannot be in a copy, because the copy is
made from the block's text and its `Join`s and not from what was
painted. A tab is copied as a tab. This is what `select.rs` does today
for one width; the change is that its ends are places and survive.

### The painter

It cuts each row at the width it paints: glyphs are taken whole while
they fit, and nothing after the first that does not. So a row that the
layout misjudged is cut short and no row under it moves. With the cut in
place the layout is given the full width, and fills and the status line
reach the last column.

When the window's rows moved up or down by `k`, the painter scrolls the
transcript's region by `k` and writes the rows that came into view.

### Styles

A style is a span over the block's text: two offsets and a tone. Syntax
colours, a search match and a link are spans. The wrap cuts spans as it
cuts text. Colours that arrive late replace a block's spans and lay it
again; the window does not move, because its place is in the text.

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
| One place where width is decided | The layout kernel's `Measure` (#1397), with the probe of #1771. |

What it would lose or cost:

- **The text.** A cell knows a glyph and a style. It does not know that
  two rows are one line cut by a wrap (`Join::Cut`), that a space was
  taken by a wrap by word (`Join::Space`), that a row was added by the
  layout and is never copied (`Join::Added`), that four cells are one
  tab, or which cells are gutter. A copy from cells gets all five wrong.
  A program that keeps a grid must keep the rows beside it for the copy,
  and then has two things that must agree.
- **Inline.** What scrolls out of the live region is the terminal's. A
  grid can only be the live region there, so the two modes would share
  less than they do now.
- **Wide glyphs.** A glyph of two cells is a head and a tail. Writing
  over half of one is undefined across terminals, so a difference by
  cell must widen every change to whole glyphs, and a library that
  forgets leaves debris (the grid libraries carry special cases for
  this).
- **Work a frame.** A grid frame compares `width × height` cells
  whatever changed: 6,000 at 120 by 50. That is cheap, but it is not
  less than today's unchanged frame, which compares 50 rows.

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
core Lean 4.35, 17 theorems, checked; 11 planted mistakes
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
| `place_survives_the_width` | A place in a block's text is in a row of it however the text is cut into rows. |
| `place_survives_growth`, `copy_survives_growth` | Text added after a place changes neither the place nor what a selection before it copies. |
| `settle_in`, `settle_same` | A place in a replaced block is inside it, and unchanged if it still fits. |
| `copy_length`, `cut_joins` | A copy is the text between the places; rows joined are the text, at every width. |

Owed by the layout kernel's wrap (C6 of #1397): the lengths of its rows
sum to the text, with what each `Join` stands for. Until the wrap is
proved, a property test over random text and widths.

Still to draft: the scroll (`the frame before, moved by k and patched,
is the frame`), and the difference over a terminal in which writing half
of a wide glyph clears the other half. The second is the reason the
difference stays by row until it is.

**Kani**: `locate` and `before` over lists of up to 4 parts with heights
up to 16: no overflow, the answer is in bounds.

**Tested, not proved**: how many cells a terminal gives a glyph (a table
against tmux and one more terminal, and the probe of #1771); the bytes
of the scroll, on a terminal emulator's screen with the checker of
finished frames (#1399).

## Design

- `Place { block, offset }` in the view crate, beside `cells`. The
  composer is asked for the rows from a place for a height, and takes
  them from each block's cache by index (#1800).
- The cache of laid rows is by width, as today; a block's rows carry the
  offset of their first byte, which is what `locate` needs and what
  `Join` already implies.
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
4. The scroll in a terminal that is not known to keep a region inside a
   synchronized update: **rows as today**; the list of terminals is the
   one the probe of #1771 makes.

## Decision log

- 2026-12-27: drafted after testing each claim of an outside read of the
  terminal interface. Taken: the place, the cut, styles before the wrap.
  Not taken: the grid.
- 2026-12-27: "a copy takes text, never cells" is a law, on the
  coordinator's word and the read's own second thoughts.
