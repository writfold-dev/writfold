---
rfc: "2026-12-27-reading-a-long-session"
title: "Reading a long session: search in the pager, shift+enter, a message of several lines, links; and what is not taken"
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

# RFC: Reading a long session

A draft, for [#1792](https://github.com/writfold-dev/writfold/issues/1792),
beside [one owner of the screen](2026-12-27-one-owner-of-the-screen.md)
and [a place in the transcript](2026-12-27-a-place-in-the-transcript.md).
An outside read of the terminal interface asked for seven things in look
and use. Each was checked against what exists, against the tracker, and
against the [design language](../design/language.md). Four are taken,
two are not, one exists.

## Summary

| | Asked for | Verdict | Used | Issue |
|---|---|---|---|---|
| 1 | `shift+enter` for a new line | taken, where the terminal can tell it from Enter | every prompt of more than one line | #1803 |
| 2 | Search in the transcript and the pager | taken, in the pager, and `/find` from the prompt | several times in a long session | #1802 |
| 3 | A message to a child with more than one line | taken | each time a child is corrected | #1804 |
| 4 | Links on citations | taken last, for paths the host resolved only | now and then | #1805 |
| 5 | A call's output opened in place | not taken: it is against the language, and inline cannot do it | | |
| 6 | Context rows and the enclosing item in a diff | not taken by default: the owner's call | | |
| 7 | A line that always shows the plan or the goal | exists | | |

None of the seven was asked for in the tracker before. What field use
did ask for goes the other way from 5: a command that folds, a head that
is a head (#1307, #1310), a status line that says less (#1380).

## Motivation

**1.** A new line is `alt+enter` or `ctrl+j`. In a terminal that is not
asked for more, `shift+enter` sends the same byte as Enter, so the habit
of most chat programs sends a half-written prompt.

**2.** Full screen is the default, and there the session owns the
scrolling: the terminal's own search sees only the 50 rows on the
screen. Inline keeps the terminal's search for what has scrolled out,
and has none for the pager.

**3.** A message to a running child is one line by rule: Enter sends,
and a new line is refused there. A correction with a path, an error and
a sentence does not fit one line well.

**4.** A path in a call's head is text. A terminal with links could open
it.

## Behaviour

### 1. `shift+enter`

At start the session asks the terminal whether it tells keys apart (the
keyboard protocol's query). Where it answers, the session asks for keys
to be told apart and gives that back on every exit path. `shift+enter`
is then a new line; `alt+enter` and `ctrl+j` stay. Where it does not
answer, nothing changes. The query is sent together with one that every
terminal answers, and the answers are read in that order: so a late
answer over a slow link is never taken for keys, and a terminal that
does not know the first is known by the second. While the terminal is
lent to an editor the request is given back, and made again after. The
hint names `shift+enter` only where it works:

```text
80 columns, a terminal that answers
❯ the test fails on a torn file;
  look at index::rebuild first
  enter send · shift+enter a new line                       context 74% left

80 columns, one that does not
❯ the test fails on a torn file;
  look at index::rebuild first
  enter send · alt+enter a new line                         context 74% left
```

### 2. Search

`/` in the pager takes a text on the pager's last row. Enter goes to the
next match and keeps the place; `n` and `N` go on and back; Esc gives
the row back. From the prompt, `/find TEXT` opens the pager at the first
match (`ctrl+f` is taken: it moves the cursor in the prompt). The search
is over the blocks' text, so a match that a wrap cuts is found, and a
match is a [place](2026-12-27-a-place-in-the-transcript.md), so a resize
keeps it. No patterns. A capital in the text makes the search exact in
case. The match has the selection's tone; colour is not the only sign,
because the row names the count.

```text
80 columns
● Run(cargo test -p writfold-kb)
  ⎿  test index::rebuild_keeps_rows ... ok
     test index::rebuild_fails_on_a_torn_file ... FAILED
     exit 101 · 2 passed, 1 failed · #41
                                                                    
/rebuild_fails                                       2 of 5 · n next · esc

120 columns
● Run(cargo test -p writfold-kb)
  ⎿  test index::rebuild_keeps_rows ... ok
     test index::rebuild_fails_on_a_torn_file ... FAILED
     exit 101 · 2 passed, 1 failed · #41

/rebuild_fails                                                          2 of 5 · n next · N back · enter keep · esc

nothing found
/rebuild_fials                                                    not found · esc
```

The pager also opens at the window's place and no longer always at the
end, once places exist: a person who scrolled up and presses `ctrl+o`
is where they were.

### 3. A message of several lines

The message is written with the prompt's editor and its keys. The
addressee stands as today. Enter sends; Esc gives the prompt back with
its draft.

```text
80 columns
❯ tester ✉ the fixture moved to tests/data/torn.idx;
           run only index::rebuild and say what it prints
  enter send · alt+enter a new line · esc keep

120 columns
❯ tester ✉ the fixture moved to tests/data/torn.idx;
           run only index::rebuild and say what it prints
  enter send · alt+enter a new line · esc keep                                                  context 74% left
```

### 4. Links

Where the terminal is known to have links, a path that the host itself
resolved (a call's subject, a receipt's source, a citation it checked)
is written as a link. Nothing from a model's words becomes a link: a
link's target is not shown, so it is not the model's to choose (#1315).
A row looks as it does today; a copy takes the text alone. A row that
the painter cuts inside a link closes the link at the cut.

## What is not taken

**5. A call's output opened in place.** The language says a running call
shows its last four rows and a folded head says how many rows it hides,
"so a block's height does not move while it runs", and that the pager
shows everything whole. Opening in place moves every row under the
block. Inline it cannot be done at all for a block that has left the
live region: those rows are the terminal's. What is taken from the wish:
the pager opens where the window is (above), so the whole call is one
key away and one key back.

**6. Context in a diff.** The language says an edit shows whole rows on
red and green fills "and only the rows that changed", with line numbers.
The read wants rows of context and the enclosing function's name, as a
code review has. Against: the enclosing item needs a parser for each
language; context makes every edit three to seven rows taller, and edits
are the most frequent block of a working session. For: the box in which
an edit is approved is where a person decides, and there context helps.
Default: no change. If the owner wants it, the smallest form is three
dim rows of context in the pager and in the box, none in the transcript,
and no enclosing item.

**7. The plan or the goal, always in sight.** The status line's right
column says what is left of the plan (#1380), and the goal's row is
decided in [the plan on a screen](2026-12-26-the-plan-on-a-screen.md).
Nothing to add.

## Proof obligations

None of these is decision logic of the product. Tested:

- 1: two terminal tests (a terminal that answers, one that does not) and
  the test of exits.
- 2: a match is a place; its laws are those of
  [`Place.lean`](2026-12-27-a-place-in-the-transcript/Place.lean)
  (`locate_sums`, `place_survives_the_width`). A property test: every
  occurrence in the text is found once, at every width.
- 4: a test that a model's text which looks like a link writes no link,
  and one that a row cut inside a link leaves no link open.

## Compatibility and reversibility

New keys in the pager (`/`, `n`, `N`), a new word `/find`, and
`shift+enter` where the terminal has it: each is added to the keys table
of the language and to `/help`. Nothing that works today changes. Each
can be taken back alone.

## Alternatives

- **Search in the transcript without the pager.** `/` starts a command
  in the prompt, and a search row would be a fourth thing under the
  prompt. The pager is where reading is done.
- **Patterns in the search.** A dependency or a matcher of our own, for
  a need nobody has stated.
- **Ask every terminal for the keyboard protocol and trust the answer
  later.** The answer is read at start with the wait that exists; a
  terminal that answers late gets the old keys.

## Evidence and tests

| | Budget | Step |
|---|---|---|
| The first match in 5,000 blocks (about 2 MB) | 20 ms, no allocation for each block | #1802 |
| Bytes written at start for the query | 4, once | #1803 |
| A frame of the prompt with a message of 3 lines | no more allocations than a prompt of 3 lines | #1804 |
| A row with a link | 20 bytes more than the row, and only where links are on | #1805 |

## Rollout

| Step | What | When |
|---|---|---|
| 1 | `shift+enter` (#1803) | any release; alone |
| 2 | A message of several lines (#1804) | any release; easier after the one owner, where the message's draft is a draft like the prompt's |
| 3 | Search (#1802) | after places (#1798) |
| 4 | Links (#1805) | after styles are spans (#1801) |

## Unresolved questions

Each with the default that is taken if nobody decides otherwise.

1. Context rows in a diff: **no change**.
2. `/find` as a word: **yes**; it joins the one machinery for words that
   act as a row of its table.
3. Links: **off unless the terminal is known to have them**; the list is
   kept with the probe of #1771.

## Decision log

- 2026-12-27: drafted after an outside read of the terminal interface.
  Taken: four. Not taken: opening a call in place, context in a diff.
- 2026-12-27: the first round of an outside review. Taken: the keyboard
  query is paired with one that is always answered and is given back
  while the terminal is lent; a link is closed where a row is cut.
- 2026-12-27: accepted at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards).
  Reason: small steps that each ship alone, and what is not taken is said.
  First release: v0.6.0-dev.93; the order is in
  `docs/writfold/release-plan.md`.
