---
rfc: "2026-12-24-trigrams-once"
title: "The substring index holds each file's trigrams once: our own trigrams, no second copy of the text, and a table of names"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-24
updated: 2026-12-24
issue: "https://github.com/writfold-dev/writfold/issues/1235"
milestone: "v0.6.0-dev.90.4"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The substring index holds each file's trigrams once

## Summary

- `tri`, the index behind the substring tier of `kb find`, records only
  that a trigram is in a file. Today FTS5 is given the whole text of each
  file to learn that, and keeps a second copy of the text.
- Instead the build computes each file's different trigrams itself and
  gives each to FTS5 once. `tri` keeps no text. A small table `names`
  holds the ID, title and path of each file, so that none of them is read
  through a body.
- **A trigram is three bytes of the UTF-8 text with ASCII letters in lower
  case.** It is not FTS5's trigram, which is three characters folded by
  Unicode rules. What `find` needs is that no file containing a text is
  missed. That holds for bytes in every script, and every candidate is
  tested on its stored text, so the rows are the same as today.
- The answer for a text of fewer than three characters stays as it is: the
  substring tier gives nothing.
- `index verify` gets one check that does not rest on our own trigram
  function: a set of texts searched plainly in the stored bodies, against
  what the index answers.
- It is a new index format, in a release of its own after the change that
  gives each rebuild its own file
  ([#1226](https://github.com/writfold-dev/writfold/issues/1226)).

Measured on two generated KBs of 9,872 files and 215 MB of text, in the
real build: a cold build takes 62% and 46% of the CPU time it takes today,
the index file is 23% and 21% smaller, and a refresh after an edit of a
12.9 MB file takes 2.1 CPU seconds, where it takes 9.7. The rows of 53
questions are byte for byte those of today.

## Proof obligations

No kernel change: nothing in `crates/writfold-core` or `proofs/` is
touched, and no claim changes. The obligations below are met by tests in
`writfold-kb`. The law is written so that a proof can be made of it later.

**The functions.**

- `fold(x)`: the bytes of `x` with each byte `0x41..=0x5A` (`A` to `Z`)
  replaced by the byte `0x20` higher. Every other byte is unchanged, also
  inside a character of several bytes.
- `contains(f, t)` is `index::search::contains`: `fold(t)` is a contiguous
  part of `fold(f)`. It is the function the substring tier tests every
  candidate with today (`str::to_ascii_lowercase` on both sides, then
  `str::contains`). The tier calls it through `holds`, which looks at a
  field only up to its first NUL byte, as `LIKE` did (#1234); that stays
  the only test. `holds(f, t)` implies `contains(f, t)`, so what Law 1
  says of `contains` holds for it too.
- `grams(x)`: the set of `fold(x)[i..i+3]` for every `i` from `0` to
  `len(x) - 3`. It is empty when `x` has fewer than three bytes.
  `index::grams` is the one implementation, used by the build and by the
  question.

**Law 1 (no containing field is missed).** For every text `t` of at least
three bytes and every field `f`: if `contains(f, t)` then `grams(t)` is a
subset of `grams(f)`.

Why it holds: if `fold(t)` is in `fold(f)` at offset `k`, then the three
bytes of `fold(t)` at `i` are the three bytes of `fold(f)` at `k + i`.
`contains` and `grams` fold by the same function; that both call the one
`fold` is part of the obligation, and a test fails if either stops doing
so.

**Law 2 (fields).** The trigrams stored for a file are the union of
`grams(id)`, `grams(title)` and `grams(body)`, each field by itself: no
trigram spans two fields. The substring tier tests each field by itself,
so with Law 1 a file one of whose fields contains `t` has every trigram of
`t` stored.

**Law 3 (the index answers for the stored sets).** `tri MATCH` of the
trigrams of `t`, joined by `AND`, returns every row whose stored set holds
all of them. This rests on FTS5 and on the words surviving its tokenizer
unchanged (six lower-case hex digits, separated by spaces, under
`tokenize = 'ascii'`). It is tested, not argued: see the required test
below.

**Law 4 (short texts).** A text of fewer than three characters gets no
rows from the substring tier, as today. The rule counts characters, not
bytes: `日本` is six bytes and two characters and gets none. Law 1 is
needed only for texts the tier answers, and each of those has at least
three bytes.

**Law 5 (the same rows).** For every text, the rows of the substring tier,
their order and their `match:` lines are those of a plain search: every
file tested with `holds` on its ID, its title and its body.

**Law 6 (a refresh is a rebuild).** After a refresh, `tri` holds for every
file the words a rebuild gives it, with the same sizes and totals. It
rests on the words given at a delete being the words given at the insert:
the same function applied to the same stored text.

**Not claimed.** That our trigrams are FTS5's. For ASCII text they are the
same set, and a test says so; for other text they are not, and need not
be.

## Motivation

Field experience adopting the vocabulary on an existing kb: a cold build
of the index takes more than a minute. Measured
([#1235](https://github.com/writfold-dev/writfold/issues/1235)): the
trigram table is the largest part of a cold build, 13 to 23 of 35.9 CPU
seconds on a prose-like KB and more on text with more different trigrams.
FTS5 looks up every trigram of every file in an in-memory hash
whose function spreads three-byte keys over few values, to learn in nearly
every case that the file has that trigram already. A 12.9 MB file has 12.9
million trigrams and 61,690 different ones.

Six ways were measured in #1235. No FTS5 setting, order of insertion,
commit interval, page size or cache size gains more than the noise.
Patching the hash in SQLite halves the build and leaves the file byte for
byte the same, but we would carry a patch. This RFC is the fifth way: it
leaves SQLite as it is and removes two other costs with the first.

- **The second copy of the text.** `tri` stores every body again: about
  220 MB of a 960 MB index.
- **The delete.** To remove a file from `tri`, FTS5 tokenizes its old text
  again. A refresh after an edit of a 12.9 MB file spends 4.8 CPU seconds
  on the delete and 5.9 on the insert.

A third cost goes with the table of names: FTS5 loads every column of a
row it returns, so reading an ID, a title or a path loads the body
([#1231](https://github.com/writfold-dev/writfold/issues/1231),
[#1234](https://github.com/writfold-dev/writfold/issues/1234) removed most
of it within today's format).

## Behaviour

Nothing a user sees changes but the time and the size.

- `kb find` gives the same rows in the same order with the same `match:`
  lines, for every text.
- A text of one or two characters gets nothing from the substring tier, as
  today.
- An index of the old format is not read. The first command rebuilds, as
  at every format change.
- `kb index verify` prints `table names` where it printed `table tri`, the
  `check trigram-index` line as now, and one new line, `check
  substring-probes` (below).

**Where a candidate's text is read.** In the index, not in the KB's files:
the body is the word table's stored copy (`fts`), at the index's pin, as
every other part of an answer is. A file changed since the index was made
is handled as today: the command refreshes the index first, or says
`index=behind`. Only `tri`'s copy is gone.

## Design

**Schema** (`index/schema.rs`, `SCHEMA = "9"`):

```sql
CREATE VIRTUAL TABLE tri USING fts5(grams, tokenize = 'ascii', detail = none,
                                    content = '');
CREATE TABLE names(row INTEGER PRIMARY KEY, id TEXT NOT NULL, title TEXT,
                   path TEXT NOT NULL);
```

`row` is the rowid of the file in `fts` and in `tri`.

**Build** (`index/build.rs`): for each file, `grams::words(&[id, title,
body])` gives the different trigrams as words of six hex digits, in the
order they first occur, and one `INSERT INTO tri(rowid, grams)` stores
them. The order is a function of the text, so two builds of one tree give
the same bytes.

**Question** (`index/search.rs`): `grams::expression(text)` gives the
`MATCH` expression, the text's different trigrams in sorted order, each a
quoted word, joined by `AND`. The candidates' IDs and titles are read from
`names`; a body from `fts_content`; each is tested with `contains`, and
the tiers, the order and the cut are as now. The typo tier and the rows of
`ranked` and `nearest` read `names`.

**Delete** (`schema::DELETE_FILE`): `tri` keeps no text, so FTS5 has to be
told which words to remove. The refresh reads the file's stored ID and
title (`names`) and body (`fts_content`), computes their words with
`grams::words` and gives them to FTS5's `'delete'` command:

```sql
INSERT INTO tri(tri, rowid, grams) VALUES ('delete', ?1, ?2);
```

before the row of `fts` is removed; then the row of `names`. For the
largest file the command takes 0.03 CPU seconds, and the pass over the old
text is the same work as the insert's.

Not `contentless_delete = 1`, which the prototype used and which removes a
row by its rowid alone. With it the bundled SQLite (3.50.2) does not take
the removed row out of the table's totals record, so after a refresh the
record differs from a rebuild's and `index verify` reports `check
trigram-index [differs]`. With the `'delete'` command the totals are those
of a rebuild (both shown by a unit test against the bundled SQLite).

The command trusts the words it is given: a word left out stays in the
index for that rowid. So:

- **the trigram function is part of the format.** A change to `grams`
  changes `SCHEMA`, and a test pins the words of a fixed text;
- the words come from the text stored in the same index, which the same
  transaction wrote with them;
- a word left behind names a rowid that `names` no longer holds. `find`
  reads `names` for every candidate, and a candidate without a row there
  is damage (`SQLITE_CORRUPT`, which rebuilds), not a missing row of the
  answer; when the rowid has been given to another file since, the word
  only makes that file a candidate once too often, which `holds` rejects.
  `index verify` finds either as an entry a rebuild does not have.

**Memory.** `grams` keeps one bit for each of the 2^24 byte triples, 2 MiB
for each thread that builds, cleared after each file by the list of the
bits it set. For one file it holds that list (4 bytes for each different
trigram) and the words (7 bytes each). The largest generated files, 12.9
and 12.7 MB, have 61,690 and 54,121 different trigrams: for the larger, 0.25 MB
of list and 0.43 MB of words. The bound is the smaller of the file's bytes and 2^24 trigrams: 64 MiB
and 112 MiB for a file above 16 MB that holds nearly every triple, which
text does not. The whole build peaked at 148 MB on the varied KB, where
today's peaks at 164 MB.

**`index verify`.**

- The 12 canonical tables, with `names` (path, ID, title) in place of
  `tri`'s rows. Bodies are compared in `fts`, as now.
- `check trigram-index`: each file's entries against the rebuild's, by
  path, with the sizes and totals, as since #1209. FTS5's
  `integrity-check` runs on the table directly, since it is contentless
  itself.
- These compare the index with a rebuild, and a rebuild computes the
  trigrams with the same function. A fault in `grams` would be in both and
  verify would say `equal`. So one check does not rest on it:

**`check substring-probes`.** A set of texts, each searched plainly in
every stored ID, title and body with `contains`, and each asked of the
index as the substring tier asks it. A file the plain search finds and the
index does not name is a difference, printed with the text and the path,
and verify fails.

- The texts: 16 taken from the stored bodies at places fixed by the
  index's pin (so that a run repeats, and each has a file that contains
  it), of 3 to 12 characters; each also with its ASCII letters in upper
  case; and, where the KB has them, one of characters of two bytes, one of
  three, one of four, and one across a line end.
- The plain search does not call `grams`.
- Cost: verify reads every stored body already to compare `fts`. Searching
  16 texts in 215 MB of bodies took 0.8 CPU seconds in a script, 64 took
  3.3; `index verify` of that KB takes 39. Memory: one body at a time.
- `index check` does not run it, as it runs no rebuild.

## Compatibility and reversibility

A new format: an index of schema 8 is rebuilt at first use, and a binary
of an earlier version rebuilds its own. With each rebuild in its own file
(#1226) the two do not overwrite each other. Nothing outside the derived
index changes; going back is installing the earlier version.

## Alternatives

- **FTS5's own trigrams, computed by us.** A copy of its Unicode folding
  in our code and a test against its tokenizer over all of Unicode. More
  code and a table to keep in step with SQLite, and no row of `find`
  changes, since each candidate is tested. Rejected.
- **Calling FTS5's tokenizer.** Needs `unsafe`, which the crate forbids.
- **Patching the hash in SQLite.** Halves the build with the file
  unchanged, but a patch is carried at every SQLite update, and the second
  copy and the delete stay. Off the table unless this fails.
- **Bodies in pieces, several tables, no body above a size.** Measured in
  #1235: 16% at best, or more files and processes, or a product decision
  about what is no longer found.
- **Reading a candidate's text from the KB's files.** An answer would mix
  the index's pin with the tree's state. Rejected.

## Evidence and tests

From the prototype, branch `proto/tri-distinct` (schema 9, on `speed/90.2`
with #1231 and #1234), glibc builds on a loaded host:

| | Today's format | Prototype |
|---|---:|---:|
| cold build, prose-like KB | 35.9 user s | 22.4 |
| cold build, varied KB | 78.8 user s | 36.6 |
| index file | 960 and 1,347 MB | 739 and 1,059 MB |
| refresh after an edit of a 12.9 MB file | 9.7 user s | 2.1 |
| refresh after an edit of a 5.6 MB file | 4.0 user s | 0.8 |
| `find`, a miss, pages of the index read | 26,634 (with #1231, #1234) | 20,827 |
| `index verify`, prose-like KB | 43 CPU s | 39 |

The prototype removes a row with `contentless_delete = 1`; the two refresh
figures do not hold the pass over the old text that the delete by words
adds, and are to be measured again on the finished change.

53 questions on each KB, with three files of hard Unicode added, gave the
same bytes as the released logic: hits, misses, typos, two words, a text
inside an ID, `100%`, `a_b`, `x%y`, a backslash, a quote, `Straße`,
`STRASSE`, `straße`, `strasse`, `İstanbul`, `istanbul`, `日本語`, `日本`,
full-width letters, Greek in two cases, `Résumé` in three, one and two
characters, emoji, a tab, and `why`, `status`, `context`, `--json`.

Tests, each required before the release:

1. **The substring tier against a plain search of every body** (Laws 3 and
   5; the test that finds a missed file). For generated KBs and for hard
   text, and for texts drawn from the files and texts in no file: the rows
   of `search::substring` are those of testing every file's ID, title and
   body with `holds`, in the stated order. Hard text: a NUL byte, characters of 2,
   3 and 4 bytes, every part of such a text from one character boundary
   to another, both ASCII cases, `%`, `_`, `\`, a quote, a line end, a
   field of exactly three bytes, one text in two fields of one file, and
   a text of 4,000 characters (its trigrams joined by `AND` in one
   question).
2. Law 1 over every part of hard texts, as it is and in both ASCII cases
   (in the prototype, passing).
3. Law 2: no trigram spans two fields (in the prototype, passing).
4. Law 4: texts of one and two characters, `日本` and `é` among them, get
   no rows from the tier; a text of three characters of one byte each
   does.
5. `contains` and `grams` fold alike: for every byte value, `fold` of the
   one is `fold` of the other. Changing either alone fails it.
6. For generated ASCII text the trigrams are the terms FTS5's `trigram
   case_sensitive 0` tokenizer indexes (in the prototype, passing). It
   pins what "the same as before" means where the two agree.
7. Delete: after a file is removed, changed, emptied or renamed (one of
   them with a NUL byte in its body, so the stored text is read back
   whole), and after several such refreshes in a row, `index verify` is equal: the entries,
   the sizes and the totals record of `tri` are those of a rebuild. With
   `contentless_delete = 1` in the schema this test fails.
   A test pins the words `grams` gives for a fixed text. A delete given
   too few words is found by `index verify`, and a `find` whose candidate
   has no row in `names` ends as damage.
8. `check substring-probes` fails on an index from which one file's
   trigrams were removed, and on one built with a `grams` that drops the
   last trigram of each field.
9. Two builds of one tree give the same file bytes.
10. The counted budget of
    [#1237](https://github.com/writfold-dev/writfold/issues/1237) for
    `find` and for a refresh after an edit.

Unit and quality gates. No proof run: the kernel is untouched.

## Rollout

One release of its own, after the file for each rebuild (#1226) and the
release that follows it. A builder completes the prototype: the tests
above, the goldens and tests that name `tri`'s rows, the docs.

One format change carries everything that needs one:

1. `tri` as above.
2. `names`.
3. `text_rows` folded into `names`, if it is ready.
4. Whatever [#1211](https://github.com/writfold-dev/writfold/issues/1211)
   decides that changes the file, if it is decided by then.

**Not in it:** the names of the KB stored in their normalized forms for
`find`'s name tiers. That touches the matching in `writfold_core::find`,
which has claims. This release does not wait for a proof run; the stored
names go into a later format, with theirs.

## Unresolved questions

None.

## Decision log

- 2026-12-24: drafted from #1235, after the prototype gave its figures in
  the real build. Decided with the draft: byte trigrams with ASCII
  folding, no Unicode folding table; the rule for short texts stays three
  characters; the test of the substring tier against a plain search is
  required; `index verify` gets a check that does not use `grams`; the
  stored normalized names stay out.
- 2026-12-24: accepted. Added on review: the test of a candidate is
  `holds` (nothing after a NUL byte), as v0.6.0-dev.90.2 ships it.
- 2026-12-24: changed after `index verify` was run on a prototype index
  that had been refreshed, after the acceptance. `contentless_delete = 1` is
  dropped: the bundled SQLite leaves a removed row in the totals record,
  so a refreshed index never equals a rebuild. The delete is FTS5's
  `'delete'` command with the words computed from the stored text. Added
  with it: Law 6, the rule that a change to `grams` changes the schema
  number, and the tests of both.
