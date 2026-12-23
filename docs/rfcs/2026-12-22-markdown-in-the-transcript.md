---
rfc: "2026-12-22-markdown-in-the-transcript"
title: "Markdown in the transcript: what of the model's markdown is laid out, and how"
status: accepted
implementation: complete
authors: [Claude]
created: 2026-12-22
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/910"
milestone: "v0.6.0-dev.88"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Markdown in the transcript

Accepted under the owner's standing approval. It adds to the
[final-design RFC](2026-12-18-harness-final-design.md) ("Blocks") and uses
only its ten tones. Frames: [commands.md](../design/commands.md#markdown).

## Summary

The model writes markdown and the harness prints it as written: `**`, `###`,
fences and pipes. This RFC says which constructs are laid out, how each
looks at 80 and 60 columns and without colour, and what is shown while an
answer is still arriving. The layout is a pure function of the text, the
width and what the terminal can draw. There is no parser dependency and no
syntax colouring.

## Motivation

A drive of the harness through real tasks on 22 December 2026 found raw
markdown in every answer of every session (#910). The owner asked for the
look of Claude Code, and this is the largest visible gap in ordinary
answers. A table printed as wrapped pipes is also hard to read as a table,
which is a matter of use, not of taste.

## Behaviour

### What is laid out

| Construct | Drawn as | Without attributes (`NO_COLOR`, a dumb terminal) |
|---|---|---|
| `# Heading`, any level | One bold row, a blank row before it unless it is first; the `#` marks go | As written, with its `#` |
| `**bold**` | Bold; the marks go | As written |
| `` `code` `` | The text as it is, with its backticks kept and drawn faint | As written |
| A fenced block | The two fence rows go. The language, when one is named, is one dim row. Every code row follows behind a faint `│`, with its spaces. A row wider than the terminal is cut by cell and goes on in the next row behind `┆`. Nothing inside is laid out or wrapped by word | The same; in ASCII the gutter is `|` and `:` |
| `- item`, `* item`, `1. item` | The mark as written (`*` is drawn `-`), the text hanging under its own start. A nested list is indented under its parent's text | The same |
| A table | See "Tables" | The same; in ASCII the rule is `-` |
| A blank line | One blank row; several are one | The same |

(Amended 22 December 2026, #948: the rows of "Second part" below replace
the inline-code row and the sentence that follows.)

Everything else is left as written: single `*` and `_` (identifiers, globs
and arguments hold them, and italics are not drawn the same in every
terminal), links (the URL stays visible and can be copied), block quotes,
rules, HTML and images.

**Why the backticks stay.** The design language says nothing is said by
colour alone. With the ticks gone, colour would be the only sign that a
word is code, and the palette has no tone for it: each of the ten has a
meaning already. With the ticks kept and faint, the word is at full
contrast, the sign survives `NO_COLOR`, and a selection copies valid
markdown.

**Why bold loses its marks and code does not.** Bold is an attribute of the
terminal's own foreground. Where the terminal cannot draw it, the marks
stay, so the emphasis is never lost.

### Second part: what the first left as written

Added 22 December 2026, after the owner used the first part: "we don't
render markdown yet". Headings, bold, lists, fences and tables were laid
out, and an answer still read as source: every path and name stood between
backticks in the body's tone, a quote kept its `>`, a link its brackets,
and `##` and `###` looked the same. Built with
[#948](https://github.com/writfold-dev/writfold/issues/948); the frames in
[commands.md](../design/commands.md#markdown) show it.

| Construct | Drawn as | Without attributes |
|---|---|---|
| `` `code` `` | The text in the `Code` tone; the backticks go | As written, ticks kept |
| `# Heading` | Bold, with a faint rule of `─` under it, as wide as the heading | As written, with the rule in `-` |
| `## Heading` | Bold | As written |
| `### Heading` and deeper | Bold and dim (`Subhead`) | As written |
| `*text*`, `_text_` | Slanted (`Slant`); the marks go. Only when both marks are on one line, the inside starts and ends with a letter or digit, and no letter or digit touches the marks from outside | As written |
| `> quote` | Behind a faint `▎`, the text dim, wrapped under its own start; `> >` has two bars | Behind `>` |
| `[text](address)` | The text, then the address dim; once when they are equal | The same |
| `---` alone on a line | A faint row of `─` across the text's width | A row of `-` |
| A table | A faint `│` between columns and `─┼─` under the header; alignment marks honoured; any cell wraps inside its column (below) | `|` and `-+-` |

`~~struck~~`, task items (`- [ ]`), HTML and images stay as written.

**The backticks go, where colour can be drawn.** The first part kept them
because the palette had no tone for code and colour would have been the
only sign. Both reasons are answered: the palette gains `Code`
([palette.md](../design/palette.md)), a hue that none of the ten uses, and
the ticks go only where that tone can be painted (24-bit, 256 or 16
colours). With `NO_COLOR` or a dumb terminal they stay, by the rule bold
already follows: where the attribute cannot be drawn, the mark is the
sign. A selection of drawn code copies the code without its ticks, which
is what a path or a command is pasted as.

**Emphasis is narrow on purpose.** `*.py tests/*` is emphasis in
CommonMark. Here a mark is replaced only as a pair, on one line, around
text that starts and ends with a letter or a digit, so globs, products and
`snake_case` are never eaten. A missed emphasis shows its two marks; a
wrong one would lose characters.

**A table that does not fit.** Every column keeps at least 8 cells, or its
natural width if that is less. The room left is shared among the columns
that need more, in proportion to what they need. A cell wraps by word
inside its column; a word longer than the column is cut by cell. When any
cell wrapped, a faint rule parts the body rows, so a wrapped cell is not
read as a new row. If 8 cells a column do not fit, the table is shown as
written, as before. This replaces rules 2 and 3 of "Tables".

**While it arrives.** Nothing changes in the law: a construct is laid out
when its end has arrived. A quote row needs no end, like a fence row. An
open backtick, `*` or `[` is shown as written until its partner comes.

**The three tones.** `Code` is a colour. `Subhead` and `Slant` are the
terminal's own text with an attribute, as `Strong` is; the view has no
attributes apart from tones, so each is one.

### Tables

A table is its header row, its `|---|` row and its body rows.

1. **It fits.** Each column is as wide as its widest cell, columns are
   parted by two spaces, the header is bold, and a faint rule of `─` under
   each column parts it from the body. The outer pipes go.
2. **It does not fit, and the last column has at least 16 cells of room**
   after the others are laid out: the last column wraps by word inside
   itself, under its own start.
3. **Otherwise** it is shown as written, wrapped as prose is. A table that
   cannot be read as a table is better read as its source than cut.

A cell's inline marks are laid out as anywhere else. Alignment marks
(`:---:`) are read and ignored: every column is left-aligned.

### While an answer is still arriving

Only the open block is painted again, as today. Inside it:

- **A construct is laid out when its end has arrived.** Until then it is
  shown as written: `**The sign was wr` stays as it is until the closing
  `**` comes, and then that row is painted again.
- **A fence needs no end.** From the row after an opening fence, every row
  is a code row as it arrives. If the answer ends with the fence open, the
  block stays code to its end.
- **A table is shown as written until it ends** (a row that is not a table
  row, or the end of the text), and is then laid out once. Its widths
  depend on every row, so laying it out earlier would move rows that are
  already on screen.
- **A row that was laid out does not change when text arrives after it.**
  This is the rule the row cache already stands on
  (`crates/writfold-harness-view/src/cache.rs`): a stream that only
  appends keeps every row before its last open construct.

When the block closes it is laid out once more from its whole text and
written to the transcript. A resize lays it out again from the same text.

### Where it applies

- The model's text blocks, for main and for a child, in the live region,
  the transcript and the pager.
- Not a tool's output, a diff, a refusal, a host block or the operator's
  own prompt: those are shown as they are.
- `--prompt` without a terminal prints the text as written; a pipe is read
  by programs.
- The journal holds the model's text unchanged. What is laid out is never
  stored.
- One sentence in the model's instructions says which markdown is drawn,
  so it does not spend tokens on what is not.

### What an existing setup can notice

Answers look different. No file, flag, exit code or record changes.

## Proof obligations

No decision logic changes: nothing here says what is met, refused or
allowed, and Core is not touched. Nothing is proved in Lean. The layout
goes through `split`, `chars` and `String` growth, which the bounded
checker could not unwind for the simpler `layout::wrap` (#471), so nothing
is checked with Kani either.

What is stated before the code and tested with it, each with a mutant that
must fail:

- **No row is wider than the width**, for any text, at any width from 20.
  Mutant: a table laid out without checking that it fits.
- **Nothing is dropped.** Every character of the text that is not a mark
  the layout replaced is in the rows, in order. The marks it may replace
  are listed in one table in the code. Mutant: a fence's last row dropped.
- **Stable under appending.** For a text and any prefix of it, the rows of
  the prefix that end before its last open construct are rows of the whole
  text. Mutant: a table laid out before its end.
- **No attribute, no loss.** Without attributes the rows hold every
  character of the text. Mutant: `**` removed under `NO_COLOR`.
- **ASCII.** With `WRITFOLD_ASCII=1` the layout adds no character outside
  ASCII.

## Design

One module, `crates/writfold-harness-view/src/markdown.rs`: a function from
the text, the width, the measure and what the terminal can draw to rows of
toned runs. It is called where a text block is laid out today
(`layout.rs`), and nowhere else. It reads the text by line: a line is a
heading, a list item, a fence, a table row or prose by how it starts, and
inline marks are found inside one paragraph. It is not a CommonMark parser
and does not try to be: a construct it does not know is prose.

It needs the leading spaces of a row to be kept (#902).

## Compatibility and reversibility

A change of what is drawn only. `[screen] markdown = false` in the
operator's file draws text as written. Removing the feature removes one
module and one call.

## Alternatives

| Choice | Why not |
|---|---|
| A markdown parser crate | A dependency for a subset we can state in one table; its output would still need our layout rules and our widths |
| Tell the model to write plain text | Models write markdown in spite of it, and lists, code and tables are worth reading as such |
| Inline code in one of the tones, ticks gone | Colour would be the only sign, and every tone already has a meaning. (Reversed 22 December 2026: a tone of its own, and the ticks stay where it cannot be drawn) |
| Inline code on a fill, as a web page draws it | A fill is for a whole row here, and a filled word breaks where the row wraps |
| The whole of CommonMark's emphasis | It slants `*.py tests/*`; see "Emphasis is narrow on purpose" |
| Syntax colouring in fenced blocks | A palette of its own, a tokenizer for each language, and nothing the operator needs to act on |
| Boxes around tables and code | More rows of chrome, and box corners that break when a row is cut. (22 December 2026: a table gets a grid between its columns, which costs no row; still no outer box) |
| Lay a table out as it streams | Rows already on screen would move with every new row |

## Evidence and tests

- Golden frames for the four frames of [commands.md](../design/commands.md#markdown):
  80 columns, 60 columns, ASCII without colour, and the three moments of a
  streaming answer.
- The property tests above.
- A terminal test: a recorded answer with every construct, streamed in
  small pieces; the final rows equal the rows of the whole text.
- The frame budget of the load test holds with a long answer.

## Rollout

One issue, #910, in v0.6.0-dev.87, after #902.

## Unresolved questions

- Whether to draw links as terminal hyperlinks (OSC 8) where the terminal
  supports them. Left out: the URL is visible either way.
- Whether a selection in the full screen (#873) should leave out the code
  gutter. It should; it is a check for that issue's selection code, not a
  decision of this RFC.

## Decision log

- 22 December 2026, later: amended with "Second part" after the owner used
  the first. Reversed: the backticks of inline code (a `Code` tone, ticks
  kept without colour); italics (drawn, by a narrow rule). Added: quotes,
  links, rules, three heading levels, a grid and wrapping cells for
  tables. Three tones are added to the palette. Built with #948.
- 22 December 2026: accepted under the owner's standing approval. The
  backticks of inline code stay; italics are not drawn; a table that does
  not fit and cannot wrap its last column is shown as written.
