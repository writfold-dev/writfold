---
rfc: "2026-12-24-mentions-that-name-nothing"
title: "Mention candidates in one compact table: a token that names nothing is not a row of refs"
status: accepted
implementation: complete
authors:
  - fable
created: 2026-12-24
updated: 2026-12-25
issue: https://github.com/writfold-dev/writfold/issues/1364
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Mention candidates in one compact table: a token that names nothing is not a row of refs

## Summary

A file's prose is scanned for every token that could be a record's id
(`parse/mention.rs`), because the scan of one file cannot know which ids
exist. Each such token is stored as a full row of `refs`, with its indexes,
and nine in ten of them never name anything. They are two fifths of the
index file, and the largest part of what a refresh writes for a file of
identifiers.

This RFC stores the candidates in a table of their own,
`mentions(token, file, line)`, keyed by token. `refs` keeps what an author
wrote: fields, links and citations. The edges are the same rows as today.

As built (25 December 2026) the table has one index beside its key, on
`(file, line)`, and no ordinal; the reasons are under Design and in the
decision log, the numbers under Evidence.

## Motivation

Three KBs, each index built by v0.6.0-dev.91 (`dbstat`):

| KB | files | rows of `refs` | of them candidates | candidates that name a record or an alias | `refs` and its two indexes | the index file |
|---|---|---|---|---|---|---|
| generated, large | 9,876 | 1,209,763 | 1,208,022 | 114,480 (9.5%) | 320 MB | 767 MB |
| generated, small | 2,503 | 111,018 | 109,277 | 8,118 (7.4%) | 26 MB | 63 MB |
| this repository's documents | 236 | 105,886 | 105,819 | 5 | 20 MB | 54 MB |

So 37 to 42% of an index is this one table, and more than 90% of its rows
are candidates that resolve to nothing.

Who reads a candidate that names nothing: one statement, the join that
finds the files to resolve again when a record or an alias appears or goes
(`index/derive.rs`, `moved_tokens JOIN refs ON token`). No verb shows one,
and `index status` counts only the rows whose origin is not `mention`.

What they cost:

- **Size.** The same candidates as `(token, file number, line)` in one
  table without a rowid take 53 MB where the three b-trees take 320 MB
  (built from the large index's own rows; 105 MB with the path as text).
  The index of that KB goes from 767 MB to about 500 MB. Every work tree
  holds one ([#1357](https://github.com/writfold-dev/writfold/issues/1357)
  copies it: 0.6 s for 739 MB).
- **A refresh.** A guard hook after an append to a 650 KB file of hex words
  takes 244 ms, of which reading, hashing and parsing the file are 62 ms.
  The profile of [#1331](https://github.com/writfold-dev/writfold/issues/1331)
  after its fix: "the rest is mostly the full-text index and the `refs`
  writes themselves".
- **The ceiling**, measured with a throwaway switch that keeps no
  candidate at all (so its index lacks the mention edges; it bounds the
  gain and is not the proposal). One binary, the two modes in turn, on a
  busy machine:

  | | with candidates | without |
  |---|---|---|
  | a rebuild of the large KB (two runs each) | 18.1, 17.3 s | 12.5, 13.2 s |
  | the index file | 753 MB | 382 MB |
  | `kb index status` at rest | 48 ms | 37 ms |
  | after an append to a 2 KB file | 94 ms | 76 ms |
  | after an append to 650 KB of prose | 111 ms | 98 ms |
  | after an append to 650 KB of hex words | 430 ms | 183 ms |

  So the candidates are at most a quarter of a rebuild, half of the file
  and more than half of a refresh of a file of identifiers. The table
  below keeps one b-tree of three and gets a part of that; how large a
  part is what step 1 measures.

## Behaviour

Nothing a user sees changes: the same edges, the same answers, the same
counts in `kb index status`. The index file is smaller. Schema version 10:
an index of version 9 is rebuilt once, as after every schema change.

## Proof obligations

None: no decision logic changes. The law is the one the index has: a
refreshed index equals a rebuild (`kb index verify`), with `mentions`
added to the `CANONICAL` selects and the `refs` select unchanged in form.

## Design

- **Table.** `mentions(token TEXT, file INTEGER, line INTEGER, PRIMARY
  KEY(token, file)) WITHOUT ROWID`, `file` being the row number of the
  file in `names`. One row for each distinct candidate of a file, with the
  line of its first occurrence, as the scan gives them today. A function
  of one file: Phase A.
- **A file keeps its number.** A file that is derived again got a new row
  in `names` each time. It now keeps the one it has, so that its
  candidates stay where they are; a number is given up only with the
  candidates under it. `index verify` compares `mentions` by the path a
  number stands for, and a candidate whose number no file has is a row
  without a path, which no rebuild has.
- **`refs`** keeps the rows whose origin is not `mention`. Its statements
  and `refs::replace` are unchanged for those.
- **Edges.** Two statements of their own make the edges of the
  candidates: a token that is a record's ID, and a token that is an alias
  of one record only. They go from the keys to the candidates that name
  them, so a rebuild reads the candidates that resolve and not the nine
  in ten that do not; for the files a refresh affected they go from the
  file to its candidates. The other two statements of `PHASE_B_EDGES`
  read tokens with a prefix (`path:`, `code:`, `commit:`, `pr:`, and in a
  citation `kind:`, `relation:`, `lifecycle:`), which a candidate never
  has: the scan keeps letters, digits and `_ . / -`, with one of its own
  typed prefixes or none.

  The draft had the four statements read a view over both tables. SQLite
  did not flatten that view inside the join, so it would have been made
  in full for each statement.
- **No ordinal.** The draft kept a candidate's ordinal so that the
  statements could insert in the order of `(path, ord)`. That order
  decides nothing for a candidate: an edge's key holds its file and its
  line, and what a candidate's edge holds besides the key (the status
  `inferred`, no citation) is the same for every candidate, so two
  candidates of one file that reach one record on one line give one and
  the same row whichever comes first. No edge of a candidate can meet an
  edge of what an author wrote: the origin is in the key. The edges of
  the three KBs are row for row those of the previous format.
- **When keys move**, the files to resolve again are `SELECT file FROM
  mentions WHERE token = ?`: the lookup the table is keyed for.
- **A refresh of a file** replaces its candidates by set difference: read
  the file's stored candidates, delete those gone, insert those new,
  change the line of those that moved. An append of one line writes that
  line's tokens only. The stored candidates are read from an index on
  `(file, line)`, which holds the whole row.

  The other way, without that index, is to scan the file's stored text
  again. It was not built: see Evidence for what the index costs and what
  the scan would.

What would make this fail: if the set difference per file is slower than
today's skip of the unchanged prefix (#1336) for the common edit, an
append. The first measurement of step 1 is that case.

## Compatibility and reversibility

Nothing is needed of the host: no root, no file system feature, no
service.

An older binary finds schema 10 and rebuilds at 9; a newer one the other
way. No file in Git changes. Reverting is one more rebuild.

## Alternatives

- **Store no candidate; find the files through the trigram table when a
  key moves.** Saves the last 53 MB too. Every new record moves a key, so
  every `kb record` would run a substring search and scan what it finds;
  the boundary rule of a mention (`harbor-api` is not in `harbor-api-v2`)
  has to be applied again on text read from `fts`. More code on the path
  that proves equality with a rebuild, for a seventh of the gain.
- **Keep fewer candidates** by a stricter rule for what could be an id.
  It changes which mentions exist. Not this RFC.
- **`refs` itself without a rowid.** Its primary key is `(path, ord)`;
  the token index would still repeat path and ordinal for each row.
  Smaller than today, larger than the table above, and `refs::replace`
  relies on row numbers.
- **Leave it.** Sound. Costs two fifths of every index and of every copy.

## Evidence and tests

- `index verify` equal, and the edges of a rebuilt index of each of the
  three KBs above equal row for row to those of an index built today
  (`edges` has no column that names a `refs` row).
- The property test of the refresh with `mentions` among its tables.
- Times before and after, on the large generated KB: a rebuild; a refresh
  after an append to the 650 KB hex file, to a 2 KB file and to 650 KB of
  prose; `kb record` of a new id that 1,000 files mention.
- The size of the index file of each KB.

Gates: quality, unit. No proof run: core is untouched.

### Result (25 December 2026)

Built with [#1242](https://github.com/writfold-dev/writfold/issues/1242)
as one schema step, version 10. The large generated KB here is the
generator's default variant: 9,875 files, 216 MB, 2.3 million candidates
(the table under Motivation was taken on a variant with 1.2 million).

**Equal.** The edges of a rebuilt index of the three KBs are row for row
those of the previous format: 123,142 rows on the large generated KB,
9,833 on the small one, 43 on this repository's documents. After the
edits of the measurement (appends, five records that 1,000 files
mention) `index verify` is equal and the edges are again the same rows
(128,142) for both formats.

**Size.**

| KB | index before | with schema 10 | |
|---|---|---|---|
| generated, large | 1,067 MB | 742 MB | 30% smaller |
| generated, small (2,500 files) | 62.4 MB | 47.4 MB | 24% smaller |
| this repository's documents | 61.0 MB | 47.9 MB | 21% smaller |

On the large KB `refs` and its two indexes were 548 MB; `mentions` is
95 MB and its index on `(file, line)` 97 MB. The names stored for `find`
add 30 MB there (168,000 sections whose names are all different).

**Times.** CPU, medians, the binaries in turns on a machine that other
work shared (load 10 to 22), so they compare and are no absolute times.

| | runs | before | with schema 10 |
|---|---|---|---|
| a line appended to 650 KB of long hex words (15,900 candidates) | 15 | 159 ms | 144 ms |
| a line appended to 650 KB of short hex words (72,000 candidates) | 15 | 314 ms | 246 ms |
| a line appended to 650 KB of prose | 15 | 97 ms | 96 ms |
| a line appended to a 2 KB file | 15 | 76 ms | 75 ms |
| `kb record` of an ID that 1,000 files mention | 9 | 714 ms | 288 ms |
| that record removed | 9 | 707 ms | 298 ms |
| `index verify` (one run each, first pass) | 1 | 72 s | 64 s |
| a build of the large KB from nothing | 3 | 48.4 s | 51.1 s |

**The prediction about the append was missed in part.** The rule below
asked for a refresh after an append to a file of identifiers faster by a
fifth. It is faster by 23% for a file of 72,000 short words and by 11%
for one of 15,900 long ones (by pair: 72 ms and 18 ms less). The 430 ms
under Motivation were measured before
[#1336](https://github.com/writfold-dev/writfold/issues/1336) skipped a
file's unchanged beginning, which took most of that gain first: the same
append takes 159 ms before this change. The ceiling's quarter of a
rebuild was not reached either: a build is no faster. It took 51.1 s
against 48.4 s at the medians of three rounds, 5.2 s more by pair with a
range from 1.5 s less to 8.5 s more, on a loaded machine. The cause was
not found. It is in the candidates' table and not in the stored names
(47.6 s with those alone); user time 40.2 s against 38.7 s, system time
11.2 s against 9.8 s
([#1494](https://github.com/writfold-dev/writfold/issues/1494)). It is
accepted: a repository builds once, since a work tree takes a sibling's
index over, and what the format buys is spent on every record, refresh
and `find`.

What the change is worth is the size, the key that moves (a record that
many files mention is recorded or removed in two fifths of the time;
the candidates of the affected files are now read from one compact
index, and the time was not split further) and `index verify`.

**The index on `(file, line)` stays.** Without it a refresh would read
the file's stored text and scan it again: 7.1 ms against 1.8 ms from the
index for the 650 KB file of 15,900 candidates, the old text held beside
the new one, and for a key that moves the stored text of every affected
file. It would save a further 97 MB of the large index.

**Found on the way.** A connection kept 16 prepared statements. A
record's file is written with 17 since `mentions`, so every statement
was prepared again for every file, and a refresh has done the same for
longer, with a dozen statements more to remove a file's rows. The number
is now set where both write a file. A refresh of 2,000 changed record
files of 10,000 takes 559 ms where it took 1,174 ms.

## Rollout

1. The table, the view the edge statements read and the refresh, with
   the measurements above ([#1364](https://github.com/writfold-dev/writfold/issues/1364)).

**When to stop.** If the refresh after an append to a file of identifiers
is not faster by a fifth and the index not smaller by a quarter on the
large generated KB, do not merge: the format change is then not worth a
rebuild of every index.

Outcome: the index is smaller by 30%; the append is faster by a fifth for
one of the two files of identifiers measured and not for the other. The
rule stops the merge when both miss, so it is not stopped.

## Unresolved questions

None before acceptance.

## Decision log

- 2026-12-24: drafted from the architecture research.
- 2026-12-25: built without the ordinal. An edge's key holds its file and
  line, and the rest of a candidate's edge is the same for every
  candidate, so the order of insertion decides nothing; the edges of the
  three KBs are the same rows.
- 2026-12-25: the candidates' edges are made by two statements of their
  own and not by the four over a view of both tables: SQLite makes such a
  view in full inside a join, and a candidate never has the prefixes the
  other two statements read.
- 2026-12-25: a file keeps its row of `names` when it is derived again,
  so that `mentions` can name it by number; `index verify` reads the
  candidates by the path a number stands for.
- 2026-12-25: the index on `(file, line)` is kept, on the numbers under
  Result: time and memory of a refresh count for more than 97 MB of disk.
- 2026-12-25: measured. The size was met, the append in part; merged on
  the stop rule as written.
