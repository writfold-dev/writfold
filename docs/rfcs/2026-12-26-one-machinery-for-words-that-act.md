---
rfc: "2026-12-26-one-machinery-for-words-that-act"
title: "One machinery for words that act: `/` and `@` share one tokenizer, one matcher, one order, one list and one rule for Enter"
status: accepted
implementation: in-progress
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/1684"
milestone: "v0.6.0-dev.91.7.3"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One machinery for words that act

Accepted under the standing approval, for
[#1684](https://github.com/writfold-dev/writfold/issues/1684), after a
review whose four must-points and nine should-points are taken (see
[Decided](#decided)). Its first user is
[#1669](https://github.com/writfold-dev/writfold/issues/1669) (a skill
named with `/` anywhere in a prompt), built on the shape of this text in
[#1682](https://github.com/writfold-dev/writfold/pull/1682). The table of
owners ([RFC](2026-12-26-one-owner-per-concept.md)) holds this machinery
as its row `words-that-act`: nothing beside it decides whether a
candidate matches what is typed, or in which order rows stand.

## Summary

A word of the prompt that begins with `/` or `@` can act: it runs a
command, loads a skill, or brings in a file. Under such a word a list
filters while one types. Today each of these has its own code: two
tokenizers, six ways to match, three orders, two list states and two edge
modules. This RFC makes them one machinery with stated laws.

- **One tokenizer.** `spans` says which words of a draft begin with a
  trigger, in one pass, for both triggers. A folded paste is a byte like
  a blank to it: nothing inside a paste is a word. A pick the editor
  holds is one word whatever its bytes: a path with a blank stays whole.
- **One answer to "what acts".** `acts` gives the words that act when the
  draft is sent. The marks in the prompt, the effects at the send and the
  marks of the sent row are three readings of that one list over one set
  of facts, so a word is marked if and only if it acts. Esc closes a
  list and changes nothing that acts.
- **One matcher and one order.** Seven classes in this order: the letters
  are the name; the name begins with them; the name holds them as one
  run; the path begins with them; the path holds them as one run; the
  name holds them in order; the path does. Inside a class the shorter
  stands first, then the source's own order. With no letters the
  source's own order stands alone. The order is total and does not
  depend on the order of arrival.
- **One bound, and it is said.** A list keeps the best 200. The count row
  says how many match. A candidate that matches is lost only behind 200
  that stand before it.
- **Typing on only narrows.** A letter typed at a word's end never brings
  in a candidate that did not match before. The machinery uses this: a
  key that goes on reads only what matched the last letters.
- **Enter takes what was shown.** The row a key moved to, else the row
  the last frame for this word showed in focus. A focus once shown is
  held: a better row that arrives later goes in above it and does not
  move it. Typed ahead of the screen, Enter takes the first row of a
  source that has finished and waits for one that has not.
- **Enter sends only on purpose.** It sends when the word is named to its
  end or no list is open for it. A half-typed prompt is never sent
  because rows are late, and a decision box that arrives does not take
  an Enter meant for the list.
- **The set of triggers is closed.** `Trigger` is an enum of two. A third
  is a variant, three table rows and a source, at compile time. Nothing
  registers at run time.

The drafts in [the folder beside this text](2026-12-26-one-machinery-for-words-that-act/)
check alone: `Words.lean` (103 laws, 114 ground cases, 47 planted
mistakes, each refused at the law it names), the draft of the planned
model `HarnessList.tla` (ten invariants, ten mutants, fourteen probes)
and `match_draft.rs` (the matcher over bytes on 725,459 small cases, and
its timing on 100,000 paths). `sh check-words.sh lean|tlc|bytes` runs
them.

## What exists

Every place of the harness where what is typed selects among rows, at
`f0dbda90b`, and what #1682 (head `8306db543`) changes of it. Paths are
under `crates/writfold-harness-view/src` unless they begin with `apps/`.

| List | Where | Finds the word by | Matches by | Order | Bound | Letters shown |
|---|---|---|---|---|---|---|
| commands after `/` | `slash.rs:274-288` | the line begins with `/` (`Menu`, `commandlike`) | `starts_with` | the table's: what only shows something first | none | no |
| `/model NAME` | `models.rs:133` | the line's rest | `id.contains`, case kept | the provider's | none | no |
| `/resume WORDS` | `sessions.rs:55-71` | the line's rest | lower case, `contains` in the id or the first prompt | newest first | none | no |
| `/reports WORDS` | `drafts.rs:35-46` | the line's rest | lower case, `contains` in id, name or title | newest first | none | no |
| `/skills`, `/agents` | `declared.rs:87` | the line's rest | `id.contains`, case kept | by name | none | no |
| files after `@` | `paths.rs` (`word`), `paths/rank.rs` | the last `@` left of the cursor in the run between blanks | four groups: a run in the name, in the path, letters in order in the name, in the path | class, length, path | 200, count said | yes |
| the effort slider | `effort.rs:120` | the line's rest | `starts_with` on a stop's name | the stops' | none | no |
| going back (`esc` `esc`) | `apps/writfold-agent/src/present/rewind.rs` | no word | no filter | newest first | none | no |
| the agent picker | `picker.rs` | no word | no filter | the roster's | none | no |

With #1682: `words.rs` has `spans`, `acts`, `listed` and
`words/rank.rs` one matcher with six classes; `paths/rank.rs` is gone
and files are ranked by `words::rank` with their four groups kept; the
skills under a `/` anywhere in a prompt are a list of their own
(`words/listing.rs`), a run only, bound 200, the matched letters not
shown yet. `@` still finds its word by `paths::word` and holds its picks
in `editor/places.rs`.

The keys are read in three modules (`apps/writfold-agent/src/edge/at.rs`
for `@`, `edge/lists.rs` for the lists under a command, `edge/skills.rs`
for the skills). A pick of a file crosses two threads; a pick of a
command or a skill does not.

## The shape

One module, `words`, in `writfold-harness-view`. It reads no file, no
clock and no key. Its functions over bytes are written as the proved
kernels are (plain loops over `&[u8]`, whole numbers, no trait object),
so that they move into a proved crate without being rewritten (step W6).

| Type | What it is |
|---|---|
| `Trigger { Slash, At }` | the closed set of triggers |
| `Span { trigger, at, end }` | a word: its opener's byte and the byte after its last |
| `Draft { text, inert, folds, taken, prompt }` | a draft as this looks at it: its bytes; the ranges no key typed (pasted, yanked); the folded pastes; the picks the editor holds, each a range with what was picked; whether it is a prompt or a command's line |
| `Known` | what a word may name: the commands, the skills that can be loaded |
| `Acts { command, named, leads }` | what the draft does when sent |
| `Candidate { id, hay, name, order }` | a row a source offers: its identity, the bytes matched, where its name begins, its place in the source's order |
| `Source { Commands, Skills, Files, Models, Sessions, Reports, Agents }` | the closed set of sources: for each, whether it takes letters in order or a run only, whether the shorter stands first, and whether its candidates are there at once or arrive |
| `Query { trigger, at, letters, change }` | the word a list is for, as it stands: a letter typed or removed makes it another word to the list |
| `Rows { word, rows, all, complete }` | the answer for a word: the rows kept, how many match, whether the source has finished |
| `Frame { word, focus }` | what the loop last drew: for which word, and the row in focus |
| `list::List` | the list's state, by the row's identity (#847): the row a key moved to and, new with W4, the row its last frame showed for the word |

| Function | What it decides | Draft law |
|---|---|---|
| `spans(text, folds, taken)` | the words | apart, in the draft, the same wherever they stand; a pick is one word |
| `acts(draft, known)` | which words act | marked if and only if it acts |
| `listed(draft, cursor, closed)` | the word the list is for | the cursor is in it; not the word Esc closed, while it stands as it stood |
| `rank(candidates, letters, source)` | the rows and the count | matches, bound, order, narrowing |
| `marks(hay, letters, class)` | the bytes that matched | whole characters, in order, they spell the letters |
| `pick(text, span, row)` | the draft after a pick | the span and nothing else |
| `focus(word, moved, last, rows)` | the row a frame shows in focus; the rule `List::at` follows | held once shown |
| `enter(word, named, moved, painted, rows)` | take a row, send, wait, or nothing | what was shown; sends only on purpose |
| `spans::moved(range, edit)` | a range after an edit | as today (`apps/writfold-agent/src/editor/spans.rs`, under Kani) |

What is IO, and stays outside: the walk of the tree, reading the skills
and the sessions, loading a skill at the send, reading keys, painting.

**Which thread does what.** The input thread owns the draft and the list's
state for every source: which word, open or closed, the row moved to. It
matches a source of at most 1,024 candidates itself (500 names take 0.05
ms). A larger source is matched on the names thread, which holds the
store of candidates and answers with `Rows`. The loop draws. No thread
reads a folder or matches a tree while it holds a key.

There is one `enter` for both paths. A source matched on the input thread
is the case where the rows are always for the word as it stands and the
source has always finished; nothing else differs, and W4 tests the rule
on both.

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
name may also be the letters without it (`/review.` loads `review`, and
the mark is on `/review`).

**A pick is one word.** The editor holds a pick as a range with what was
picked, as it holds a fold. To the tokenizer every byte of that range
after the opener is a letter of the word, whatever it is: a picked
`@docs/my file (v2).md` is one word and is brought whole. The range is
the editor's for as long as no key edits inside it; an edit inside makes
its bytes what they are again, and a letter typed straight after it makes
a longer word that is no pick.

### What acts

A word acts when one of these holds.

1. A pick stands on exactly its bytes. It names what was picked.
2. Every byte of it was typed, what follows ends a word, and its letters
   name something (`Known`).

A pick wins over "not typed": a path taken from the list and killed and
put back with Ctrl+Y is still that pick, as long as the range is exactly
the word. Anything else that was pasted or yanked is text.

**Esc changes nothing that acts.** It closes the list for the word as it
stands. `/rev`, Esc, `iew` is `/review`, marked and acting. The list
opens again when the word is changed, and is forgotten when the cursor
leaves the word. `acts` does not read whether a list is closed: it is
not among its facts.

The list has a looser rule than the send: `listed` opens for a word under
the cursor that is not wholly untyped, also before it ends as a word. It
opens on an edit inside the word, not when the cursor walks in. A list
that has no room to be drawn is not open.

### Matching and the order

`rank` asks of each candidate its class for the letters, or that it does
not match.

| Class | The letters |
|---|---|
| Exact | are the name (the path's last part) |
| Prefix | begin the name |
| NameRun | stand in the name as one run |
| PathPrefix | begin the path |
| PathRun | stand in the path as one run |
| NameOrder | stand in the name in order |
| PathOrder | stand in the path in order |

(The drafts write Prefix as `first` and PathPrefix as `pathFirst`:
`prefix` is a word of Lean's.)

PathPrefix is why `@crates/a` lists what is under `crates/a` before
`vendor/crates/a`, though that path may be the shorter. It stands after
the classes of the name: a name that holds the letters says more than a
folder that begins with them.

A source says how it takes letters. Files take them in order. Skills,
commands and the lists after a command take a run only: with a skill
`tidy-map`, the words `see /tmp` must not name it. The key of a row is
`(class, length, order)`: the shorter path first, then the candidate's
place in the source's own order. The commands say that length does not
count, so in every class they stand as their table has them: what only
shows something first. **With no letters the length counts for no
source:** `/` alone and `@` alone list in the source's own order.

The place is a number given with the candidate, not its position of
arrival: for files the shorter path first and then by path (so `@` alone
lists as it does today), for sessions and reports the newest first, for
skills by name. Two candidates of one source never have one key.

Letters are compared whatever the case of ASCII letters. A letter outside
ASCII matches in the other case where both forms have as many bytes
(decision 2). The store keeps each candidate's bytes in lower case, made
once when the candidate arrives; a key folds only the letters typed.

### The focus, and Enter

The list is the input thread's; the rows of a large source arrive from
the names thread; the frame is the loop's. Two pure functions decide.
The state stays `list::List`'s, and its keys with it: `focus` is the
rule its `at` follows, stated here because Enter rests on it.

**The focus a frame shows** is the row a key moved to, while it is among
the rows; else the row the last frame for this word showed, while it is
among the rows; else the first row. So a focus once shown moves only by
a key. A better row that arrives later goes in above it. A letter typed
or removed makes another word, and its focus starts at the first row; a
row moved to is forgotten with the word.

**Enter** is decided from five things: the word as it stands, what it
names already, the row a key moved to, the last frame when the key was
pressed, and the rows.

1. With no rows for the word as it stands, it waits. No key is read
   until they come or 200 ms pass (decision 4). After that it does
   nothing but say that the list is still looking.
2. It is for the row a key moved to, while that is among the rows.
3. Else, where the last frame was drawn for this word, it is for the row
   that frame showed in focus. When the frame showed none, or that row
   is gone, it does nothing: a list that is drawn and shows nothing to
   take is not sent past.
4. Else it was typed ahead of the screen. A source that has finished
   gives its first row: the same keys take the same row, however fast
   they came. A source that has not finished is waited for as in 1: its
   first row so far depends on the walk.
5. The row Enter is for is taken, unless the word names it already. Then
   the word is named to its end, and Enter sends.
6. With no row for the word and a source that has finished, no list is
   open, and Enter sends. With no row and a source that has not
   finished, it waits as in 1.

So Enter sends if and only if the word is named to its end or no list is
open for it. "The same keys take the same row" is a law over what was
shown: after a frame, the row it showed; before any frame, the first row
of a finished source.

**A decision box** in front never takes a key meant for the list. Who
gets a key is decided by `keyboard::Keyboard::press` of the view
(`crates/writfold-harness-view/src/keyboard.rs`, built for
v0.6.0-dev.91.7.2). That function owns the rule and its figures, and
this text does not state them again. What the list needs of it is one
thing: while a list is open or the prompt holds a draft, no key reaches
a box but after ctrl+g. So an Enter under an open list is the list's by
the rule above, however long the pause before it.

Esc closes the list for the word until the word is changed or left; rows
that arrive do not open it again. A turn that ends changes nothing of
the list.

## The laws

`Words.lean` is core Lean, 1,999 lines. Each law below is a theorem
there; each planted mistake of `words_mutants.py` changes one definition
and must be refused at the law named and at a ground case.

| What can be said | Laws | Planted mistakes |
|---|---|---|
| The words never overlap and lie in the draft. | `spans_apart`, `spans_within` | a word that runs into the next |
| A blank or a folded paste is in no word, begins none, and a word may begin after it. | `sep_in_no_word`, `sep_no_begin`, `sep_no_letter`, `sep_frees` | a fold inside a word; a blank inside a word; no word after a fold; a fold that opens a word |
| The words are the same wherever they stand: across a blank or a fold, the words of the whole are the words of the left part, then those of the right part moved by its place. So an edit right of it leaves the words to its left, and an edit left of it moves the words to its right by the change of length. | `spans_split`, `edit_right_keeps_left`, `edit_left_moves_right`, `scan_shift` | a scan that counts from the draft's start |
| A pick is one word, whatever its bytes. | `pick_is_one_word`, `held_goes_on` | a blank ends a pick |
| A word is marked if and only if it acts, and the marks and the effects are one list. | `marked_iff_acts`, `effects_beside_marks` | marks of another list |
| A word with a byte no key typed acts only by a pick on exactly its bytes. Nothing inside a paste acts. | `inert_acts_only_by_pick`, `touches_shares_a_byte`, `taken_is_exact` | a pasted word acts; a paste beside a word counts; a pick names its neighbour |
| A word that does not end as a word acts only by a pick. | `unended_acts_only_by_pick` | a word inside a word acts |
| The word Esc closed lists nothing while it stands as it stood, and lists again when it is changed. Esc is not among the facts of what acts. | `shut_never_lists`, `changed_word_lists_again`; `act` by its type | a closed word lists; a closed word stays closed when typed on |
| A word names what was picked, or what its letters name, and nothing else. | `acts_as_named` | (the mistakes of the three rows above) |
| The list is for a word that holds the cursor after its opener. | `listed_holds_cursor` | a list before the word |
| A pick replaces the word's bytes and nothing else: the bytes before and after stand, and the length changes by the difference. | `pick_keeps_before`, `pick_keeps_after`, `pick_length` | a pick eats the next byte; a pick keeps the opener |
| Typing on only narrows: what matches longer letters matched the shorter. | `narrowing`, `hits_narrow`, `typing_on_only_narrows` | no list under two letters; a run counted from its second letter |
| The cheap look never refuses a match. | `quick_no_is_no`, `quick_iff` | the look wants the letters in front; the look counts the letters |
| Exact means the name is the letters; PathPrefix means the path begins with them and stands before a run inside it; a source that takes a run only has no class of letters in order. | `exact_iff`, `at_the_start_means_it`, `at_the_start_before_inside`, `runs_have_no_order_class`, `hits_iff` | a beginning counts as the name; anywhere counts as the start; inside before the start; letters in order name a skill |
| The order is total, the same for the same input, an exact name first, then a beginning, then the rest; in a class the shorter, then the source's order; a source that keeps its own order keeps it; with no letters every source does. | `le_total`, `le_trans`, `le_antisymm`, `exact_then_first`, `shorter_then_source_order`, `own_order_alone`, `no_letters_own_order`, `no_letters_one_class`, `key_tells_apart` | a beginning before the name; equal keys with no order; the longer path first; ties by arrival; the shorter command first; the shorter first with no letters |
| Every row shown matches; there are at most as many as the bound; when no more match than the bound none is lost; one that is lost stands behind every row shown; the count is of all that match. | `shown_matches`, `shown_length`, `nothing_lost_within_bound`, `lost_only_behind` | rows that do not match; no bound; rows as they came; the count is of the rows |
| The rows do not depend on the order of arrival. | `shown_whatever_the_arrival` | (ties by arrival) |
| The focus is a row of the rows; once shown it is held while its row is there; a key moves it; a word that was changed starts at the first row. | `focus_in_rows`, `focus_held`, `focus_follows_a_move`, `focus_starts_first` | the focus follows the first row; an old frame counts |
| Enter takes a row only from the rows for the word as it stands, and never the row the word names already. | `enter_takes_from_rows`, `pickOr_take`, `unmoved_take` | rows for another word; a row that is gone; a named row is taken again |
| Enter is for the row moved to; else for the row the frame showed, whatever rows came after; what the next frame draws in focus is what Enter is for. | `enter_is_the_row_moved_to`, `enter_is_the_focus_shown`, `late_rows_change_nothing`, `enter_is_the_focus_drawn`, `movedTo_mem` | Enter takes the first row; a move forgotten; a move to a row that is gone |
| Enter sends only when the word names the very row in focus, the one Enter is for, or its source has finished with no row. A half-typed prompt is never sent because rows are late. A list that is drawn and shows nothing to take is not sent past. | `enter_sends_only_when`, `half_typed_is_never_sent`, `shown_none_stays`, `ahead_send`, `unmoved_send` | sent while the source looks; sent typed ahead while the source looks; Enter past a list that showed none |
| With no rows for the word Enter waits; typed ahead it takes the first row of a finished source and waits for an unfinished one. | `enter_waits_for_rows`, `enter_waits_for_its_rows`, `typed_ahead_takes_first`, `typed_ahead_waits_unfinished` | typed ahead takes the first so far |

Checked here with Lean 4.35: no error, no warning; 103 theorems, 114
ground cases; 47 mutants, each refused where named. The theorems rest on
`propext`, `Quot.sound` and for 14 of them `Classical.choice`; none on
`sorryAx`.

**What the laws do not say.**

- They are over the kinds of bytes and over letters as numbers. That the
  shipped functions over bytes agree with them is the proved crate's work
  (W6, by extraction as Core's are). Until then it is `match_draft.rs`
  and the wiring tests.
- "Marked if and only if it acts" is one function over one set of facts.
  It is not the screen against the send: what a word may name (`Known`)
  can change between the last frame and Enter, as when a skill is
  removed. The send computes `acts` again, and the sent row shows what it
  computed.
- The law's mark is the whole word. The shipped mark leaves out a closing
  `.` or `:` that is not part of the name. That is where the mark is
  drawn, not whether.
- Narrowing is for a letter typed at the word's end. A letter typed in
  the middle or removed is another word, matched afresh.
- The words carry no state: they are a function of the text and the two
  kinds of range, and the split law says an edit elsewhere does not move
  them wrongly. The ranges that do carry state (`inert`, `folds`,
  `taken`) move by `spans::moved`, whose laws are where they are today
  (whole numbers under Kani); they come into the crate with W6. A kill
  and a yank keep the ranges with the bytes; there is no undo, and one
  that comes later must keep them too.
- The order of the rows that remain may change when a letter is typed
  (a candidate's class changes). Only the set is promised to narrow.
- "The first row" is the first that can be picked, as `List::at` has
  it; the laws do not speak of rows that cannot.
- The focus is held while its row is among the rows kept. A row can fall
  out of the best 200 when 200 better ones arrive; the focus then starts
  at the first row.

## Things that interleave

`spec/HarnessList.tla` is planned (step W4). Its draft,
[`HarnessList.tla`](2026-12-26-one-machinery-for-words-that-act/HarnessList.tla),
has one word, the input thread with its keys (a letter typed or removed,
a move, Esc, Enter), the names thread that finds three candidates one at
a time in any order and publishes rows for the word it last heard of and
whether it has found all, the loop that paints at any moment, a turn
that ends at any moment, and a decision box that arrives at any moment,
with its quiet second, ctrl+g, and a word that can be removed whole.
A smaller number is a better row, so a candidate found late can come to
stand first.

| Invariant | Says | Its mutant |
|---|---|---|
| `TakenMatches` | Enter takes only what matches the word as it stands | rows for another word will do |
| `TakenWasSeen` | it takes the row moved to, or the row the frame for this word showed when the key was pressed; with no such frame, the best of all that match, whatever had arrived | Enter takes the first of the newest rows; the focus is a row's number |
| `FocusHeld` | a focus shown for this word moves only by a key, while its row is there | a frame's focus is the first row unless a key moved |
| `SentOnlyWhenRight` | Enter sends only a word named to its end, or with no list open | no row yet is no list |
| `TakenWhileOpen` | a pick is applied only to an open list | a turn's end closes the list |
| `ShutStaysShut` | a list Esc closed stays closed until the word is changed | rows that arrive open it |
| `QuietWhileWaiting` | no key is read while a pick waits | keys are read |
| `BoxSeenFirst` | with a list open no key reaches the box but after ctrl+g | a box takes the keyboard by its quiet second alone |
| `BoxLeavesADraft` | with a draft in the prompt no key reaches the box but after ctrl+g | a box takes the keyboard over a draft when no list is open |
| `RowsMatch` | the rows published match a word that was typed | (none) |

TLC 2.19: the design holds over 13,633,984 states; each of ten mutants
violates the invariant named; fourteen probes are reached, among them a
candidate found after the frame that stands first while the focus stays,
Enter that still takes the row shown, a word sent because it is named to
its end, a list that opens again when its word is changed, and Enter
that takes a row of the list while a box stands in front, a box that
takes the keyboard by itself over an empty prompt, and one answered
over an open list after ctrl+g. The two invariants of the box state
what the list needs; the rule itself is `Keyboard::press`'s, and its
own tests hold it.
Not modelled: several words, the cursor leaving the word, the bound of
200, the draft's text, what the box decides, the keyboard given back,
and a prompt that held something and is empty again (there `Keyboard`
is stricter than the model).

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
- Exact, Prefix and PathPrefix are what the characters say; a run-only
  source has no class of letters in order.
- Every mark begins and ends on a character, the marks are in order and
  apart, and what they hold is the letters typed.
- A longer needle that holds means the shorter held.
- The cheap look never refuses a match.

Why bytes are enough: in UTF-8 no character's bytes are a part of
another's, and a first byte is never a later byte. A needle of whole
characters found byte for byte in a hay of whole characters therefore
lies on character borders. The check is the evidence for the draft; for
the shipped function it is a Kani harness over all byte strings of a
bound (W6). `cargo-kani` was not at hand for this RFC, so that is an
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

**No two rows in view look the same.** A cut at the left can leave two
deep paths with one label (two `main.rs` at 60 columns). Where that
happens each of the two shows, beside its name, the first part of the
path in which it differs from the other, with the cut's sign on both
sides of it. This is a test of W7 at 60 columns and not a law: the
kernel's cut has one end, and a cut with two is its own design.

| Width | Label | Middle (what it does, the title) | Right (the count, the state) |
|---|---|---|---|
| 60 | grows; a path is cut at the left | dropped when under 16 cells are left | stays |
| 80 to 120 | as wide as the widest row in view, at most half | the rest, cut at the right | stays |
| 160 | at most half | at most 72 cells | stays |

The count row (`37 of 4,120 match`) and the row for a source that has not
finished (`looking, 12,400 files so far`) are rows of the list and stand
at every width. A list's header names Esc as what it is: `esc closes`.
The frame checker of C2 (#1399) gets each list at 60, 80, 100, 120 and
160 columns.

## Speed

Speed is a law of its own, in two kinds as the KB's is (#1373): counts
that the gate refuses, and times that it says.

| | Budget | Measured |
|---|---|---|
| K1 | a key that goes on from the last letters reads no candidate that did not hold them | holds; the draft fails otherwise |
| K2 | a key asks for no memory once the buffers have the source's size: nothing per candidate, nothing per key | 0 allocations on every key |
| K3 | a candidate that lacks a typed letter is passed over on eight bytes, unread | `zzq`: 0 of 100,000 read |
| K4 | a candidate's bytes are read at most five times a key | by construction (the questions of `class`) |
| K5 | the names thread matches in slices of 8,192 candidates and looks for newer letters between them | not built |
| K6 | the input thread matches at most 1,024 candidates a key; rows are published at most once a frame | not built |
| T1 | a key on 100,000 paths: median under 16 ms, one frame | 0.03 to 5.4 ms every path; 0.00 to 5.2 ms typed on |
| T2 | a key on 500 names: under 1 ms | 0.02 ms the slowest |
| T3 | taking in 100,000 paths (lower case, name's place, set of letters): under 50 ms | 8.0 ms |

Measured with `sh check-words.sh bytes` on one machine with four cores
given and others busy, best of five, on 100,000 made paths of 3,981,308
bytes. Some rows:

| Letters | Match | Today (`paths/rank.rs`), ms | Draft, every path, ms | Draft, typed on, ms | Read |
|---|---|---|---|---|---|
| `s` | 80,582 | 6.04 | 3.07 | 3.10 | 80,582 |
| `sr` | 46,082 | 7.16 | 5.39 | 5.24 | 65,031 |
| `src` | 16,791 | 4.67 | 3.45 | 2.76 | 34,025 |
| `srcma` | 3,520 | 3.88 | 2.23 | 0.85 | 7,795 |
| `srcmain` | 364 | 3.60 | 1.61 | 0.06 | 710 |
| `kb` | 36,920 | 6.19 | 4.56 | 4.56 | 52,718 |
| `viewtest.rs` | 11 | 3.94 | 1.80 | 0.00 | 11 |
| `zzq` | 0 | 3.04 | 0.03 | 0.00 | 0 |

Today's function costs the same at every letter, because it reads every
path again. The draft's cost falls with what is left. Its first two
letters are no faster than today's: there most paths match and must be
read. The made tree has no `z` and no `q`; a real tree has, and there
the last row is less flattering. `PATHS=file` runs the same on a list of
real paths.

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
tagged by what they answer (opencode's generation): here `Rows.word`
with its count of changes, and `TakenMatches`. Bytes stored once in
lower case (nucleo's ASCII path).

**Not taken.** A score that adds bonuses. It ranks `fb` to `foo_bar`
well, and nobody can say from the screen why a row is first. Seven
classes can be said in one line each and proved to be a total order; a
score of that kind needs an optimal alignment (O(nm), a matrix a
candidate) to be the same every time. A class "the letters begin words
of the name" could stand between NameRun and PathPrefix later; it is one
more row of the table and not proposed now. Recency as a factor of the
score: an order that moves with use is not the same for the same input.
Where newest first is the point (sessions, reports) it is the source's
order, and that is in the key.

**What is better here, and why.**

- The first row can be predicted: the name typed whole stands first, as a
  law. With an additive score it usually does.
- Nothing is lost unsaid. Every candidate is matched and the bound of 200
  is applied after the order, with the count shown. A bound on the walk
  (100 from `fd`) can drop the best row before it is scored.
- Enter takes what was seen. A selection held as a number takes whatever
  row stands under that number when results change; here the focus is the
  row, it is held once shown, and the model has the case.
- Marks and effects are one function, so a word cannot look as if it acts
  and then not act, or the reverse, over the same facts.
- No process is started and no file is read for a key.
- The order does not depend on arrival or on a heap's ties.

It can be so because the tokenizer, the editor's ranges, the store, the
list and the painter are parts of one program that can state a law across
their borders. A plugin cannot promise what the frame showed.

## What it replaces

| Today | Becomes | Step |
|---|---|---|
| `named.rs` as first written for #1669 | `words.rs` (done in #1682) | W1 |
| `paths/rank.rs` (`Class`, `matching`, `marks`, `KEPT`) | `words::rank` with source `Files`; the file is deleted (done in #1682, with files' four groups kept) | W1 |
| a folded paste as a special case of each reader | a kind of byte in `spans` (done in #1682) | W1 |
| the sent row's marks | `acts` over the sent text with its ranges (done in #1682 for `/`) | W1 |
| `slash.rs:274-288` (commands by `starts_with`) | `rank` with source `Commands`: a run only, the table's order in every class. `/plan` then also finds `/show-plan`, after what begins with it | W2 |
| `models.rs:133` | `rank` with `Models`: any case, a beginning before a run | W2 |
| `sessions.rs:55-71` | `rank` with `Sessions` over the id and the first prompt, newest first in a class | W2 |
| `drafts.rs:35-46` | `rank` with `Reports` over id, name and title | W2 |
| `declared.rs:87` | `rank` with `Skills` and `Agents` | W2 |
| `slash::Menu` (its focus and keys) | stays: it is `list::List` already. Its rows come from `rank` | W2 |
| `paths::word` (the `@` word) | `words::spans` and `listed`, trigger `At` | W3 |
| files' four groups | all seven classes | W3 |
| `paths::Picked` and `editor/places.rs` (`take`, `typed`, `mark`, `close`, `closed`) | `Draft.taken`, a kind of byte to `spans`; the closed word as the list's state | W3 |
| `edge/at.rs` and `edge/skills.rs` | one `edge/words.rs`: the keys of the list under a word, for both triggers | W3 |
| a word Esc closed that neither lists nor acts (#1682 as first built) | Esc closes the list and changes nothing that acts | W1, in #1682 |
| `edge/at.rs` `Held`, `Said::Take`, `take_answer`; the focus as the first row unless moved | `words::enter` and `words::focus` over `Rows` and the last frame | W4 |
| `List::at`: the row moved to, else the first | `focus`: the row moved to, else the row last shown for the word, else the first | W4 |
| a box that takes the next key | `keyboard::Keyboard::press` says who gets a key (v0.6.0-dev.91.7.2, not a step of this RFC); the list relies on it | owned elsewhere |
| `effort.rs:120` | stays. A slider has stops, not rows that filter: what is typed moves the handle to a stop and removes none | not moved |
| going back (`present/rewind.rs`) | stays. Nothing is typed into it | not moved |
| the agent picker (`picker.rs`) | stays. Nothing is typed into it; its focus is by identity already | not moved |

A candidate with several fields (a session's id and its first prompt) is
matched on each and takes its best class; the label shows the marks of
the field that gave it.

**The arithmetic of ranges** (`apps/writfold-agent/src/editor/spans.rs`:
`moved`, `widen`, `settle`, `folds`) goes into `writfold-words` with W6
as one module, with its theorems in `proofs/words`. The ranges are the
draft's, and `Draft` is this machinery's. So part 2 of
[#1471](https://github.com/writfold-dev/writfold/issues/1471), which
would have moved it into the layout kernel if that kernel's stop rule
allowed, closes into #1689; part 1 of #1471 (a paste's word laid by
`row::place` and `cut::keep`) stays where it is.

## Later triggers, and no plugins

`Trigger` and `Source` are enums. A third trigger is:

1. a variant;
2. its row in three tables: after which bytes it may begin, which bytes
   are its letters, which bytes end it;
3. a source, with its mode and its order;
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
| W1 | [#1669](https://github.com/writfold-dev/writfold/issues/1669) | `words`: `spans`, `acts`, `listed`, `rank` with six classes; skills under `/` anywhere; marks from `acts`; Esc closes a list only | as #1669 says (in #1682) | v0.6.0-dev.91.7.3; no core, no proof run |
| W2 | [#1685](https://github.com/writfold-dev/writfold/issues/1685) | every list after a command takes its rows from `rank` and shows the matched letters; the row `words-that-act` enters `owners.toml` | the rows of the table above; each list's tests state the order; with no letters every list stands in its source's order | v0.6.0-dev.91.7.3, a rider beside W1; view only |
| W3 | [#1686](https://github.com/writfold-dev/writfold/issues/1686) | `@` moves onto `words`: its word from `spans`, a pick as one word, one edge module, all seven classes for files | no second tokenizer, matcher or list state is left (a test greps); the `@` tests pass unchanged but for decisions 1 and 10; a picked path with a blank is brought whole | after W1 |
| W4 | [#1687](https://github.com/writfold-dev/writfold/issues/1687) | `focus` and `enter`, the wait; `spec/HarnessList.tla` (planned), declared | the model in the gate with its mutants; terminal tests: a candidate arrives after the frame and Enter takes the row shown; a box stands in front of an open list and Enter takes the row | with W3 |
| W5 | [#1688](https://github.com/writfold-dev/writfold/issues/1688) | the store and the matcher over bytes: lower case once, the set of letters, a key that goes on, slices; K1 to K6 in the gate, T1 to T3 said | the counts fail the gate when broken (each shown once by a planted mistake); the table of this RFC measured on the built binary | after W3 |
| W6 | [#1689](https://github.com/writfold-dev/writfold/issues/1689) | `crates/writfold-words` with `proofs/words`: the laws of this RFC over the shipped functions, the mutants, Kani over bytes, the arithmetic of ranges | every law of the table holds of extracted code; no law of Core's run is added to; no behaviour changes | a proof run of its own |
| W7 | [#1690](https://github.com/writfold-dev/writfold/issues/1690) | the lists laid by `table::columns`, `window::follow`, `cut::keep`; frames at 60 to 160 columns in the checker | the frames of every list at five widths; no two rows in view look the same | after C4 of the layout kernel |

Ahead of W3 and W4,
[#1703](https://github.com/writfold-dev/writfold/issues/1703)
(v0.6.0-dev.91.7.4) takes two of their rules into today's `@` code: the
focus once shown is held, and Enter does not send while a walk runs and
no row is there. A run of the released binary showed why: a row that
arrives late takes the focus, and Enter during the first walk of a tree
sends the prompt as it stands.

The laws go with a proof run (W6). Everything before it is ordinary code
with tests, written in the kernel's subset so that W6 moves it and does
not rewrite it. W6 is a proof project of its own, as `proofs/cells` is to
be, so Core's run is not lengthened.

## Decided

Under the standing approval, on 2026-12-26. One to six were proposed with
the draft; seven to eleven came with the review.

1. **Files get every class when `@` moves (W3).** Today a file named
   `main.rs` and `domain.rs` are one group for `main.rs`, and the shorter
   path wins.
2. **Letters outside ASCII** fold where both forms have as many bytes.
   Today every letter is folded by Unicode's lower case. The store keeps
   bytes, and a mark must point into the path as written, so a fold that
   changes the number of bytes cannot be kept. A handful of letters (the
   Kelvin sign, the dotted capital I) then match only as written.
3. **A pick on exactly the word's bytes wins over "not typed".**
4. **Enter's wait when the rows for the word are not there: 200 ms.**
   Then nothing is taken, nothing is sent, and the list says it is still
   looking.
5. **A crate of its own, `crates/writfold-words` with `proofs/words`,**
   after W5, when the functions have stopped moving. The arithmetic of
   ranges goes with it (#1471 part 2 closes into #1689).
6. **The commands list takes a run in the name, after what begins with
   the letters.** `/plan` then lists `/show-plan`.
7. **A pick is one word whatever its bytes,** until it is edited inside.
8. **Enter sends if and only if the word is named to its end or no list
   is open.** With a source that has not finished and no row, it neither
   sends nor picks.
9. **A focus once shown is held.** A letter typed or removed starts it
   anew at the first row. "The same keys take the same row" is said of
   what was shown.
10. **A seventh class, PathPrefix,** between NameRun and PathRun. With no
    letters every list stands in its source's own order.
11. **Esc closes the list for the word until it is changed or left, and
    changes nothing that acts.** #1682 follows this.

Not decided here: when a decision box takes the keyboard. That is
`keyboard::Keyboard::press`'s rule, and this RFC only relies on it.

Dropped from the draft: `floor`, by which a source counted the better
classes as one. It served files' four groups, which end with decision 1;
until W3, #1682's own range of classes does it.

## Risks

- The move of `@` (W3) is the large step: `places`, `Held` and the pick
  across threads are replaced at once. The model and the unchanged tests
  are the guard.
- The two ways rows are made (on the input thread for a small source, on
  the names thread for a large one) are where the rule for Enter could
  come to differ. There is one `enter`, and W4 tests both.
- Seven classes may rank worse than a score for some habits of typing
  (initials). The class for word beginnings is the answer held back.
- A wait of 200 ms on Enter is felt if a tree is very large and the scan
  slow. It happens only before the rows for the word exist, and typing
  on never waits.
- A word that names a skill cannot be typed as text: Esc no longer makes
  it text. It can be pasted. A way to quote it is not proposed.
