---
rfc: "2026-11-21-streamed-verify-same-pin-repair"
title: "Stream index rebuild and verification; repair only the generation compared, at a still-current pin"
status: accepted
implementation: in-progress
authors:
  - opus
created: 2026-11-21
updated: 2026-12-24
issue: https://github.com/writfold-dev/writfold/issues/58
milestone: "v0.6.0-dev.14"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Stream index rebuild and verification; repair only the generation compared, at a still-current pin

## Summary

A cold rebuild read every KB file body into memory before deriving the
first, and `index verify` (also run by `kb check`) encoded both copies of
every canonical table into vectors before comparing them. After this RFC
both stream: build inputs are read one at a time in path order, and the
comparison steps two ordered cursors together, hashing as it goes, with the
same first-difference key, row counts, trailing-row report and FTS
integrity checks. A repair replaces the index only on a confirmed mismatch
while the KB is still at the pin the shadow was built for **and the live
index is still the very generation that was compared**; otherwise nothing is
replaced and the verb says the comparison is void. One small proved kernel
decides every publication of a derived index (repair, full rebuild,
refresh).

## Proof obligations

- **Kernel:** `writfold_core::publish`: `enum Publish { Replace, Keep, Retry }`,
  `struct Repair { mismatch, source_moved, live_moved }`,
  `fn repair(&Repair) -> Publish`, `fn derived(source_moved: bool) -> Publish`.
- **Theorems** (`proofs/Writfold/Publish.lean`): `repair_replace_iff`
  (replace iff mismatch ∧ ¬source_moved ∧ ¬live_moved), `drift_never_replaces`
  (either kind of movement never replaces, whatever the comparison found),
  `equal_keeps`, `derived_replace_iff` (a rebuild or refresh publishes iff the
  KB did not move while it read; the existing behaviour, now through the
  kernel).
- **Mutants:** `repair-on-drift`, `repair-without-mismatch`,
  `derived-ignores-move`, each calibrated against the theorems it names.
- **Protocol:** `spec/KbRepair.tla` (new): a writer, a corrupting store, the
  transactional refresher of `KbWrite` and a verifier that builds a shadow,
  compares and repairs by rename, with crashes. Invariants:
  `HealthyIsDerivation`, `RepairIsDerivation`, `RepairOnlyWhenBroken`.
  Positive configuration: no error, 9,350 distinct states, depth 22.
  Mutants: `NoRepairRecheck` → `HealthyIsDerivation` counterexample;
  `NoLiveCheck` → `RepairOnlyWhenBroken` counterexample. `KbWrite` is
  unchanged; the rename path is a separate model because adding a verifier
  process to `KbWrite` (18 M states already) makes every run hours long.
- **Tested and unproved:** lazy input reading, cursor stepping, encoding,
  hashing, SQLite transactions and data versions, the temporary-file sweep,
  rendering. Tests: `crates/writfold-kb/tests/index_repair.rs` (a corrupt row
  found at its key early in `files` and at the last edge of `edges`, and
  replaced; a KB edit between comparison and repair replaces nothing; a
  commit to the live index by another connection in that window replaces
  nothing; a dead process's temporary file swept, a foreign name left). The
  existing refresh oracle, fault and kill tests are unchanged and pass.

## What the model found

The first version re-checked only that the source and the live index were
at the shadow's pin before renaming. TLC found the interleaving: the
verifier compares while the index is still at the old pin (mismatch: the
pins differ), a refresh then commits a healthy index at the new pin, and the
re-check passes, so a healthy index is replaced. The repair must confirm the
live index is the *generation* it compared, not merely one at the same
pin. The implementation compares inside one read transaction on its own
connection (every live table from one generation), records the pin and
SQLite's `data_version`, and under `BEGIN IMMEDIATE` before the rename
requires both unchanged (`data_version` changes exactly when another
connection commits).

## Behaviour

- `index verify` / `kb check`: unchanged output when nothing moves. When the
  KB or the live index moves during the comparison, the answer is partial
  (exit 2) with the note `the KB or the index moved while it was compared:
  nothing was replaced and nothing is claimed about the index; run it again`.
  Before, the comparison could report a mismatch and replace the index.
- A KB outside Git builds the comparison rebuild in a temporary file, not in
  memory.
- A temporary index file left by a killed rebuild or verify
  (`.kb-rebuild-<pid>.tmp`, `.kb-verify-<pid>.tmp`, beside the index) whose
  process is gone is removed by the next rebuild or verify.

## Measured envelope

A generated KB (`scripts/kb_shape.py OUT 50000 40 150`: N decision records, each
naming K others in its body; no real data): 50,002 files, 50,000 field
edges, 1,999,185 mention edges, a 1.63 GB index. Release builds on the
development host (WSL2, x86_64), `/usr/bin/time -f %M`:

| Command | v0.6.0-dev.13 | this RFC |
|---|---:|---:|
| `kb index rebuild` | 34.6 s, peak RSS 129 MB | 32.2 s, peak RSS 17 MB |
| `kb index verify` | 49.9 s, peak RSS 2.51 GB | 46.8 s, peak RSS 18.9 MB |

Temporary disk during `index verify`: the index directory peaked at
3.26 GB (the live index and a shadow of the same size); SQLite wrote no
temporary file to `SQLITE_TMPDIR`. Disk must still hold a second index.
Ten million edges was **not** exercised; these figures are for the shape
above only and are not a performance promise.

## Amendment, 24 December 2026 (#1209): what verify compares in the full-text tables, and a check that builds no second index

### Why

On a KB of about 2,500 files, `index verify` took 6.5 times a cold index
build and `kb check`, which ran it, took seven minutes. The comparison of
the tables was not the cost. Verify ran FTS5's `integrity-check` on both
full-text tables of both databases, and for the trigram table `tri`
(`detail=none`) that check keeps the trigrams it has seen in a document in a
hash table of 512 fixed buckets, so a trigram costs more the more distinct
trigrams its document holds. On a generated KB of that shape with 66 MB of
text (CPU seconds, a build of this tree with timers):

| Part | Seconds |
|---|---:|
| the rebuild | 16.8 |
| of which rows into `tri` | 10.1 |
| of which rows into `fts` | 2.0 |
| of which parsing every file | 0.5 |
| ordered selects of the 12 tables, each side | 0.5 |
| `integrity-check` of `fts`, each side | 0.5 |
| `integrity-check` of `tri`, each side | 20.7 |

The released v0.6.0-dev.90 binary on the same KB: rebuild 23.9 s, verify
86.1 s (3.6 rebuilds), `kb check` 80.5 s. With 10 MB of text in small files:
4.9, 7.9 and 9.8 s. A KB of one 4 MB file verifies in 5.6 rebuilds.

### Behaviour

`index verify` still rebuilds the snapshot into a temporary file, compares
the 12 derived tables row by row, and repairs as `repair` decides. What
changes is the part after the rows:

- The rebuild is no longer given an `integrity-check`. That showed SQLite
  agreeing with itself about a file it had just written.
- `fts`: `integrity-check` as before, run on the copy of the live index
  (below). It is linear for this table.
- `tri`: its index entries are compared with the rebuild's, document by
  document. One pass over `fts5vocab(tri, 'instance')` on each side gives
  rows of term and document; each document's terms are folded into one
  digest that does not depend on row order or segment layout; documents are
  matched by path through `text_rows`, because the two sides number their
  rows differently. The `tri_docsize` rows, by path, and the totals record
  are compared too. A difference names the document.
- `tri`'s structure: the entry comparison reads the segments in order and
  would not notice a fault in `tri_idx`, which a term lookup goes through.
  So the table's shadow rows are copied on, from the copy of the live
  index, into a contentless table with the same definition in a private
  scratch database, and `integrity-check` runs there. A contentless table
  has no text to tokenize, so only the structure is checked.
- Output: `check fts-integrity` stays; a new row `check trigram-index
  [equal|differs]` carries `documents=` and `entries=` and, on a difference,
  `first-difference: <path>`. A difference there is a mismatch like any
  other.
- Verify works on a copy. The live index is copied whole by SQLite's
  online backup into a scratch file that is unlinked as soon as it is open;
  the rebuild, every comparison and both checks run against that copy. The
  live index is locked only while it is copied, so other processes refresh
  it meanwhile, and nothing is written to it (`integrity-check` is an
  `INSERT`). A repair still needs the live index at the generation that was
  copied, and confirms that under the write lock before it replaces
  anything.

`kb check` no longer runs `index verify`. From v0.6.0-dev.90.2 (#1224) it
is `index check` and then the full `stale` (which asks the external
checkers, as before), `gate status` for a current run, and `lint`. The new
verb, `writfold kb index check`, compares the index with a derivation of
every file without building a second index:

- It builds every file's rows with the build's own code into a temporary
  database whose `fts` and `tri` are ordinary tables with the same columns,
  so nothing is tokenized, and runs the same comparison of the 12 tables
  against a copy of the live index, taken as verify takes it, at the
  snapshot's pin. Then `integrity-check` of that copy's `fts`. It reads every file from the
  work tree; it trusts no cache and no stored digest.
- It shows that every row of every derived table, and the stored text of
  both full-text tables, equals a derivation from nothing, and that `fts`'s
  index agrees with its text. It does not show that the trigram index's
  entries agree with its text, and says so in a row of its own:
  `check trigram-index [skipped] its entries are compared by index verify
  only; last equal to a rebuild at kb=<pin>, <n> files re-derived since`.
  `skipped` is not counted in `checks=` and does not change the exit code,
  as for `check gates` with no run. The pin and the count are two `meta`
  rows, outside the equality claim: written by a build from nothing and by
  a verify that finds the index equal, counted up by a refresh.
- It repairs nothing: it has no rebuild to put in place. A difference is
  exit 1 with the table and key and `next: writfold kb index verify`. When
  the KB or the index moves while it compares, the answer is partial with
  the note above, and nothing is claimed.
- `index verify` is what `WRITFOLD_KB_VERIFY=1` runs after every refresh,
  and the command to schedule.

What made `kb check` slow beside verify was not the checkers: `kb stale`
saved each verdict with a commit of its own (#1220, fixed in
v0.6.0-dev.90.1). `kb stale --cached` remains the form that starts no
checker.

### Proof obligations

None new, and no claims run. `repair` receives the same three facts from
the same places, and `spec/KbRepair.tla` models a verifier that builds a
shadow, compares and repairs, which is what `index verify` still does.
`index check` publishes nothing, so it calls neither `repair` nor `derived`.

**Tested and unproved:** the per-document fold, the mapping from row to
path, the copy for the structural check, the plain-table schema, the two
`meta` rows. Tests: a planter for every table named in `schema::CANONICAL`
(one value changed, one row deleted, one added; the test fails for a table
without a planter), each found at its key by both verbs, replaced by verify
and left alone by check; a fault in the index entries only, the stored text
put back by hand, found by `fts-integrity` for `fts` and named by document
for `tri`; a changed `tri_docsize` row, a `text_rows` row that points at
another document, a damaged `tri_idx` row; a unit test that two databases
differing only in `tri`'s entries compare unequal; and every suite that
sets `WRITFOLD_KB_VERIFY=1`, which now runs the new comparison after every
refresh, with non-ASCII text, an emptied file and a renamed file among the
edits.

### Measured envelope (wanted)

Generated KBs of 2,500 files, 260 assets and 1,300 code citations into 90
local repositories, seeded, no real data; CPU seconds of the release build.

| | 10 MB, v0.6.0-dev.90 | 66 MB, v0.6.0-dev.90 | 10 MB, wanted | 66 MB, wanted |
|---|---:|---:|---:|---:|
| `index verify` in rebuilds | 1.6 | 3.6 | at most 1.5 | at most 1.5 |
| `index check` | none | none | at most 1.5 s | at most 9 s |
| `kb check` | 9.8 s | 80.5 s | at most 4 s | at most 12 s |

The figures as built replace this table when #1209 closes.

### Compatibility

No file format or schema changes: an index written before this has no
`meta` rows for the last equal pin, and the row says so until the next
build or verify. Output changes: `index verify` gains the `trigram-index`
row; `kb check`'s `index` row carries `index check`'s trailer and is
followed by the `trigram-index` row; `index check` is new.

### Not chosen

- `kb check --no-verify`, a sample of the tables, or a verify only when the
  index is older than the tree: each prints a clean result for something
  that was not checked, or hides the question behind a flag.
- A daemon that holds the index in memory: the cost was tokenizing for the
  trigram table and SQLite's check of it, not start-up or parsing, and a
  daemon brings a lifetime, staleness, and several worktrees and versions
  at once.
- A cache of a file's derived rows by its content: parsing is 3% of a
  rebuild.
- Recording each document's trigram digest by content, so that `index
  check` covers the trigram entries as well: wanted, and a later issue.

## Compatibility and reversibility

No file format, schema or command changes. Reverting restores the buffered
comparison and the pin-only repair.

## Decision log

- 2026-11-21: accepted under the owner's standing acceptance of RFCs (owner,
  21 November: proceed, review and amend later), after the plan review
  posted on #58. Implemented for v0.6.0-dev.14 as above.
- 2026-12-24: amended for #1209 (field experience adopting the vocabulary on
  an existing kb): the `integrity-check` of the trigram table is replaced by
  a comparison of its entries with the rebuild's and a structural check of a
  contentless copy, and `kb check` runs the new `index check` instead of
  `index verify`. Accepted under the owner's standing acceptance; the
  performance fault was called critical.
