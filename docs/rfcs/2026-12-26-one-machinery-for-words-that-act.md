---
rfc: "2026-12-26-one-machinery-for-words-that-act"
title: "One machinery for words that act: `/` and `@` share one tokenizer, one matcher, one order, one list and one rule for Enter"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/1684"
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One machinery for words that act

A draft, for [#1684](https://github.com/writfold-dev/writfold/issues/1684).
Its first user is [#1669](https://github.com/writfold-dev/writfold/issues/1669)
(a skill named with `/` anywhere in a prompt), which is built on the shape
of this text in [#1682](https://github.com/writfold-dev/writfold/pull/1682).

## Summary

A word of the prompt that begins with `/` or `@` can act: it runs a
command, loads a skill, or brings in a file. Under such a word a list
filters while one types. Today each of these has its own code: two
tokenizers, six ways to match, three orders, two list states and two edge
modules. This RFC makes them one machinery with stated laws.

- **One tokenizer.** `spans` says which words of a draft begin with a
  trigger, in one pass, for both triggers. A folded paste is a byte like
  a blank to it: nothing inside a paste is a word.
- **One answer to "what acts".** `acts` gives the words that act when the
  draft is sent. The marks in the prompt, the effects at the send and the
  marks of the sent row are three readings of that one list, so a word is
  marked if and only if it acts.
- **One matcher and one order.** Six classes in this order: the letters
  are the name, the name begins with them, the name holds them as one
  run, the path does, the name holds them in order, the path does. Inside
  a class the shorter stands first, then the source's own order. The
  order is total and does not depend on the order of arrival.
- **One bound, and it is said.** A list keeps the best 200. The count row
  says how many match. A candidate that matches is lost only behind 200
  that stand before it.
- **Typing on only narrows.** A letter typed never brings in a candidate
  that did not match before. The machinery uses this: a key that goes on
  reads only what matched the last letters.
- **One rule for Enter.** Enter takes a row only from the rows for the
  letters as they are; the row a key moved to, else the row the last
  frame for these letters showed in focus, else the first row. Rows that
  arrive late never change what it takes.
- **The set of triggers is closed.** `Trigger` is an enum of two. A third
  is a variant, three table rows and a source, at compile time. Nothing
  registers at run time.

The drafts in [the folder beside this text](2026-12-26-one-machinery-for-words-that-act/)
check alone: `Words.lean` (79 laws, 91 ground cases, 37 planted mistakes,
each refused at the law it names), the draft of the planned model
`HarnessList.tla` (six invariants, six mutants, seven probes) and
`match_draft.rs` (the matcher over bytes on 725,459 small cases, and its
timing on 100,000 paths). `sh check-words.sh lean|tlc|bytes` runs them.

## What exists

Every place of the harness where what is typed selects among rows, at
`f0dbda90b`. Paths are under `crates/writfold-harness-view/src` unless
they begin with `apps/`.

| List | Where | Finds the word by | Matches by | Order | Bound | Letters shown |
|---|---|---|---|---|---|---|
| commands after `/` | `slash.rs:274-288` | the line begins with `/` (`Menu`, `commandlike`) | `starts_with` | the table's: what only shows something first | none | no |
| `/model NAME` | `models.rs:133` | the line's rest | `id.contains`, case kept | the provider's | none | no |
| `/resume WORDS` | `sessions.rs:55-71` | the line's rest | lower case, `contains` in the id or the first prompt | newest first | none | no |
| `/reports WORDS` | `drafts.rs:35-46` | the line's rest | lower case, `contains` in id, name or title | newest first | none | no |
| `/skills`, `/agents` | `declared.rs:87` | the line's rest | `id.contains`, case kept | by name | none | no |
| files after `@` | `paths.rs` (`word`), `paths/rank.rs` | the last `@` left of the cursor in the run between blanks | four classes: a run in the name, in the path, letters in order in the name, in the path | class, length, path | 200, count said | yes |
| skills after `/` in a prompt (#1682) | `words.rs`, `words/rank.rs` | `spans` | six classes, a run only | class, length, the source's order | 200 | yes |
| the effort slider | `effort.rs:120` | the line's rest | `starts_with` on a stop's name | the stops' | none | no |
| going back (`esc` `esc`) | `apps/writfold-agent/src/present/rewind.rs` | no word | no filter | newest first | none | no |
| the agent picker | `picker.rs` | no word | no filter | the roster's | none | no |

The keys are read in two modules (`apps/writfold-agent/src/edge/at.rs`
for `@`, `edge/lists.rs` for the lists under a command, and with #1682
`edge/skills.rs`). The focus is held in two ways: `list::List` holds the
row's identity; the `@` list holds it through `edge/at.rs` and
`present/files.rs`. A pick of a file crosses two threads; a pick of a
command does not.

## The shape

One module, `words`, in `writfold-harness-view`. It reads no file, no
clock and no key. Its functions over bytes are written as the proved
kernels are (plain loops over `&[u8]`, whole numbers, no trait object),
so that they move into a proved crate without being rewritten (step W5).

| Type | What it is |
|---|---|
| `Trigger { Slash, At }` | the closed set of triggers |
| `Span { trigger, at, end }` | a word: its opener's byte and the byte after its last |
| `Draft { text, inert, folds, shut, taken, prompt }` | a draft as this looks at it: its bytes; the ranges no key typed (pasted, yanked); the folded pastes; the ranges Esc closed; the ranges a pick put there, each with what it picked; whether it is a prompt or a command's line |
| `Known` | what a word may name: the commands, the skills that can be loaded |
| `Acts { command, named, leads }` | what the draft does when sent |
| `Candidate { id, hay, name, order }` | a row a source offers: its identity, the bytes matched, where its name begins, its place in the source's order |
| `Source { Commands, Skills, Files, Models, Sessions, Reports, Agents }` | the closed set of sources: for each, whether it takes letters in order or a run only, the classes it tells apart, whether the shorter stands first, and whether its candidates are there at once or arrive |
| `Rows { letters, rows, all, complete }` | the answer for some letters: the rows kept, how many match, whether the source has finished |
| `list::List` | the focus, by the row's identity (as today, #847) |

| Function | What it decides | Draft law |
|---|---|---|
| `spans(text, folds)` | the words | apart, in the draft, the same wherever they stand |
| `acts(draft, known)` | which words act | marked if and only if it acts |
| `listed(draft, cursor)` | the word the list is for | the cursor is in it; not a closed word |
| `rank(candidates, letters, source)` | the rows and the count | matches, bound, order, narrowing |
| `marks(hay, letters, class)` | the bytes that matched | whole characters, in order, they spell the letters |
| `pick(text, span, row)` | the draft after a pick | the span and nothing else |
| `enter(letters, moved, painted, rows)` | the row Enter takes | from the rows for the letters as they are |
| `spans::moved(range, edit)` | a range after an edit | as today (`apps/writfold-agent/src/editor/spans.rs`, under Kani) |

What is IO, and stays outside: the walk of the tree, reading the skills
and the sessions, loading a skill at the send, reading keys, painting.

**Which thread does what.** The input thread owns the draft and the list's
state for every source: which word, open or closed, the row moved to. It
matches a source of at most 1,024 candidates itself (500 names take 0.05
ms). A larger source is matched on the names thread, which holds the
store of candidates and answers with `Rows`. The loop draws. No thread
reads a folder or matches a tree while it holds a key.

### The words of a draft

A word begins with its trigger where a word may begin: at the start,
after a blank, a quote, an opening bracket or a folded paste. It ends
before the first byte that is not one of its letters.

| | `/` | `@` |
|---|---|---|
| its letters | letters, digits, `-`, `_`, `.`, `:` | every byte but a blank and a fold |
| ends before | anything else | a blank or a fold; a new `@` where a word may begin |
| acts only when what follows is | a blank, a fold, the end, or one of `,;!?)]}"'` and the backtick | the same |

So `/review/x` names no skill. Inside an `@` word a `/` begins nothing: a
path may hold `(/`. A closing `.` or `:` is a letter of a `/` word, so the
name may also be the letters without it (`/review.` loads `review`).

### What acts

A word acts when all of these hold.

1. Esc did not close it (`shut`).
2. Either a pick stands on exactly its bytes (`taken`), and then it names
   what was picked; or every byte of it was typed, what follows ends a
   word, and its letters name something (`Known`).

A pick wins over "not typed": a path taken from the list and killed and
put back with Ctrl+Y is still that pick, as long as the range is exactly
the word. Anything else that was pasted or yanked is text.

The list has a looser rule than the send: `listed` opens for a word under
the cursor that is not wholly untyped and not closed, also before it ends
as a word. It opens on an edit inside the word, not when the cursor walks
in.

### Matching and the order

`rank` asks of each candidate its class for the letters, or that it does
not match.

| Class | The letters |
|---|---|
| Exact | are the name (the path's last part) |
| Prefix | begin the name |
| NameRun | stand in the name as one run |
| PathRun | stand in the path as one run |
| NameOrder | stand in the name in order |
| PathOrder | stand in the path in order |

A source says which it wants. Files take letters in order. Skills,
commands and the lists after a command take a run only: with a skill
`tidy-map`, the words `see /tmp` must not name it. A source may count the
better classes as one (files keep their four groups until W3 decides
otherwise, decision 1). The key of a row is `(class, length, order)`:
the shorter path first, then the candidate's place in the source's own
order. The commands say that length does not count, so in every class
they stand as their table has them: what only shows something first.

The place is a number given with the candidate, not its position of
arrival: for files the rank of the path among all paths, for sessions and
reports the newest first, for skills by name. Two candidates of one
source never have one key.

Letters are compared whatever the case of ASCII letters. A letter outside
ASCII matches in the other case where both forms have as many bytes
(decision 2). The store keeps each candidate's bytes in lower case, made
once when the candidate arrives; a key folds only the letters typed.

### Enter

The list is the input thread's; the rows of a large source arrive from
the names thread; the frame is the loop's. Enter is decided by one pure
function of four things: the letters as they are, the row a key moved to
since they changed, the last frame, and the rows.

1. With no rows for the letters as they are, it takes nothing. The pick
   waits, and no key is read until they come or 200 ms pass (decision 4).
   After that the list says it is still looking.
2. It takes the row a key moved to, if it is still among the rows.
3. With no such key, where the last frame was drawn for these letters, it
   takes the row that frame showed in focus, or nothing when it showed
   none or that row is gone. A better candidate that arrived after the
   frame does not take its place.
4. With no frame for these letters (typed ahead of the screen), it takes
   the first row for these letters. The same keys take the same row,
   however fast they came.

Rows that are there and empty are not a list: Enter is then the prompt's
key and sends it. Esc closes the list for the word until a key is typed
into it; rows that arrive do not open it again. A turn that ends changes
nothing of the list.

## The laws

`Words.lean` is core Lean, 1,629 lines. Each law below is a theorem
there; each planted mistake of `words_mutants.py` changes one definition
and must be refused at the law named and at a ground case.

| What can be said | Laws | Planted mistakes |
|---|---|---|
| The words never overlap and lie in the draft. | `spans_apart`, `spans_within` | a word that runs into the next |
| A blank or a folded paste is in no word, begins none, and a word may begin after it. | `sep_in_no_word`, `sep_no_begin`, `sep_no_letter`, `sep_frees` | a fold inside a word; a blank inside a word; no word after a fold; a fold that opens a word |
| The words are the same wherever they stand: across a blank or a fold, the words of the whole are the words of the left part, then those of the right part moved by its place. So an edit right of it leaves the words to its left, and an edit left of it moves the words to its right by the change of length. | `spans_split`, `edit_right_keeps_left`, `edit_left_moves_right`, `scan_shift` | a scan that counts from the draft's start |
| A word is marked if and only if it acts, and the marks and the effects are one list. | `marked_iff_acts`, `effects_beside_marks` | marks of another list |
| A word with a byte no key typed acts only by a pick on exactly its bytes. Nothing inside a paste acts. | `inert_acts_only_by_pick`, `touches_shares_a_byte`, `taken_is_exact` | a pasted word acts; a paste beside a word counts; a pick names its neighbour |
| A word that does not end as a word acts only by a pick. | `unended_acts_only_by_pick` | a word inside a word acts |
| A word Esc closed neither acts nor lists. | `shut_never_acts`, `shut_never_lists` | a closed word acts; a closed word lists |
| A word names what was picked, or what its letters name, and nothing else. | `acts_as_named` | (the two above) |
| The list is for a word that holds the cursor after its opener. | `listed_holds_cursor` | a list before the word |
| A pick replaces the word's bytes and nothing else: the bytes before and after stand, and the length changes by the difference. | `pick_keeps_before`, `pick_keeps_after`, `pick_length` | a pick eats the next byte; a pick keeps the opener |
| Typing on only narrows: what matches longer letters matched the shorter. | `narrowing`, `hits_narrow`, `typing_on_only_narrows` | no list under two letters; a run counted from its second letter |
| The cheap look never refuses a match. | `quick_no_is_no`, `quick_iff` | the look wants the letters in front; the look counts the letters |
| Exact means the name is the letters; a source that takes a run only has no class of letters in order. | `exact_iff`, `runs_have_no_order_class`, `hits_iff` | a beginning counts as the name; letters in order name a skill |
| The order is total, the same for the same input, an exact name first, then a beginning, then the rest; in a class the shorter, then the source's order; a source that keeps its own order keeps it. | `le_total`, `le_trans`, `le_antisymm`, `exact_then_first`, `shorter_then_source_order`, `own_order_alone`, `key_tells_apart` | a beginning before the name; equal keys with no order; the longer path first; ties by arrival; the shorter command first |
| Every row shown matches; there are at most as many as the bound; when no more match than the bound none is lost; one that is lost stands behind every row shown; the count is of all that match. | `shown_matches`, `shown_length`, `nothing_lost_within_bound`, `lost_only_behind` | rows that do not match; no bound; rows as they came; the count is of the rows |
| The rows do not depend on the order of arrival. | `shown_whatever_the_arrival` | (ties by arrival) |
| Enter takes a row only from the rows for the letters as they are; the row moved to; else the row the frame showed; with no rows it waits; typed ahead it takes the first. | `enter_from_rows_for_now`, `enter_is_the_row_moved_to`, `enter_is_the_focus_shown`, `enter_waits_for_rows`, `typed_ahead_takes_first` | Enter takes the first row; rows for other letters; a frame that showed none; a row that is gone; a move forgotten; a move to a row that is gone |

Checked here with Lean 4.35: no error, no warning; 79 theorems, 91
ground cases; 37 mutants, each refused where named. The theorems rest on
`propext`, `Quot.sound` and for 11 of them `Classical.choice`; none on
`sorryAx`.

**What the laws do not say.**

- They are over the kinds of bytes and over letters as numbers. That the
  shipped functions over bytes agree with them is the proved crate's work
  (W5, by extraction as Core's are). Until then it is `match_draft.rs`
  and the wiring tests.
- "Survives every edit" is two things. The words carry no state: they are
  a function of the text, so there is nothing to survive, and the split
  law says an edit elsewhere does not move them wrongly. The ranges that
  do carry state (`inert`, `shut`, `taken`) move by `spans::moved`, whose
  laws are where they are today (whole numbers under Kani); they come
  into the crate with W5. Undo must restore the three with the text: the
  editor's history keeps them, and W3 tests it.
- The order of the rows that remain may change when a letter is typed
  (a candidate's class changes). Only the set is promised to narrow.

## Things that interleave

`spec/HarnessList.tla` is planned (step W4). Its draft,
[`HarnessList.tla`](2026-12-26-one-machinery-for-words-that-act/HarnessList.tla),
has one word, the input
thread with its keys (a letter, a move, Esc, Enter), the names thread
that finds three candidates one at a time in any order and publishes
rows for the letters it last heard of, the loop that paints at any
moment, and a turn that ends at any moment. A smaller number is a better
row, so a candidate found late can come to stand first.

| Invariant | Says | Its mutant |
|---|---|---|
| `TakenMatches` | Enter takes only what matches the letters as they are | rows for other letters will do |
| `TakenWasSeen` | it takes the row moved to, or the row the frame for these letters showed, and anything else only when no frame was drawn for them | Enter takes the first of the newest rows; the focus is a row's number |
| `TakenWhileOpen` | a pick is applied only to an open list | a turn's end closes the list |
| `ShutStaysShut` | a list Esc closed stays closed until the word is typed into | rows that arrive open it |
| `QuietWhileWaiting` | no key is read while a pick waits | keys are read |
| `RowsMatch` | the rows published match the letters they are for | (none) |

TLC 2.19: the design holds over 31,596 states; each of six mutants
violates the invariant named; seven probes are reached, among them a
candidate found after the frame that stands first, and Enter that still
takes the row shown. Not modelled: several words, a backspace, the bound
of 200, the draft's text.

"The focus is a row's number" is how a list goes wrong when rows arrive
late: the number stays and the row under it changes. `list::List` holds
the identity, and this model is why it must.

## The matcher over bytes

The laws speak of letters. The function reads UTF-8. `match_draft.rs`
holds the function as it would ship and asks the same questions of
characters with no bytes in sight. `small` compares them on every hay of
up to four characters and every needle of up to three, over an alphabet
whose encodings share bytes (`é` C3 A9, `í` C3 AD, `中` E4 B8 AD, a
four-byte character, `a`, `A`, `/`): 725,459 pairs, 55,626 classes,
57,934 marks.

- In order, a run and a beginning answer as the characters do.
- Exact and Prefix are what the characters say; a run-only source has no
  class of letters in order.
- Every mark begins and ends on a character, the marks are in order and
  apart, and what they hold is the letters typed.
- A longer needle that holds means the shorter held.
- The cheap look never refuses a match.

Why bytes are enough: in UTF-8 no character's bytes are a part of
another's, and a first byte is never a later byte. A needle of whole
characters found byte for byte in a hay of whole characters therefore
lies on character borders. The check is the evidence for the draft; for
the shipped function it is a Kani harness over all byte strings of a
bound (W5). `cargo-kani` was not at hand for this RFC, so that is an
obligation, not a result.

## Display

The rows are laid by the layout kernel
([RFC](2026-12-24-layout-kernel.md)), not by this one. What is whose:

| Question | Answered by | State |
|---|---|---|
| which rows are in view when the focus moves | `window::follow` (in the window) | accepted, not built (C4) |
| where the columns stand, the same for all rows and while one types | `table::columns` (aligned, within, still) | accepted, not built (C4) |
| a path too long for its room | `cut::keep` (whole or marked), cut at the left so the name stays | accepted, not built (C3, #1400) |
| which bytes of a row are matched letters | `words::marks` | this RFC |
| what a row holds | the source: label, middle, right (`list::Row`) | as today |

Until C3 and C4 the rows go through `cells::fit_line`, as #1682's do.

The matched letters are shown in every list that filters, in the tone
`@` uses today. A mark is a range of the label's bytes on character
borders, so a cut either keeps a marked character whole or drops it; a
mark is never drawn on half a character, and the cut's own sign is never
marked.

| Width | Label | Middle (what it does, the title) | Right (the count, the state) |
|---|---|---|---|
| 60 | grows; a path is cut at the left | dropped when under 16 cells are left | stays |
| 80 to 120 | as wide as the widest row in view, at most half | the rest, cut at the right | stays |
| 160 | at most half | at most 72 cells | stays |

The count row (`37 of 4,120 match`) and the row for a source that has not
finished (`looking, 12,400 files so far`) are rows of the list and stand
at every width. The frame checker of C2 (#1399) gets each list at 60, 80,
100, 120 and 160 columns.

## Speed

Speed is a law of its own, in two kinds as the KB's is (#1373): counts
that the gate refuses, and times that it says.

| | Budget | Measured |
|---|---|---|
| K1 | a key that goes on from the last letters reads no candidate that did not hold them | holds; the draft fails otherwise |
| K2 | a key asks for no memory once the buffers have the source's size: nothing per candidate, nothing per key | 0 allocations on every key |
| K3 | a candidate that lacks a typed letter is passed over on eight bytes, unread | `zzq`: 0 of 100,000 read |
| K4 | a candidate's bytes are read at most five times a key | by construction (the five questions of `class`) |
| K5 | the names thread matches in slices of 8,192 candidates and looks for newer letters between them | not built |
| K6 | the input thread matches at most 1,024 candidates a key; rows are published at most once a frame | not built |
| T1 | a key on 100,000 paths: median under 16 ms, one frame | 0.06 to 6.4 ms every path; 0.00 to 5.7 ms typed on |
| T2 | a key on 500 names: under 1 ms | 0.05 ms the slowest |
| T3 | taking in 100,000 paths (lower case, name's place, set of letters): under 50 ms | 8.0 ms |

Measured with `sh check-words.sh bytes` on one machine with four cores
given and others busy, best of five, on 100,000 made paths of 3,981,308
bytes. Some rows:

| Letters | Match | Today (`paths/rank.rs`), ms | Draft, every path, ms | Draft, typed on, ms | Read |
|---|---|---|---|---|---|
| `s` | 80,582 | 4.71 | 3.02 | 3.01 | 80,582 |
| `sr` | 46,082 | 7.30 | 5.85 | 5.71 | 65,031 |
| `src` | 16,791 | 6.64 | 3.80 | 2.94 | 34,025 |
| `srcma` | 3,520 | 4.52 | 2.35 | 0.88 | 7,795 |
| `srcmain` | 364 | 5.14 | 2.15 | 0.09 | 710 |
| `kb` | 36,920 | 8.83 | 6.40 | 4.56 | 52,718 |
| `viewtest.rs` | 11 | 4.86 | 2.04 | 0.00 | 11 |
| `zzq` | 0 | 3.53 | 0.06 | 0.00 | 0 |

Today's function costs the same at every letter, 3 to 9 ms, because it
reads every path again. The draft's cost falls with what is left. Its
first two letters are no faster than today's: there most paths match and
must be read. The made tree has no `z` and no `q`; a real tree has, and
there the last row is less flattering. `PATHS=file` runs the same on a
list of real paths.

Where the time goes and what is not done: the matcher reads bytes one at
a time. A search by machine words (as `memchr` does) would make the first
letters about four times faster and is not in the draft, because the
kernel's subset has no such search and a second, unproved path beside the
proved one is the kind of thing this harness is built to avoid. If T1 is
ever missed, that is the first thing to weigh.

T1 to T3 are said by the gate when late, as `scripts/kb_timing.py` says
them; K1 to K6 fail it.

## Compared with others

What is published, read on 2026-12-26. Ideas are taken; no code is.

| | Matches by | Order | Bound | Late results and Enter |
|---|---|---|---|---|
| fzf (`src/algo/algo.go`) | letters in order; v2 is a modified Smith-Waterman, O(nm) on a match | a score: 16 a letter, gap -3 then -1, +8 at a word's start, +7 at a camel hump, +4 for a run, the first letter's bonus twice | none in the algorithm | not its matter |
| nucleo (README) | fzf's scoring with two matrices; a quick reject first (strongest on ASCII bytes) | the same score | none stated | a tick system (in comments only); not verified here |
| pi (`packages/tui/src/fuzzy.ts`, `autocomplete.ts`) | commands: letters in order, greedy, lower case. Files: `fd` is run twice a query, at most 100 results each, then scored 100 exact, 80 beginning, 50 in the name, 30 in the path | commands by score with a stable sort; files by score, depth, length, name | files: 100 from `fd`, then 20 | a run can be aborted; `/` only at the line's start, `@` anywhere |
| opencode (`packages/cli-rs/crates/ui/src/fuzzy.rs`, `tui/src/prompt/autocomplete/mod.rs`) | a port of fuzzysort over UTF-16 units, accents folded, a set of letters as a first look | a score; doubled for a beginning; times recency | 10 rows; 20 files asked for | results carry a generation and old ones are dropped; the selection is a number, set to 0 when the letters change and clamped when results change |
| Claude Code | not published | not published | not published | its documentation names a setting that hands file suggestions to a command of one's own; not re-read here |

**Taken from them.** The quick reject by a set of letters (nucleo,
fuzzysort): here with a law, `quick_no_is_no`. Re-matching only what
matched when the pattern grows, which finders of this kind are known for
(not verified in what was read): here it rests on `narrowing`. Results
tagged by what they answer
(opencode's generation): here `Rows.letters`, and `TakenMatches`. Bytes
stored once in lower case (nucleo's ASCII path).

**Not taken.** A score that adds bonuses. It ranks `fb` to `foo_bar`
well, and nobody can say from the screen why a row is first. Six classes
can be said in one line each and proved to be a total order; a score of
that kind needs an optimal alignment (O(nm), a matrix a candidate) to be
the same every time. A class "the letters begin words of the name" could
stand between NameRun and NameOrder later; it is one more row of the
table and not proposed now. Recency as a factor of the score: an order
that moves with use is not the same for the same input. Where newest
first is the point (sessions, reports) it is the source's order, and that
is in the key.

**What is better here, and why.**

- The first row can be predicted: the name typed whole stands first, as a
  law. With an additive score it usually does.
- Nothing is lost unsaid. Every candidate is matched and the bound of 200
  is applied after the order, with the count shown. A bound on the walk
  (100 from `fd`) can drop the best row before it is scored.
- Enter takes what was seen. A selection held as a number takes whatever
  row stands under that number when results change; here the focus is the
  row, and the model has the case.
- Marks and effects are one function, so a word cannot look as if it acts
  and then not act, or the reverse.
- No process is started and no file is read for a key.
- The order does not depend on arrival or on a heap's ties.

It can be so because the tokenizer, the editor's ranges, the store, the
list and the painter are parts of one program that can state a law across
their borders. A plugin cannot promise what the frame showed.

## What it replaces

| Today | Becomes | Step |
|---|---|---|
| `paths::word` (the `@` word) | `words::spans` and `listed`, trigger `At` | W3 |
| `paths/rank.rs` (`Class`, `matching`, `marks`, `KEPT`) | `words::rank` with source `Files`; the file is deleted | W3 |
| `paths::Picked` and `editor/places.rs` (`take`, `typed`, `mark`, `close`, `closed`) | `Draft.taken` and `Draft.shut`, ranges moved by `spans::moved` | W3 |
| `named.rs` as first written for #1669 | `words.rs` (done in #1682) | W1 |
| `edge/at.rs` and `edge/skills.rs` | one `edge/words.rs`: the keys of the list under a word, for both triggers | W3 |
| `edge/at.rs` `Held`, `Said::Take`, `take_answer` | `words::enter` over `Rows` and the last frame | W4 |
| `slash.rs:274-288` (commands by `starts_with`) | `rank` with source `Commands`: a run only, the table's order in every class. `/plan` then also finds `/show-plan`, after what begins with it | W2 |
| `models.rs:133` | `rank` with `Models`: any case, a beginning before a run | W2 |
| `sessions.rs:55-71` | `rank` with `Sessions` over the id and the first prompt, newest first in a class | W2 |
| `drafts.rs:35-46` | `rank` with `Reports` over id, name and title | W2 |
| `declared.rs:87` | `rank` with `Skills` and `Agents` | W2 |
| `slash::Menu` (its focus and keys) | stays: it is `list::List` already. Its rows come from `rank` | W2 |
| `effort.rs:120` | stays. A slider has stops, not rows that filter: what is typed moves the handle to a stop and removes none | not moved |
| going back (`present/rewind.rs`) | stays. Nothing is typed into it | not moved |
| the agent picker (`picker.rs`) | stays. Nothing is typed into it; its focus is by identity already | not moved |
| a folded paste as a special case of each reader | a kind of byte in `spans` | W1 |
| the sent row's marks | `acts` over the sent text with its ranges | W1 |

A candidate with several fields (a session's id and its first prompt) is
matched on each and takes its best class; the label shows the marks of
the field that gave it.

## Later triggers, and no plugins

`Trigger` and `Source` are enums. A third trigger is:

1. a variant;
2. its row in three tables: after which bytes it may begin, which bytes
   are its letters, which bytes end it;
3. a source, with its mode, its classes and its order;
4. what its word does at the send, in `acts`;
5. its ground cases in `Words.lean`.

The laws of the words are stated for any trigger and rest on three facts
about the tables (`sep_no_begin`, `sep_no_letter`, `sep_frees`): a blank
or a fold is in no word, begins none, and frees the next. A new row that
keeps them needs no new proof; one that breaks them does not check. Every
`match` on a trigger is exhaustive, so the compiler names each place a
new one must be handled.

What this refuses on purpose: a trigger or a source added by a file, a
setting or a tool at run time. Such a thing would have to be matched,
ordered, drawn and acted on by code the laws do not cover. A skill or a
tool can add *candidates* to a source that exists (a skill is one); it
cannot add a kind of word.

## The steps

Each is an issue. None needs Core. W1 and W2 touch the view only.

| Step | Issue | What | Accepted when | Goes with |
|---|---|---|---|---|
| W1 | [#1669](https://github.com/writfold-dev/writfold/issues/1669) | `words`: `spans`, `acts`, `listed`, `rank` with six classes; skills under `/` anywhere; marks from `acts` | as #1669 says (in #1682) | 91.7.3; no core, no proof run |
| W2 | [#1685](https://github.com/writfold-dev/writfold/issues/1685) | every list after a command takes its rows from `rank` and shows the matched letters | the six rows of the table above; each list's tests state the order; the commands' order for `/` alone is unchanged | a rider; view only |
| W3 | [#1686](https://github.com/writfold-dev/writfold/issues/1686) | `@` moves onto `words`; one edge module; `taken` and `shut` as ranges; `paths/rank.rs` deleted | no second tokenizer, matcher or list state is left (a test greps); the `@` tests pass unchanged but for decision 1; undo restores the ranges | after W1 |
| W4 | [#1687](https://github.com/writfold-dev/writfold/issues/1687) | the rule for Enter and the wait; `spec/HarnessList.tla` (planned), declared | the model in the gate with its mutants; a terminal test where a candidate arrives after the frame and Enter takes the row shown | with W3 |
| W5 | [#1688](https://github.com/writfold-dev/writfold/issues/1688) | the store and the matcher over bytes: lower case once, the set of letters, a key that goes on, slices; K1 to K6 in the gate, T1 to T3 said | the counts fail the gate when broken (each shown once by a planted mistake); the table of this RFC measured on the built binary | after W3 |
| W6 | [#1689](https://github.com/writfold-dev/writfold/issues/1689) | `crates/writfold-words` with `proofs/words`: the laws of this RFC over the shipped functions, the mutants, Kani over bytes | every law of the table holds of extracted code; no law of Core's run is added to | a proof run of its own; decision 5 |
| W7 | [#1690](https://github.com/writfold-dev/writfold/issues/1690) | the lists laid by `table::columns`, `window::follow`, `cut::keep`; frames at 60 to 160 columns in the checker | the frames of every list at five widths | after C4 of the layout kernel |

The laws go with a proof run (W6). Everything before it is ordinary code
with tests, written in the kernel's subset so that W6 moves it and does
not rewrite it. W6 is a proof project of its own, as `proofs/cells` is to
be, so Core's run is not lengthened.

## Decisions

Each has a default; the text above is written to the defaults.

1. **Files get Exact and Prefix when `@` moves (W3).** Today a file named
   `main.rs` and `domain.rs` are one class for `main.rs`, and the shorter
   path wins. Default: yes, all six classes for files.
2. **Letters outside ASCII.** Today every letter is folded by Unicode's
   lower case. The store keeps bytes, and a mark must point into the path
   as written, so a fold that changes the number of bytes cannot be kept.
   Default: fold where both forms have as many bytes; a handful of
   letters (the Kelvin sign, the dotted capital I) then match only as
   written.
3. **A pick on exactly the word's bytes wins over "not typed".** Default:
   yes.
4. **Enter's wait when the rows for the letters are not there: 200 ms.**
   Then nothing is taken and the list says it is still looking. Default:
   200 ms.
5. **A crate of its own, `crates/writfold-words` with `proofs/words`.**
   Default: yes, after W5, when the functions have stopped moving.
6. **The commands list takes a run in the name, after what begins with
   the letters.** `/plan` then lists `/show-plan`. Default: yes.

## Risks

- The move of `@` (W3) is the large step: `places`, `Held` and the pick
  across threads are replaced at once. The model and the unchanged tests
  are the guard.
- Six classes may rank worse than a score for some habits of typing
  (initials). The class for word beginnings is the answer held back.
- A wait of 200 ms on Enter is felt if a tree is very large and the scan
  slow. It happens only before the rows for the letters exist, and typing
  on never waits.
