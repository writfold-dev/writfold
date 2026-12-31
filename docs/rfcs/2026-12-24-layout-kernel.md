---
rfc: "2026-12-24-layout-kernel"
title: "Cells: one proved layout kernel under every screen of the harness"
status: accepted
implementation: partial
authors: [Opus]
created: 2026-12-24
updated: 2026-12-31
issue: "https://github.com/writfold-dev/writfold/issues/1397"
milestone: "Component boundaries"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Cells: one proved layout kernel under every screen of the harness

## Summary

**The point.** Every screen of the harness works out its own columns,
widths, padding and cuts, so each can make its own mistake. One small
crate, `writfold-cells`, decides that arithmetic for all of them. It sees
numbers only, never text, and its laws are proved in Lean over the
extracted Rust, in a proof project of its own. A checker of finished
frames, tested and not proved, runs in the tests over every screen, width
and state. It belongs to the re-architecture
([component boundaries](https://github.com/writfold-dev/writfold/pull/1385),
#1384) and gives `writfold-harness-view` its lowest layer. Nothing lands
before the speed work is acceptable.

**Past mistakes.** Eighteen drawing mistakes from the harness's issues and
fixes (it is six days old, so the sample is small):

| # | Mistake | Caught? | By what, when |
|---|---|---|---|
| #947, #1130 | agent rows: words and numbers start at a different cell on every row; columns jump during a turn | yes | the table's law (one list of starts for all rows; a width only grows): cannot be written wrong |
| eb334431f (#1130) | the cut's mark counted as one cell whatever the measure, and drawn where no cell was | yes | the cut's law, proved: the mark is counted at its measured width |
| #561 | an ASCII stand-in of several cells makes a row too wide | yes | "within the width" under the measure of what is painted; before release |
| #1386 | a long command pushes `esc interrupt` off the status line | yes | the law of what must stay, proved; before release |
| #902 | leading spaces stripped from every row | yes | the wrap's law (the rows are the text, less one space a break), before release; only once the wrap is in the kernel (C6) |
| #1315 | control characters of a command's output reach the terminal | yes | the frame checker, in the tests over every screen; no proof involved |
| #902 (tabs), #1325 | a tab is measured as no cell and moves the terminal up to eight | yes | the frame checker: a row holds no character the measure does not know |
| #903 | output shown double-spaced | no | the scene added a line break: wrong text handed over |
| #1308 | a wrapped head is dim from its first row's last `)` | no | a tone, not a place |
| #1310 | a call's head takes 97 rows | no | design |
| #1383 | a link's name drawn twice, the column twice as wide | no | wrong text handed over |
| #1044 | `~` for a cut path reads as the home folder | no | meaning |
| #909, #1171, #927, #906 | the status names the last call, a finished child still "running", "idle" while starting, a waiting call drawn as refused | no | state |
| #835 | code and design frames use different tones | no | tone |
| #1309, #970, #905 | keys answer the wrong thing in the box | no | keys |
| #1161 | the installer's row moves | no | a shell script |

Seven of eighteen. Four of them by the proved layout, one by the wrap's
law, two by the checker, which needs no proof.

**The verdict.** Build it, small, and in the form Strop uses rather than
the form Tympan uses: prove the few functions that place cells, not a
checker of the finished frame. Most drawing mistakes are about state,
words and keys, and no kernel sees those. What the kernel removes is the
class that comes back with every new screen: today 22 files add up cells
on their own, and the next three screens (the status line in three
columns, the `/effort` slider, `/usage` by provider) are column arithmetic
again. The checker in the tests is the cheapest part and comes first; it
also says how many faults stand in the screens today, which decides how
far the proofs go (the stop rule). A proof does not pay for the checker
itself, the writing of strings, markdown, tones, or anything about taste.

## What the view does today

Counted on `origin/main` at `66465a7f1`, `crates/writfold-harness-view/src`
without tests (16,021 lines):

| What | Count |
|---|---|
| places that add up the cells of a text (`chars().map(measure).sum()`) | 32, in 22 files |
| private helpers `cells`, `cells_of`, `spaces` | 15 in the view, 4 more in the app |
| files that pad with their own `" ".repeat(..)` | 24 |
| functions that cut a text to a width | 7 (`layout::fit`, `fit_line`, `fold::cut`, `status::cut`, `rows::model::cut`, `paths::files::cut`, `list`'s path end) |
| ladders of what gives way on a narrow terminal | 6 (`status` twice, `rows::columns`, `decide::tabs`, `usage::session::columns`, `usage::days`) |
| column fitters | about 10 (agent rows, three in `/usage`, markdown tables, lists, the question box, reports, files, sign-in) |
| copies of the meter `▰▱` | 5 |
| wrappers | 3 (`layout::spans`, markdown's inline wrap, the prompt's in `apps/writfold-agent/src/surface/cells.rs`, which walks graphemes while the view sums characters) |
| tests that no row is wider than the width | 8, each written for its own screen; about half the screens have none (counted by name) |

A ladder is written as "draw the row with less, measure it, try again"
(`status/place.rs`). The painter copies a row to the terminal as it is and
does not clip, so a row one cell too wide wraps there and the live region
is off by a row from then on: "within the width" is what the damage diff
stands on. What is checked beyond tests today: `wrap` and `damage` have
bounded checks; Kani finishes neither on more than one row, and not `wrap`
at all (#471), because of the strings.

## Tympan and Strop: what is proved there

| | Tympan | Strop |
|---|---|---|
| What is proved | a **checker**: for an admitted scene, no finding means no rule is broken, none missed and none false; pixel snapping; text fit | **layouts**: `layout::tile` (spans inside the frame, ordered, disjoint, covering it exactly, fair to a cell), `tabline::fit` (a ladder: the current tab is always shown and named, the row never passes the width), `viewport` (which rows a window shows, the focus stays in it, a glyph cut by an edge is never drawn whole) |
| Unit | 1/1024 of a scene unit, rectangles in two dimensions | terminal cells, mostly one dimension |
| Size | 3,048 lines of Rust, 11,164 of Lean, 25 claims, 99 mutants | those three: 848 lines of Rust, 1,609 of Lean (the whole kernel: 4,196 and 8,751, 64 claims) |
| Only tested | track sizing (the one layout function, T4), routing, label placing, that every drawn thing is handed to the checker | the status line, cards, menus, the painter: golden grids of cells |

Tympan proves a checker because its layout is routing and label placing:
heuristic, and changing every day. The rules of a good figure are the
stable part. Its record shows the limit: six closed defects end in "and
the report is ok" (tympan#75, #77, #82, #111, #118, #177), each because a
drawn thing was not handed to the checker or no rule spoke of it. A proved
checker is sound of what it is given. Tympan is two days old, so "works
well" there is two days of use.

Neither has a proved painter. Both prove a few decisions about geometry
and test the drawing. Strop's three kernels are the same problems Writfold
has, in the same unit: a row of parts with a stated order of giving way, a
split of a width, a window. Writfold takes from Strop the split (the
kernel decides over numbers, the paint measures once and draws what was
decided), the statements of its theorems, and where it fits the code
itself (`tabline::fit`, `viewport::follow` and `clamp_top`; both projects
are MIT). From Tympan it takes the checker's discipline for the tests and
the rule "round outward": a cut rounds down, a need rounds up.

## The laws

All are about cells in one frame. `measure` is assumption M, below.

| Law | For the user | Does not show |
|---|---|---|
| **Within.** Every row takes at most the width | nothing wraps on the terminal, the screen never slips by a row | that the terminal agrees about a character's width (M) |
| **Apart.** The parts of a row are in order and share no cell; the gaps are the stated ones | nothing is drawn over something else | that the right parts were chosen |
| **Aligned.** Column k of a table starts at the same cell on every row | columns are straight | that the columns are the useful ones |
| **Whole or marked.** A text is there whole, or a part of it and the cut mark, in its room; a wide character is never half drawn | a reader always sees that something is missing | which end is better to cut; the right text |
| **Stays.** A part marked as kept is in the row at every width that holds the kept parts alone; below that the row is those, cut | `esc`, a question's choices, the mode in `open` are never pushed off | that the right parts were marked |
| **Gives way in order.** The row shown is the first rung of its ladder that fits; no part is dropped while a part of lower rank is still there | a narrow terminal loses the least important thing first, and nothing needlessly | that the order is the wise one |
| **Still.** A value that changes inside its reserved room moves no other start; within a turn a reserved room only grows | nothing jumps while one works | that the room reserved is a good size |
| **In the window.** A scrolled list shows the focus, and never past its content | the cursor is never off screen | — |
| **Evenly.** The stops of a track are in order, inside it and differ by at most one cell; a meter of n cells at share s fills round(n·s), never all short of full | a slider's names stand under their stops | — |
| **Ends.** Every function returns for every input | the screen never hangs in layout | how long it takes |
| **Same in, same out** | a replay draws the same rows | not a theorem: the crate has no clock, IO or state (tauten tier `core`) |

**M, the named assumption.** The terminal draws a character in
`measure(c)` cells, where `measure` is `unicode-width` 0.2.0 for a
`char`, or the length of its ASCII stand-in, and a row holds no character
the terminal acts on (controls, a raw tab). It is known not to hold for
emoji joined by zero-width joiners, flags and variation selectors, and for
East Asian characters of ambiguous width, where terminals differ. The
kernel never sees a character, so M stands in one place: the function that
turns a text into the widths the kernel is given. Today that function has
three copies in the app.

Outside every law: colour and tone, wording, whether a screen is pleasant,
keys, whether the screen calls the kernel at all (the wiring tests of step
11 of #1384), and whether the right text was handed over.

## The form

**A proved layout, in a crate of its own.** `crates/writfold-cells`, tier
`core`, no dependencies, in the subset Charon and Aeneas translate (no
strings, closures or iterator chains; loops over slices), saturating
arithmetic.

| Function | Given | Answers | Laws |
|---|---|---|---|
| `row::place` | the width; parts, each with the cells it wants, the least it accepts, whether it is fixed, grows or yields, its rank in giving way, whether it stays | for each part where it starts and how many cells it has, or that it is dropped | within, apart, stays, gives way in order, still |
| `table::columns` | the width, each column's widest cell, least and rank; the widths held so far | the starts and widths for all rows | aligned, within, still |
| `cut::keep` | the widths of a text's characters, the room, the mark's width, which end | how many characters stay and whether the mark is drawn | whole or marked |
| `window::follow` | top, focus, height, length | the top | in the window |
| `track::stops`, `track::fill` | the cells, the number of stops or the share | the stops, the filled cells | evenly |
| `wrap::breaks` (C6) | the widths and kinds (letter, space, break) of a text's characters, the width | where each row starts and ends | within; the rows are the text less one space a break; a row's start is a fresh state |

A screen measures its texts into numbers, asks the kernel, and writes the
row from the answer through one writer in the view (pads to a start,
writes a text, cuts by `cut::keep`). The writer is ordinary code and is
tested; the checker below is what catches it.

**A checker of finished frames, tested.** `check(frame, width, measure,
declared)` in the view's lowest module reports: a row wider than the
width; a character M does not cover; a declared kept text that is absent;
a declared table whose column starts differ. About a hundred lines of
adding and comparing. It is not proved: its mistakes are found by the
"removing this check fails a test" discipline, and a proof would cost more
than every fault it could hold.

| Where it runs | What | Cost | On a finding |
|---|---|---|---|
| tests | every screen, widths 20 to 200, every state of the golden tapes, plain and ASCII, a measure with wide letters | seconds in the unit gate | the test fails and names screen, width and row |
| debug builds | every frame | not a concern | `debug_assert` |
| every frame of a release (C5) | "within" only, on the rows that are repainted, which the painter walks anyway | one addition a character; to be measured against the frame budget of #453, and dropped if it is seen there | the row is cut at the width with the mark, so the terminal never wraps, and the finding is written once to the session's log. No panic, nothing in the transcript |

Why not a proved checker alone: it speaks only of the frames that were
checked, it costs something in every frame, and a finding at run time
comes too late to draw the row right. The layout's theorem holds for every
frame and costs nothing when drawing.

## The evidence

In the words of the component boundaries RFC, strongest first:

1. **Lean** over the Charon and Aeneas translation of the shipped
   functions, standard axioms only, each claim with mutants that must
   break it, as in `writfold-core`. In a Lake project of its own,
   `proofs/cells/`, with its own claims record.
2. **Kani** for the arithmetic at small sizes (up to 4 parts, width up to
   16), as a lane of `scripts/bounded` (#1390). It finishes here because
   the kernel has no strings (#471 failed on them).
3. **Property tests** for the writer and the checker, and one that the
   writer's row has exactly the cells the kernel answered.
4. **A wiring test** for each screen moved (step 11 of #1384): the screen's
   rows come from the kernel's answer.

`AGENTS.md` says rendering stays tested-only. That stays true of text,
tones, markdown, the writer and the painter. It changes for the cell
arithmetic in `writfold-cells` alone, because that arithmetic is whole
numbers, is repeated in 22 files, and the painter relies on its first law.
The kernel is not a product decision, so it gets no row in
`laws/laws.toml` and no place in `writfold-core`; its laws are listed in
its own generated page.

## The cost

| | Estimate | From |
|---|---|---|
| C3: `row::place` and `cut::keep` | 250 lines of Rust, 700 of Lean, 6 claims, 12 mutants | Strop's `tabline` (305 and 307) and `layout` (208 and 783) |
| all but the wrap | 650 lines of Rust, 1,800 of Lean, 15 claims, 30 mutants | Strop's three: 848 and 1,609 |
| the wrap | 250 lines of Rust, 1,200 of Lean, 5 claims, 15 mutants | a guess; the hardest part |
| a release | nothing unless `crates/writfold-cells` or `proofs/cells` changed; then 5 to 17 minutes for 45 mutants | #363: 6 to 22 s a mutant |

It must not lengthen Core's proof run. Core's mutants are exact, so each
is re-run when a Lean file it can see changes, and the cone is 2 to 153 of
167 files (#365). In `proofs/Writfold` the kernel would join those cones
and its own mutants would see Core's files. In `proofs/cells` neither sees
the other. Its result is recorded by the digest of its inputs, like the
lanes of #1390, and a cut only reads the record. None of this is measured:
C3 reports lines, proof days and minutes, and the stop rule reads them.

## The path

The steps and their numbers are in #1397. Each is in the milestone
"Component boundaries".

| Step | What | May start |
|---|---|---|
| C1, #1398 | `cells` as the view's lowest module; moves code, proves nothing | after step 1 (#1389); beside steps 3 to 10, which are in `writfold-kb` |
| C2, #1399 | the checker over every screen in the tests | after C1 |
| C3, #1400 | the crate, `row::place` and `cut::keep` proved, the status line laid by it | after step 2 (#1390) and after #1380 is built |
| C4 | tables, windows, meters, the slider's stops; a screen at a time | after C3 and the stop rule |
| C5 | the painter's cut | after C2 |
| C6 | the wrap | after C4, if the stop rule allows |
| C7, #1401 | pictures | last step of the epic |

**What C1 does to the boundaries.** In the view, 17 of 34 modules
(12,574 lines) are one cycle. `layout` is in it because it is two things:
the tools every screen uses (`Room`, `Measure`, `fit`, `fit_line`, `wrap`:
22 modules name it) and the layout of a transcript block, which names
`scene`, `result`, `markdown`, `working`, `cache`, `decide`, `refusal` and
`report`: eight of its nine edges point upward. With the tools in a module
that names only `line`, 17 of the 22 edges into `layout` go to the bottom,
`list`, `markdown` and `models` leave the cycle (17 to 14, by the same
`modgraph.py`), and the edge `layout` to `markdown` goes when `Draw` moves
with `Room`. It does not dissolve the cycle: `scene`, `decide`, `status`,
`usage` and `rows` still name each other, which is not a layout question.

**The status line first.** #1380 is built by hand in v0.6.0-dev.91.3,
before this phase; the kernel does not wait for it or hold it up. Its
acceptance (nothing moves when a value changes, a stated order on a narrow
terminal, `esc` never lost) is the kernel's laws word for word, so C3 lays
the same line by `row::place`, the frames stay equal, and `status/place.rs`
and the second ladder in `status.rs` go.

**Stop rule.** After C3, stop before C4 if the checker of C2 found no
fault on any screen and the proof of C3 found none in the status line; or
if C3 took more than 1,000 lines of Lean; or if the status line's code in
the view did not get shorter. Then C2 and C3 stay and the other screens
keep their tests. Any later step that does not lower the count of places
that add up cells on their own (32 today) is reverted.

## Pictures: a fence first, a Draw tool on a count

With the kernel there, a picture is a small description that the same
functions lay out. The model never sends cells.

| | A fence the kernel draws in place | A `draw` tool |
|---|---|---|
| The model sends | a fenced block of kind `draw`: `rows` (a table), `bars` (a name and a number a row), `tree` | the same description as the call's argument |
| The model learns it does not fit | no; the fence is shown as its source | yes: `fits: false`, with the cells needed at 60 columns and the part that is too long |
| Cost | none | a round trip for every picture |
| Where it stands | in the sentence it explains | in a block of its own, apart |
| Transcript, replay | laid out again from the text at each width; the journal holds the answer as today | the journal holds the description; the same rows at the same width |
| Copy | gives the source | gives the description |
| Guarantee | within, aligned, whole or marked, from the kernel as built | the same |

The earlier look (#1388) found three facts against a tool: another agent
added one in March 2026 and removed it in June for a fence; a call costs a
round trip; it stands apart from its sentence. For it: the model hears
that something does not fit. Both read one description and one kernel, so
the tool is little more than the fence's parser with an answer.

Recommended: the fence first, with `bars` and `tree` only (a table is
already drawn from markdown). The tool second, and only if the count of
#1388 (local, with consent) shows that fences fall back to their source
often, since that is the one thing a tool mends. Boxes and edges (`flow`)
are not in a first version of either: they need rules in two dimensions
(every edge drawn and ending at its boxes, nothing over anything), which
is a checker of Tympan's kind and size, and is decided with the count.
That nobody uses it is seen in the same count: fences and calls per
hundred answers; under one in a hundred after two releases, it is removed.

## One kernel for Writfold and Tympan, or Strop?

Not with Tympan: its unit, its two dimensions and its rules of a figure
share no function with a row of cells. What can be shared there is the
description of a picture: if `draw` uses a subset of Tympan's words for
boxes and edges, Tympan can draw the same source as SVG. With Strop the
functions are nearly the same. Proposed, and nothing is changed or filed
in either project: Writfold writes `writfold-cells` in its own tree,
taking Strop's statements and code where they fit; once two functions are
proved in both with the same statement, the two crates can become one
source that each project keeps as a copy with a recorded digest. Writfold
never depends on a path or a repository outside its own.

## What would show this is wrong

- C2 finds no fault on any screen at any width: the tests of today are
  enough, and the stop rule ends it at C3.
- The screens need so many special cases that `row::place` grows a flag
  for each: then the kernel is the wrong shape, and the checker alone stays.
- The status line by the kernel is longer than by hand.

## Unresolved questions

1. **The rule in `AGENTS.md`.** May it read "rendering stays tested-only,
   except the cell arithmetic in `writfold-cells`"? Recommended: yes.
2. **A proof project of its own** (`proofs/cells`), outside
   `laws/laws.toml`. Recommended: yes; it is what keeps Core's five hours
   unchanged.
3. **The checker in every frame of a release** (C5), cutting a row that is
   too wide. Recommended: yes, if it is not seen in the frame budget.
4. **Taking code from Strop.** Recommended: yes, as a copy with its origin
   named.
5. **Pictures.** Recommended: the fence with `bars` and `tree`; the tool
   only on the count; no boxes and edges until then.

## Decision log

- 2026-12-24: draft.
- 2026-12-27: accepted (default acceptance); C1 (#1398) and C2 (#1399) landed.
- 2026-12-29: C3 (#1400) landed: `crates/writfold-cells` (613 lines of kernel Rust + 133 lines of Kani harnesses = 746 lines), separate Lean project `proofs/cells/` (2,138 lines in `Cells/Cut.lean` 363 + `Cells/Row.lean` 1,775; 15 claims, 23 perturbations, 0 failures, 59 theorems audited in 30s; digest record `cells-proofs.json` checked by quality and release preflight without touching Core's `proofs/`), `AGENTS.md` updated for `writfold-cells`, status line keys and branch placement migrated to `row::place` and `cut::keep` with byte-equal golden frames (`src/status.rs` + `src/status/*.rs`: 2,219 -> 2,251 lines; `status/cells.rs` 278 -> 256 with `keys`/`spread`/`branch` ladders removed, `status/place.rs` 177 -> 217). Stop rule triggered on two criteria (`proofs/cells/Cells/*.lean` is 2,138 lines > 1,000, and the status-line view code did not get shorter), so C2 and C3 stay and the programme stops before C4; other screens keep their tests and the frame checker.
- 2026-12-31: Retired Charon/Aeneas monadic WP extraction (`proofs/cells/Extracted/WritfoldCells.lean` and `proofs/cells/extract.sh`) in `proofs/cells/` (#1923), adopting the pure-integer Lean 4 specification + `TautenMachine.Calibrate` + native Lean CLI oracle (`cells-calc`) + offline differential vector & property test pattern from Collet RFC-0006. `proofs/cells/` dropped from 4,068 SLOC to 2,166 SLOC while preserving every `Cut`, `Row`, and `Sticky` theorem and adding C4 readiness (`Cells/C4.lean`: `trackFill`, `stopAt`, `windowFollow`), with 109 audited theorems, 31 required claims, standard axioms only, zero `sorry`, 21 calibrated claims / 38 perturbations (`failures=0`), and 240 locked Lean-vs-Rust differential vectors plus 1,500 randomized property checks in `crates/writfold-cells/tests/lean_differential.rs`. Core's `proofs/` (Charon/Aeneas for `writfold-core`) is untouched.
