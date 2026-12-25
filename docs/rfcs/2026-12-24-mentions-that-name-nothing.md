---
rfc: "2026-12-24-mentions-that-name-nothing"
title: "Mention candidates in one compact table: a token that names nothing is not a row of refs"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-24
updated: 2026-12-24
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

This RFC stores the candidates in a table of their own with one b-tree,
`mentions(token, file, line, ord)`, keyed by token. `refs` keeps what an author
wrote: fields, links and citations. The edges are the same rows as today.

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

- **Table.** `mentions(token TEXT, file INTEGER, line INTEGER, ord
  INTEGER, PRIMARY KEY(token, file)) WITHOUT ROWID`, `file` being the row number of the
  file in `files`. One row for each distinct candidate of a file, with the
  line of its first occurrence, as the scan gives them today. A function
  of one file: Phase A.
- **`refs`** keeps the rows whose origin is not `mention`. Its statements
  and `refs::replace` are unchanged for those.
- **Edges.** The four statements of `PHASE_B_EDGES` and `EDGE_CANDIDATES`
  read a view that is `refs` and `mentions` together, with `src` taken
  from the file's own record, `rel`, `origin` and `status` the constants
  a mention has, and no citation ordinal. They insert in the order of
  `(path, ord)`, and that order decides which line an edge names when two
  tokens of one file reach the same record; so a candidate keeps its
  ordinal as a fourth column, `mentions(token, file, line, ord)`. The
  edges are then the same rows, provenance included.
- **When keys move**, the files to resolve again are `SELECT file FROM
  mentions WHERE token = ?`: the lookup the table is keyed for.
- **A refresh of a file** replaces its candidates by set difference: read
  the file's stored tokens, delete those gone, insert those new. An append
  of one line touches the b-tree for that line's tokens only. This needs a
  way from a file to its tokens without a second index: the file's
  candidates are scanned again from the stored text, or the table gets the
  index `(file)`. Measure both; the second costs about the size of the
  table again.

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

## Rollout

1. The table, the view the edge statements read and the refresh, with
   the measurements above ([#1364](https://github.com/writfold-dev/writfold/issues/1364)).

**When to stop.** If the refresh after an append to a file of identifiers
is not faster by a fifth and the index not smaller by a quarter on the
large generated KB, do not merge: the format change is then not worth a
rebuild of every index.

## Unresolved questions

None before acceptance.

## Decision log

- 2026-12-24: drafted from the architecture research.
