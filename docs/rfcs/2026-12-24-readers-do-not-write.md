---
rfc: "2026-12-24-readers-do-not-write"
title: "A reader does not write: it answers from the stored index and the changed files' own rows"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-24
updated: 2026-12-24
issue: https://github.com/writfold-dev/writfold/issues/1360
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A reader does not write: it answers from the stored index and the changed files' own rows

## Summary

Today every reader, a command or a hook, first brings the shared index to
the KB's present state under the one write lock, and then answers. So a
reader's answer waits for whoever holds that lock, and a reader that cannot
get it answers from an older state (`index=behind`) or, for a guard, does
not decide.

After this RFC a reader that only needs rows of the tables listed below
observes the KB, reads the files that differ from the stored index into
memory, derives them with the code a rebuild uses, and answers through a
view: the stored rows of the files that did not change, plus the changed
files' own rows. It takes no write lock, waits for no writer and stores
nothing. Storing stays what a refresh is today, done by a command when the
lock is free. Guard hooks come first ([#1285](https://github.com/writfold-dev/writfold/issues/1285)),
reading commands second.

SQLite, the rollback journal, the pointer file and the absence of a daemon
all stay. Nothing here needs a file system feature.

## Motivation

Measured on a generated KB of 9,876 files and 215 MB (index 739 MB), ext4
under WSL2, a busy machine; medians. The hook is asked about a Bash call
under one rule, `require = ["run.current"]`.

| | at rest | after an append to a 2 KB file | after an append to 650 KB of hex words |
|---|---|---|---|
| guard hook, today | 20 ms | 49 ms | 244 ms |
| guard hook, no lock, changed files derived in memory | | 30 ms | 62 ms |
| `kb brief`, today | 38 ms | 81 ms | 409 ms |

The hook's rule reads one row, the run's record, and nothing in the hex
file bears on it. The 244 ms are the refresh.

Four writers (each appends to its own 650 KB hex file, then `kb brief`)
beside four hook loops, 20 s:

| | hooks median | p90 | max | writer commands that answered `index=behind` |
|---|---|---|---|---|
| today | 540 ms | 1,593 ms | 2,718 ms | 128 of 128 |
| hooks take no lock | 290 ms | 373 ms | 463 ms | 92 of 93 |

In the heavy-load mix of [#1272](https://github.com/writfold-dev/writfold/issues/1272),
104 of 960 guard decisions ended "not decided" with files of that kind, and
none with prose: from v0.6.0-dev.90.5 a guard does not decide from an index
that is behind, which is sound, and refuses calls whose fact did not change.

Starting the process is not where the time goes: `writfold --version` takes
0.6 ms against 0.5 ms for `/bin/true`, and a hook that no rule matches
takes 1.0 ms.

## Behaviour

- A guard hook whose matched rules require only facts on the tested list
  (below) decides without the write lock. What a user sees: the reason
  `cannot read the KB (its index is busy ...)` and `its index is N files
  behind` no longer appear for those rules.
- A reading command on the tested list that finds the write lock busy
  answers from the view and says `index=viewed:<n>` in its last line, where
  it said `index=behind:<n>` and `coverage=partial`: `<n>` is the number of
  files read beside the index. The answer is at the pin it prints.
- Everything else is as today. `kb find` keeps `index=behind`: its word and
  substring tiers read the full-text tables, which the view does not cover.
- What an existing setup can notice: fewer refused guarded calls on a busy
  KB; `index=viewed:<n>` as a new value of `index=`.

## Proof obligations

- **Law** (plain Lean, `proofs/Calculus`): for an index whose per-file rows
  are a function of one file's bytes, with `P` the stored state and `D` the
  set of all paths whose bytes differ between `P` and the observed state,
  `rows(observed) = rows(P) without D, joined with derive(D)`; and for
  every table that is a function of those rows alone (the key tables), the
  same function over the right-hand side gives the table of the observed
  state. This is the statement a refresh already rests on; it gets a name
  (`view_is_refresh`) and the view is linked to it.
- **Kernel:** `writfold_core::index::view::admit(listed: bool,
  bytes: u64, bound: u64, keys_moved: bool, reads_edges: bool) -> Use |
  Refresh`. `Use` only when every required fact or the verb is on the
  tested list, `bytes <= bound`, and not (`keys_moved` and `reads_edges`).
- **Theorems:** `admit_use_listed` (never `Use` for an unlisted reader),
  `admit_use_bound`, `admit_edges_need_same_keys`, and totality.
- **Mutants:** drop the list check (breaks `admit_use_listed`); read
  `keys_moved` as false (breaks `admit_edges_need_same_keys`).
- **Tested and unproved:** building the TEMP tables and views, the
  derivation in memory, the SQL. Tested by equality with a refreshed index
  (below).
- **Referent:** `index=viewed:<n>` is about the stored index of this work
  tree and the `<n>` files of `D`; the resolver is the reader's own
  observation of the KB.
- **Universe:** the tables of the view; a table outside it is never read
  through it (the list is closed, and the test fails on a reader that
  reaches one).
- **Site:** the reader's open of the index. An unlisted reader, a `D` over
  the bound or moved keys with an edge read give `Refresh`: today's path
  with today's posture.

## Design

1. **Observe** the KB as today (one `git status`), read the stored pin `P`
   in one read transaction, and work out `D` as `to_read` does: `diff-tree`
   between the stored and the present head, both dirty sets, each file
   hashed against `files.sha256`.
2. **Derive** the files of `D` in memory with `derive_file` (after
   [#1288](https://github.com/writfold-dev/writfold/pull/1288) the bytes are
   held in memory already) into TEMP tables on the reader's connection.
3. **View.** TEMP views with the names of the stored tables stand in front
   of them; SQLite resolves an unqualified name in the temp schema first,
   so the gatherers' SQL is unchanged. `files`, `claims`, `claim_aliases`,
   `sections`, `citations`: the stored rows whose path is not in `D`, plus
   `D`'s. `records`, `aliases`, `dups`: made over those by the statements of
   Phase B (`PHASE_B_RECORDS`, then `synthesize_projects`).
4. **Edges.** They partition by `prov_path`, but a token resolves against
   all keys. When the key inputs of `D` are unchanged, `edges` is the stored
   rows without `D`'s plus `D`'s own. When they moved and the reader reads
   `edges`, `admit` says `Refresh`.
5. **Outside the view:** `fts`, `tri`, `names` (full text), and
   `cite_checks`, which stays as stored with the rule a refresh applies: a
   verdict of a file in `D` whose token at that ordinal changed is not
   read.
6. **Re-check** as a refresh does: observe again after the files were
   read; if the KB moved, start again (bounded), so the answer is at one
   observation.
7. **Storing** is unchanged and separate: a command that gets the lock
   without waiting refreshes after it answered or before, as today. A hook
   never stores.

The bound on `D` is in bytes, 8 MiB to start: parsing runs at 20 to
28 MB/s, so a reader's own work stays under half a second. After a pull of
1,500 files (19 MB) a reader does as today.

Models: `spec/KbHookRead.tla` gets one more way for a hook to hold a view
at its own observation; `spec/KbRefresh.tla` is unchanged, since nothing is
stored.

## Compatibility and reversibility

No file format changes. A binary without this reads and writes the same
index. Reverting is removing the branch at the open.

## Alternatives

- **A footprint of files per fact** (the first idea of #1285): judge from
  the index as it is when no changed file bears on the fact. Needs a
  footprint and a proof for each fact, and "bears on" is not local: a new
  file at a lower path that claims the run's id changes the run's row. The
  view needs one argument for all facts.
- **WAL.** Readers no longer wait for a writer's commit, but a reader that
  must be current still has to refresh, and two refreshes still take
  turns. It needs SQLite 3.51.3 or later: 3.7.0 to 3.51.2 have the
  WAL-reset bug, a corruption with two connections that write or
  checkpoint at one instant ([sqlite.org/wal.html](https://www.sqlite.org/wal.html),
  section 11); the bundled SQLite is 3.50.2. It also needs a writable
  directory for the `-shm` file. Worth measuring only for what is left
  after this RFC: a reader's wait while a commit writes.
- **Immutable segments per file, composed by a manifest** (Lucene,
  Tantivy). Every system read merges small segments, because each query
  pays per segment; BM25 needs table-wide counts; SQLite attaches 10
  databases by default. It would mean a full-text format of our own. The
  sharing between work trees it promises is had by copying a sibling's
  index ([#1357](https://github.com/writfold-dev/writfold/issues/1357):
  0.6 s for 739 MB).
- **A helper process per session.** It cannot beat the 0.6 ms a process
  start costs, and it would be a service to keep alive and to match by
  version.
- **Leave it.** Sound today, and refuses calls for no reason on a busy KB.

## Evidence and tests

- **Equality through the view, which decides.** For random sequences of
  edits (the generator of the refresh's property test, with these cases
  added: a file that takes another file's id from a lower path, a deleted
  claimant, an alias that moves, a file changed and put back), without
  refreshing: every `CANONICAL` select of a table in the view, read through
  the view, equals the select on an index refreshed to that state. For
  each fact and verb on the list: the same answer through the view as
  after a refresh.
- A reader on the list decides while another process holds the write lock.
- A reader off the list, a `D` over the bound, moved keys with an edge
  read: today's path.
- The timing switch and the view spike are on the branch
  `research/architecture` under `research/hook-view/`. The switch answers
  from the stored row and measures cost only.

Gates: quality, unit; proofs for `admit` and the law.

## Rollout

1. **Guard hooks, first list** (#1285): `run.current` and the facts that
   read no index row (`saw:*`, `checkpoint.fresh`, `sites.whole`,
   `invocation.prepared`, `kb.published`, `never`). The smallest useful
   step: it covers the rule of the stress mix.
2. **The other guard facts**, each after its own equality test
   ([#1361](https://github.com/writfold-dev/writfold/issues/1361)).
3. **Reading commands** that read no full-text table, when the lock is
   busy: `brief`, `why`, `context`, `status`, `gate status`, `plan status`,
   `runs` ([#1362](https://github.com/writfold-dev/writfold/issues/1362)).

**When to stop.** After step 1 and #1288, run the stress mix. If no guard
decision ends "not decided" for an index that is behind and the hooks' p99
is under half a second, steps 2 and 3 are done only where a rule or a verb
in use still meets `behind`. Full text over the changed files (a scan of
`D` for `kb find`) is not proposed: its ranking would have to equal
FTS5's.

## Unresolved questions

- Whether `derive_file` writes into TEMP tables under other names, or into
  a second in-memory connection whose rows are copied. A builder's choice;
  both are covered by the equality test.

## Decision log

- 2026-12-24: drafted from the architecture research; the view for guard
  hooks was approved for #1285 the same day.
