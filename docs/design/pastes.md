# Pastes in the prompt

A proposal of 25 December 2026, not built: a long paste stands in the prompt as one word that says what it is, `paste 1 · log · 180 lines`, and not as 180 lines. It is the picture of one item of [#918](https://github.com/writfold-dev/writfold/issues/918). [One picture](pastes/onepage.svg) shows the main frames and the two styles that were compared. This page says how it looks; when a paste folds, the keys, what the model is given and what is proved are designed apart from it, and where that design and a picture differ, the design wins.

**What the pictures assume** (all of it is for the behaviour design to decide)

| # | Assumed here | Where it shows |
|---|---|---|
| 1 | 180 lines fold and a one-line error message does not. Where the line lies between them is not said | [one](#one), [several](#several) |
| 2 | Pastes are numbered in the order they were pasted, from 1 in each prompt. A number is not given again when a paste is removed | [several](#several) |
| 3 | The cursor goes over a folded paste in one step, and stops on it | [steps](#steps) |
| 4 | On a paste: `esc` closes the card and puts the cursor after it, `tab` unfolds, `ctrl+o` opens it whole, `backspace` removes it. A turn that runs is stopped by the next `esc`, as with a list. `enter` sends the prompt, as everywhere in it | [on](#on) |
| 5 | A backspace right after a paste goes onto it and removes nothing; `ctrl+y` puts a removed paste back | [steps](#steps) |
| 6 | An unfolded paste is edited as text; `esc` folds it, and it is then called `edited` | [unfolded](#unfolded) |
| 7 | An unfolded paste gets nine rows, more than the six the prompt has today | [unfolded](#unfolded) |
| 8 | The kinds are `log`, `diff`, `JSON` and `table`, each found by its form alone; everything else is `text` | [kinds](#kinds) |
| 9 | One limit holds for a prompt with its pastes. 256 KB is only an example | [toolarge](#toolarge) |
| 10 | A paste that is over the limit does not go in at all; nothing is cut | [toolarge](#toolarge) |
| 11 | Characters a terminal would act on are kept, counted and shown as text. What the model gets for them is left open | [control](#control) |
| 12 | No `@name` in a paste is a path, folded or not, as today | [atname](#atname) |

**Recommended: style A, the word**, with the card of style C only while the cursor is on it.

- **The sentence stays a sentence.** The paste stands where it was put, so `paste 1 is from before paste 2` can be read, by the operator and later in the transcript.
- **Nothing moves while you type.** A paste adds no row of its own. The card opens only for the cursor, in the place of the lists.
- **It says what it is.** Number, kind, size. Claude Code and pi say the number and the lines; the kind shows at a glance that the right thing was in the clipboard.
- **One look everywhere**: in the prompt, in a queued message, after sending.

**What it is made of**

| Part | Look | Without colour |
|---|---|---|
| A folded paste | a word on the fill `TabWait`, one cell free at each end | `[paste 1 - log - 180 lines]` |
| The cursor is on it | the same cells on the fill `TabOpen`, and the card under the prompt | `>paste 1 - log - 180 lines<` |
| Something in it to know about | `!` as its first sign | the same |
| Its text, in the card, unfolded and in the pager | behind a faint `│` with dim line numbers; `┆` where one line goes on | `\|` and `:` |
| What is left out | a dim count: `… 175 more lines` | the same |

**Accent means that the keys act on the paste as one thing.** Unfolded, the keys act on letters, so its name is grey again.

**No new tone and no new sign.** `TabWait` and `TabOpen` get one more use, as `TabWait` has on the status line for `flow`; [palette.md](palette.md) names it when this is accepted. In sixteen colours, where `TabWait` has no fill, the square brackets stand there too. A picked path keeps its own tone, periwinkle, because it means something else: the harness will read that file.

**The size is in lines and KB, never in tokens.** The harness has no count of its own, and an estimate is not shown.

**Widths.** The word is never broken over two rows. Below 48 columns the kind goes. In the card and in an unfolded paste a long line ends in `…`; the pager wraps it. With fewer than 14 rows the card is one row and the window is three lines.

**Today** a paste goes into the prompt as text, six rows of it are shown, and a paste that would take the prompt over 8,192 bytes is dropped without a word (`editor.rs`). [Too large](#toolarge) is what is said in place of that silence.

**Taken from others.** Claude Code writes `[Pasted text [#1](https://github.com/writfold-dev/writfold/issues/1) +180 lines]` and pi `[paste [#1](https://github.com/writfold-dev/writfold/issues/1) +180 lines]` in the line. Oh My Pi puts a short mark in the line and a band of small cards over its editor, each with four lines of twelve cells, and asks for very long pastes what to do with them. The word in the line comes from the first two, the first lines from the third; that they show only for the cursor, the last lines, the kind and the first and last line numbers are ours. No question is asked after a paste.

**Open in the look**

- On the band of a sent message the fill of the word is only a little lighter than the band. The dim row under the message says it too, but on a poor screen the word may read as plain text there.
- `code` and prose are both `text`, because telling them apart is a guess. A wrong word would do little harm, so this can go the other way.
- Without colour, words typed by hand as `[paste 1 - log - 180 lines]` look like a paste. The cursor tells them apart, because it goes through them letter by letter.

The project, the paths, the pasted texts and all figures are examples.

Generated by [`render.py`](render.py) from [`src/pastes.txt`](src/pastes.txt); do not edit the SVGs.

| Screen | State |
|---|---|
| [A paste in a sentence](#one) | planned |
| [A paste in a sentence, at sixty columns](#one60) | planned |
| [At forty columns](#narrow) | planned |
| [Style A, the word: recommended](#stylea) | planned |
| [Style B, the ledger](#styleb) | planned |
| [Style C, the card](#stylec) | planned |
| [The three styles at sixty columns](#styles60) | planned |
| [The cursor on a paste](#on) | planned |
| [The cursor on a paste, at sixty columns](#on60) | planned |
| [Step by step](#steps) | planned |
| [Unfolded in place](#unfolded) | planned |
| [Unfolded in place, at sixty columns](#unfolded60) | planned |
| [Several pastes in one prompt](#several) | planned |
| [Several pastes, at sixty columns](#several60) | planned |
| [A diff, a table, one long line](#kinds) | planned |
| [A diff, a table, one long line, at sixty columns](#kinds60) | planned |
| [An @name inside a paste](#atname) | planned |
| [After sending](#sent) | planned |
| [Opened with ctrl+o](#sentopen) | planned |
| [After sending, at sixty columns](#sent60) | planned |
| [Too large](#toolarge) | planned |
| [Too large, at sixty columns](#toolarge60) | planned |
| [Characters the terminal must not get](#control) | planned |
| [Without colour, in ASCII](#ascii) | planned |
| [Without colour, in ASCII, at sixty columns](#ascii60) | planned |
| [A short terminal](#short) | planned |
| [A short terminal, at sixty columns](#short60) | planned |

<a id="one"></a>
## A paste in a sentence

**Planned.** A proposal. The whole session, a moment after the paste, then as the sentence goes on. Drawn at 119 columns.

The paste is one word of the sentence, on a fill, and says three things: which paste, what kind, how much. No row is added, so the transcript does not move. For one key the place for news confirms what arrived and names the key that shows it.

![A paste in a sentence](pastes/one.svg)

<a id="one60"></a>
## A paste in a sentence, at sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The paste is never broken over two rows: where it has no room it goes to the next row whole.

![A paste in a sentence, at sixty columns](pastes/one60.svg)

<a id="narrow"></a>
## At forty columns

**Planned.** A proposal. Drawn at 40 columns.

Below 48 columns the kind goes, then the word `lines`. The number and the count stay.

![At forty columns](pastes/narrow.svg)

<a id="stylea"></a>
## Style A, the word: recommended

**Planned.** A proposal. Drawn at 119 columns.

All of it is in the sentence. It adds no row of its own, three pastes read as one sentence, and it looks the same after sending. What it does not show, the first lines, the card shows when the cursor is on it.

![Style A, the word: recommended](pastes/stylea.svg)

<a id="styleb"></a>
## Style B, the ledger

**Planned.** For comparison. Drawn at 119 columns.

A short name in the sentence and one row under it for each paste, with its first line. The eye goes back and forth between the two, and each paste moves the transcript by a row.

![Style B, the ledger](pastes/styleb.svg)

<a id="stylec"></a>
## Style C, the card

**Planned.** For comparison. Drawn at 119 columns.

Each paste shows its first lines all the time. Clear for one paste; three of them take eighteen rows, which is more than the prompt itself has, and the end of the log is still not seen.

![Style C, the card](pastes/stylec.svg)

<a id="styles60"></a>
## The three styles at sixty columns

**Planned.** For comparison. Drawn at 60 columns.

Three pastes in one prompt, three ways.

![The three styles at sixty columns](pastes/styles60.svg)

<a id="on"></a>
## The cursor on a paste

**Planned.** A proposal. ← or → onto the paste; it is one step of the cursor, not twenty-four. Drawn at 119 columns.

The paste turns to the accent fill and the text cursor is gone: the keys act on the whole of it. A card opens where every list opens, under the prompt: the size, the first three lines and the last two, because the end of a log is where it went wrong. The next step of the cursor closes it.

![The cursor on a paste](pastes/on.svg)

<a id="on60"></a>
## The cursor on a paste, at sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The same card. A line with no room ends in `…`; `ctrl+o` has it whole.

![The cursor on a paste, at sixty columns](pastes/on60.svg)

<a id="steps"></a>
## Step by step

**Planned.** A proposal. Only the prompt and the place for news are drawn. Drawn at 119 columns.

Moving over the paste is one step, and so is removing it. The first backspace only goes onto it, the second takes it away: two keys, as for everything that loses work. `ctrl+y` puts it back, as it does for any deletion.

![Step by step](pastes/steps.svg)

<a id="unfolded"></a>
## Unfolded in place

**Planned.** A proposal. `tab` on the paste unfolds it, `esc` folds it again. Drawn at 119 columns.

The words around it stay where they are. The fill is grey again, because the keys now act on letters: accent always means the paste as one thing. The text is a window of nine rows behind the gutter of quoted text, with its own line numbers; what is above and below is counted, and the place for news says where the cursor is. It is edited like the rest of the prompt.

![Unfolded in place](pastes/unfolded.svg)

<a id="unfolded60"></a>
## Unfolded in place, at sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The paste has a row of its own. Lines are cut at the edge here and not wrapped, so nine rows stay nine lines; the line with the cursor scrolls sideways.

![Unfolded in place, at sixty columns](pastes/unfolded60.svg)

<a id="several"></a>
## Several pastes in one prompt

**Planned.** A proposal. Drawn at 119 columns.

Each has its number, so the sentence can speak of `paste 2`. A short paste stays text: the error message here was pasted too, and only its words matter.

![Several pastes in one prompt](pastes/several.svg)

<a id="several60"></a>
## Several pastes, at sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The same prompt. A paste keeps its number, its kind and its size at this width.

![Several pastes, at sixty columns](pastes/several60.svg)

<a id="kinds"></a>
## A diff, a table, one long line

**Planned.** A proposal. The status line is left out here; it is the one of the frame above. Drawn at 119 columns.

The kind is named only where the text has that form from its first line to its last; everything else is `text`, code and prose alike. The third fact is the one that tells the size of that kind, and the card of a diff starts at its first change. A line that goes on is marked `┆`, as in the pager.

![A diff, a table, one long line](pastes/kinds.svg)

<a id="kinds60"></a>
## A diff, a table, one long line, at sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The same cards.

![A diff, a table, one long line, at sixty columns](pastes/kinds60.svg)

<a id="atname"></a>
## An @name inside a paste

**Planned.** A proposal. Nothing in a paste is read as a path; that is so today. Drawn at 119 columns.

A path you picked has the tone of what the harness will do, and is counted at the right. The names inside the paste are plain, folded and unfolded, are not counted, and the card says why.

![An @name inside a paste](pastes/atname.svg)

<a id="sent"></a>
## After sending

**Planned.** A proposal. Drawn at 119 columns.

The message keeps the words and the paste where they stood. Under it one dim row says what is folded away and the key that shows it, as under a long command. The row is the harness’s and is never part of a copy.

![After sending](pastes/sent.svg)

<a id="sentopen"></a>
## Opened with ctrl+o

**Planned.** A proposal. Drawn at 119 columns.

In the pager the paste stands whole under its message, behind its gutter and with the line numbers the answer can name. From the prompt, `ctrl+o` on a paste shows that paste alone, so it can be read before it is sent.

![Opened with ctrl+o](pastes/sentopen.svg)

<a id="sent60"></a>
## After sending, at sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The same message.

![After sending, at sixty columns](pastes/sent60.svg)

<a id="toolarge"></a>
## Too large

**Planned.** A proposal. The limit and the sizes are examples; the behaviour design sets them. Drawn at 119 columns.

Said under the prompt, where the lists stand: first what did not happen, then the limit, then one way on. It stays until a key. Nothing is ever cut without a word: a paste goes in whole or not at all.

![Too large](pastes/toolarge.svg)

<a id="toolarge60"></a>
## Too large, at sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The words wrap and are never cut.

![Too large, at sixty columns](pastes/toolarge60.svg)

<a id="control"></a>
## Characters the terminal must not get

**Planned.** A proposal. Showing them as text is the rule the transcript has ([#1315](https://github.com/writfold-dev/writfold/issues/1315)). Drawn at 119 columns.

The paste carries a `!` from the moment it is there, also after it was sent. The card shows each such character as text, in the warning tone, and says how many there are. What the model is given is for the behaviour design; the pictures do not say it.

![Characters the terminal must not get](pastes/control.svg)

<a id="ascii"></a>
## Without colour, in ASCII

**Planned.** A proposal. `NO_COLOR` with `WRITFOLD_ASCII=1`. Drawn at 119 columns.

Square brackets stand where the fill was, as on the status line for `[flow]`. With the cursor on it the brackets turn into arrowheads that point at it. Both take the two cells the fill has at its ends, so nothing moves.

![Without colour, in ASCII](pastes/ascii.svg)

<a id="ascii60"></a>
## Without colour, in ASCII, at sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The same signs.

![Without colour, in ASCII, at sixty columns](pastes/ascii60.svg)

<a id="short"></a>
## A short terminal

**Planned.** A proposal. Fewer than 14 rows, where the status line is one row. Drawn at 119 columns.

The paste in the sentence is the same at any height. The card gives way to one row with the size and the first line, and the window of an unfolded paste to three lines. `ctrl+o` has the whole screen.

![A short terminal](pastes/short.svg)

<a id="short60"></a>
## A short terminal, at sixty columns

**Planned.** A proposal. Drawn at 60 columns.

The same, narrow.

![A short terminal, at sixty columns](pastes/short60.svg)
