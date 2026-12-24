---
rfc: "2026-12-24-index-file-per-rebuild"
title: "A file of its own for each rebuild of the index, found through a pointer: no database file is ever renamed over"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-24
updated: 2026-12-24
issue: https://github.com/writfold-dev/writfold/issues/1226
milestone: "v0.6.0-dev.90.2"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A file of its own for each rebuild of the index, found through a pointer: no database file is ever renamed over

## Summary

The index is one SQLite file at a fixed name. A rebuild is built beside it
and renamed over it. SQLite finds a database's rollback journal by path, so
after such a rename a journal can meet a file it does not belong to. Two
ways were reproduced, from field experience adopting the vocabulary on an
existing kb with many agents on one KB:

- a write in flight during the rename leaves its journal beside the new
  file, and the next process rolls it into the new file (#1221, closed for
  that case by holding the old file's write lock across the rename);
- a **reader** that still holds the old file finds a later writer's journal
  at the shared path and rolls it into the old file it holds: its next
  answer is wrong and says nothing (2,507 rows became 2,394), and it deletes
  the journal of a writer that is still writing (#1226). No lock taken by
  the process that renames can prevent this.

After this RFC no database file is ever renamed over or reused. Each rebuild
has a file name of its own. A small pointer file names the current one and
is the only thing replaced by rename. A journal's path then belongs to one
file for ever. Versions with another schema or extractor get a pointer of
their own, so two versions on one KB no longer rebuild one file back and
forth, and an older version cannot damage a newer index or the other way
round.

## Proof obligations

None new. No decision changes: whether a derived index is published is
still `writfold_core::publish` (`derived`, `repair`), called with the same
inputs. What changes is how a published index is put in place and found,
which is file IO and is tested (below). `spec/KbWrite.tla` and
`spec/KbRepair.tla` model the publication, not the file names; their
`RecheckPin` and generation checks are unchanged.

## Files

All under `<git dir>/writfold/`, as now. `<root>` is the 12 hex digits of
the KB root's path in the work tree, as now. `<build>` is the first 8 hex
digits of SHA-256 over the schema name, a newline and the extractor name of
the binary.

| File | What it is |
|---|---|
| `kb-index-<root>-<build>.current` | The pointer: one line, the name of the current index file. Replaced only by rename of a synced temporary. |
| `kb-index-<root>-<build>.<gen>.sqlite` | An index. `<gen>` is `<unix nanoseconds, hex>-<pid>-<n>`, so a name is never used twice. Complete and synced before it gets this name. |
| `.kb-rebuild-<pid>-<n>.tmp`, `.kb-pointer-<pid>-<n>.tmp` | A build, or a pointer, not yet in place. Swept when their process is gone, as now. |
| `kb-index-<root>.sqlite` | The index of v0.6.0-dev.90.1 and older. Never read, written or renamed by this design. |

The pointer's line must be a bare file name of the form above for this
`<root>` and `<build>`. Anything else (empty, another form, a path) is the
same as no pointer.

## Reading

1. Read the pointer. Missing or not of the form: there is no index (go to
   *Building*).
2. Open the named file, without creating it. If it is not there, the
   pointer moved between the two steps: read the pointer again, at most 5
   times, then treat it as no index.
3. Use it as now (`meta` read, refresh, answer). A lock is waited for, not
   taken for a missing index (#1218).

A process keeps the file it opened for as long as it runs. If a rebuild
replaces the pointer meanwhile and unlinks that file, the process goes on
reading it: the file is whole, nothing writes it any more, and no journal
can ever appear at its name. Its answers are at the pin it states. A write
to it is refused by SQLite (`SQLITE_READONLY_DBMOVED`), which a refresh
takes as "resolve the pointer again", never as an error of the command.

## Building and putting in place

1. Build into `.kb-rebuild-<pid>-<n>.tmp` and sync it, as now. Re-observe
   the KB; if it moved, remove the temporary (`publish::derived`, as now).
2. Rename the temporary to its own `kb-index-<root>-<build>.<gen>.sqlite`.
   Nobody has opened it and no other file has had that name.
3. Take the write lock of the file the pointer names now, if any
   (`BEGIN IMMEDIATE` on it, as #1221). That rolls a dead writer's journal
   back into its own file and keeps writers off it. If the lock cannot be
   had within the bound, the new file is removed and the command refused.
   Read the pointer again under the lock: if it names another file than the
   one locked, release and repeat this step (bounded).
4. Write the new name to `.kb-pointer-<pid>-<n>.tmp`, sync it, rename it
   over the pointer, sync the directory.
5. Unlink the previous index file, still holding its write lock, then
   release.

A verify's repair is the same from step 2, and it already holds the lock of
step 3 (it confirms the generation under it).

**A file is only ever unlinked under its own write lock.** That is what
makes it safe to unlink at once: no writer is in the middle of a write to
it, and no journal is left for a reader of it to miss.

## A crash or kill at every step

| The process stops | What is left | What the next command finds |
|---|---|---|
| during the build | a temporary | the old index, right at its pin; the temporary is swept |
| after step 2 | a complete index file no pointer names | the old index; the file is swept |
| during step 4, before the rename | a pointer temporary | the old index; both leftovers are swept |
| after the rename, before the directory is synced | pointer new; after a power loss possibly the old one again | either pointer names a complete file, since the old file is not unlinked yet |
| after step 4, before step 5 | the old file, no pointer names it | the new index; the old file is swept |
| in the middle of a refresh (any time) | a journal beside the file it belongs to | SQLite rolls it back into that file at the next open, as now |

In every row the index is right at the pin it states, or absent.

## Two rebuilders at once

Both build their own temporary and give it its own name. Each takes the
lock of the file the pointer names and checks the pointer under it (step
3), so they replace the pointer one after the other; the first one's file
is unlinked by the second, under its lock. The pointer always names a
complete file. (That two processes build the same thing side by side is a
waste, not a fault; the one-refresher lock of the next change removes it:
the second waits and finds the index current.)

## Sweeping

A sweep runs where it runs now (before a build). It removes:

- temporaries whose process is gone (as now);
- index files of this `<root>` and `<build>` that the pointer does not
  name **and** whose `<pid>` is not a live process, each under its own write
  lock; a file whose lock cannot be had at once is left for the next sweep.
  A file somebody is still building has no index name yet (it is a
  temporary), and between steps 2 and 4 its builder is alive, so it is
  never taken;
- for another `<build>`, and for the fixed-name index of older versions:
  the pointer, the index files and their journals, when the index file was
  last written more than 7 days ago, under its write lock. A version that
  is still in use writes its index at every refresh, so its files stay.

## The index of older versions

It is left where it is and never renamed: renaming it would take it from
under the older version's processes, with the hazards above. It is not
copied either: it lived under the unsafe regime and may be damaged in ways
no cheap check finds. The first command of the new version in a work tree
builds its own index once (79 s on the field KB of 9,872 files); one
process builds and the others wait when the one-refresher lock is in.

## Disk use

One index per `<build>` in use in a work tree (586 MiB on the field KB),
plus one more while a rebuild runs (as now), plus the fixed-name index of
an older version until it has been unused for 7 days. `index status` names
the pointer, the current file, and every other index file beside it with
its size and age.

## Measured

On a generated KB (2,500 files, 10 MB, no real data):

- Two versions with different schemas, alternating on one KB
  (v0.6.0-dev.70 and v0.6.0-dev.90): every command of one rebuilds what the
  other built, 4.4 to 7.3 s each, where the same version twice takes
  0.05 s. All releases from dev.80 to dev.90.1 share one schema and
  extractor, so this is not happening in the field today; it will at the
  next change of either, and the planned full-text changes are one.
- The alternative of copying a rebuild into the live file with SQLite's
  online backup (so that nothing is renamed at all): the live file is under
  the exclusive lock, with a journal of its whole old content, for the
  length of the copy: 1.1 s for 70 MiB on ext4, so about 9 s for the field
  index, with every reader waiting. Rejected.

## What a setup can notice

- The path `index status` prints, and the files under `<git dir>/writfold/`.
  Nothing else reads the path; a tool that opened `kb-index-<root>.sqlite`
  directly must read the pointer.
- One rebuild in each work tree after the upgrade.
- `index status` lists the other index files.
- WAL stays out of scope. The reason the design gives for the rollback
  journal ("the file is replaced by rename") no longer holds after this
  RFC; whether WAL is worth its own costs (the `-shm` file in a read-only
  directory, network and WSL drives, checkpoints of a large file) is a
  separate question with its own measurements.

## Tests

- **The reader's reproduction, in the tree:** a connection opens the index
  and counts; the KB grows and the index is rebuilt; a second connection
  begins a write to the current index; the first connection counts again.
  Its second count equals its first, `integrity_check` on it is `ok`, and
  the writer's journal is still beside the writer's file. Fails on the
  rename of today, passes here. No timing.
- **A crash at every step:** the test binary re-runs itself as a child that
  rebuilds and aborts at the Nth probe, for every N until it completes (the
  pattern of `tests/edit_faults.rs`); after each, a reading command answers
  and `index verify` is equal.
- **The pointer:** missing, empty, a path, a name of another root or build,
  a name of a file that is gone: each is "no index", one build, never an
  error. A pointer read between a swap's steps 4 and 5 opens a file.
- **Two rebuilders** forced through step 3 in both orders (a seam before
  the pointer is read under the lock): the pointer names a complete file and
  one file is left.
- **The sweep:** a file with a live builder's pid and no pointer is kept; a
  dead one is removed; a file whose lock is held is kept.
- **Two builds:** two binaries with different extractor names on one KB,
  alternating: no rebuild after each one's first.
- **The stress mix** gets a long-lived reader: one process that keeps a
  connection open for the whole run and repeats a counted query; each
  answer must equal a rebuild's at the pin the reader states.

## Compatibility and reversibility

An older binary ignores the new files and keeps its own index; a newer one
ignores the fixed-name file. Going back to an older version costs one
rebuild if its index was swept. Nothing in Git changes: the index is
derived and local.

## Decision log

- 2026-12-24: drafted from #1221 and #1226. Considered and rejected: a lock
  held by the process that renames (cannot protect a reader of the old
  file, nor against an older version that renames); one read transaction
  per process for its whole life (keeps writers from committing for as long
  as any command runs); online backup into the live file (readers wait for
  the whole copy).
