---
rfc: "2026-12-24-index-file-per-rebuild"
title: "A file of its own for each rebuild of the index, found through a pointer: no database file is ever renamed over"
status: accepted
implementation: complete
authors:
  - fable
created: 2026-12-24
updated: 2026-12-24
issue: https://github.com/writfold-dev/writfold/issues/1226
milestone: "v0.6.0-dev.90.3"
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
round. One process at a time builds an index of a KB root; the others wait
for it within a bound and use what it built.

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
| `kb-index-<root>.build.lock` | The build lock: an advisory kernel lock, held by whoever builds an index of this root (a rebuild, a verify). Dropped by the kernel when its holder dies. Its one line names the holder for the waiters' message. |
| `.kb-tmp-<what>-<pid>-<n>.tmp` | A build, a verify's copy, or a pointer, not yet in place. Made only by a holder of the build lock. The names of v0.6.0-dev.90.1 (`.kb-rebuild-…`) are not used, so that an older version's sweep does not take them. |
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
takes as "resolve the pointer again", never as an error of the command; a
cache write at the end of a command (the verdicts of `stale`) is not saved
and the answer says so.

## Building and putting in place

0. Take the build lock, waiting at most 100 s
   (`WRITFOLD_KB_BUILD_WAIT_MS`) for another holder: more than the longest
   build seen in the field (79 s), less than the two minutes most agent
   shells give a command. While it waits, the
   command looks at the pointer: as soon as it names another file than
   before, the wait is over and that index is used, so a command that only
   needs an index does not queue behind the next builder. Past the bound
   the command fails (`KbError::Building`) and names the holder: its
   process id, what it does and for how long. With the lock, read the pointer again: when an
   index is there now, use it and build nothing. Sweep (below).
1. Build into a temporary and sync it, as now. Re-observe the KB; if it
   moved, remove the temporary (`publish::derived`, as now).
2. Take the write lock of the file the pointer names now, if any
   (`BEGIN IMMEDIATE` on it, as #1221). That rolls a dead writer's journal
   back into its own file and keeps writers off it. If the lock cannot be
   had within 30 s, the build is removed and the command refused. Read the
   pointer again under the lock: if it names another file than the one
   locked, release and repeat this step (bounded).
3. Take the write lock of the build itself (it makes no journal: nothing
   is written under it) and rename the build to its own
   `kb-index-<root>-<build>.<gen>.sqlite`. The lock is kept until step 5
   is done: it is what tells a sweep that this file has an owner.
4. Write the new name to a pointer temporary, sync it, rename it over the
   pointer, sync the directory. Once the rename is done there is no way
   back: every process finds the new file. If the directory cannot be
   synced (some file systems cannot), the new index stays in place, the
   command goes on, and step 5 is left out: after a power cut the old
   name may be the one on disk, so the previous file must still be there.
   A later sweep takes it.
5. Unlink the previous index file, still holding its write lock; release
   both locks, then the build lock.

The write lock of step 2 is had or the build is not put in place. No lock
is taken only for a file that is gone (read the pointer again) or that
SQLite finds is not a database or malformed (nobody can be in the middle
of a whole write to it). A file that cannot be opened or written is an
error and is left as it is: SQLite opens a read-only file read-only and
then begins a write transaction on it without any lock, so the open is
checked.

**A hook builds nothing.** A hook has seconds (session start: 20 s of its
own, 30 s from the host) and a build may take longer, so a hook that
started one held the build lock for nothing and was then abandoned. A
hook waits 500 ms for a builder, without taking the lock, and then says
what kept it from reading: `the index is being built by pid N (build,
S s)`, or `there is no index yet, and a hook builds none`, with the
command that looks (`writfold kb brief`), which builds it. After either,
the hook asks nothing more of the index. An index that is there is read
as before, also while a verify or a rebuild holds the build lock. A hook
does not rebuild a damaged index either.

A verify builds, so it holds the build lock for its whole run. Its repair
is steps 3 to 5. It holds the write lock of the file it opened already,
but holding a file's lock says nothing about the pointer, and SQLite does
not check at `BEGIN IMMEDIATE` whether the file is still at its path. So
the repair reads the pointer under that lock, as step 2 does: when it
names another file, a newer index is in place, nothing is replaced, and
the verb says the comparison is void (`live_moved` of
`publish::repair`).

**A file is only ever unlinked under its own write lock.** That is what
makes it safe to unlink at once: no writer is in the middle of a write to
it, and no journal is left for a reader of it to miss.

**Nothing here asks whether a process id is alive.** A process id means
nothing across process-id namespaces: an agent in a sandbox looks dead
from outside, or looks like another program. Whether a file has an owner
is asked of the kernel: the build lock for temporaries, the file's own
write lock for an index file.

## A crash or kill at every step

| The process stops | What is left | What the next command finds |
|---|---|---|
| during the build | a temporary; the build lock is free | the old index, right at its pin; the next builder sweeps the temporary |
| holding the write lock of the current file (step 2) | nothing new; the lock went with the process | the old index |
| holding the write lock of its own build, before it has its name (step 3) | a temporary | the old index; the temporary is swept |
| after the build has its name, before the pointer (steps 3 to 4) | a complete index file no pointer names, its lock gone with the process | the old index; the file is swept, under its own lock |
| during step 4, after the pointer temporary is written and before its rename | a pointer temporary, and that file | the old index; both leftovers are swept |
| after the rename, before the directory is synced | pointer new; after a power loss possibly the old one again | either pointer names a complete file, since the old file is not unlinked yet |
| after step 4, before step 5 | the old file, no pointer names it | the new index; the old file is swept |
| a takeover, during the copy, or while the copy is compared and refreshed | a temporary (and its journal) | no index; the next command takes over again and sweeps the temporary |
| a takeover, in steps 3 to 5 | as in the rows above for a build | no index, or the whole one |
| in the middle of a refresh (any time) | a journal beside the file it belongs to | SQLite rolls it back into that file at the next open, as now |

In every row the index is right at the pin it states, or absent.

## Two rebuilders at once

With the build lock there are none: the second waits, and finds the
index the first built.

The design does not rest on that. Where the file system has no locks the
build lock is not had and two processes may build side by side. When a
pointer names a file, each takes that file's write lock and reads the
pointer under it (step 2), so they replace the pointer one after the
other, and the first one's file is unlinked by the second, under its
lock.

**The first build** is the one case that is not serial without the build
lock: there is no pointer, so there is no file whose lock to take. Two
first builders each give their own whole file its own name and each
rename a pointer into place; the pointer ends on one of them. The other
file is named by no pointer: its builder, and any process that opened it
meanwhile, go on with it, whole, and refresh it for themselves; nothing is
unlinked by a first builder, so nothing is taken from under anyone. A
later sweep removes it under its own write lock. No answer is wrong; one
build is wasted.

## Sweeping

Only a holder of the build lock sweeps, before it builds. Where the build
lock cannot be had (a file system without locks), nothing is swept. It
removes:

- every `.kb-tmp-*`: all of them are made under the build lock, which
  this process holds, so each is a dead process's. A process that holds
  no build lock (a check that copies the index) names its files
  `.kb-scratch-<what>-<gen>.tmp` instead and removes them itself, best
  right after opening them; a sweep takes one only after 7 days without a
  write, so a build never takes a check's file and a check never waits
  for a build;
- index files of this `<root>` and `<build>` that the pointer does not
  name, each under its own write lock, asked for without waiting. A build
  holds that lock from before its file has its name until the pointer
  names it (step 3), so a file somebody is putting in place is never
  taken; a file whose lock is busy is left for the next sweep;
- for another `<build>`, and for the fixed-name index of older versions:
  the index file, its pointer and its journal, when the index file was
  last written more than 7 days ago, under its write lock. A version that
  is still in use writes its index at every refresh, so its files stay.
  The temporaries of older versions (`.kb-rebuild-*`, `.kb-verify-*`,
  `.kb-copy-*`, `.kb-shape-*`), which can be as large as the index and
  which nobody else removes once every process has updated, go by the
  same 7 days;
- the journal of an index file that is gone: no file gets that name
  again, so nothing will read it.

## Taking over a sibling work tree's index (#1357)

A linked work tree has its own Git directory, so it starts with no index,
and a build takes as long as the KB is large (79 s on the field KB). The
other work trees of the repository usually have one. A command that would
build because the pointer names no file now takes a sibling's over first,
under the build lock: a copy of its bytes into a temporary, brought to
this tree by a refresh, and put in place by steps 3 to 5. It is one more
builder; the sibling's file is never written, renamed or unlinked.

**Where it looks.** `<common>/writfold/` and
`<common>/worktrees/<name>/writfold/`, where `<common>` is this work
tree's common Git directory. `commondir` is believed only when it names
the directory two above a `worktrees/<name>` Git directory. A candidate is
a pointer of this `<root>` and `<build>`, a plain file, whose line is a
bare index file name of a plain file in the same directory. Below
`<common>` no link is followed. Of several, the one at this tree's `HEAD`,
else the one written last.

**The copy.** The sibling's file is opened as a reader (which rolls a dead
writer's journal back into it) and copied under a read transaction, so the
bytes are one committed state. The kernel copies the range, and a file
system that can share blocks does. A sibling that stays busy for the time
a read waits is not taken, nor one in write-ahead-log mode, nor one whose
header does not state its length, nor one whose header or length is not
the same after the copy as before it. The copy is made current only while
the sibling's pointer still names the file copied. Where the build lock
was not granted, the file system's locks are not to be trusted and the
copy is read for damage first.

**To this tree.** Two work trees can differ in a file that no pin shows: a
sparse checkout, a bit that keeps Git from looking at a file, a checkout
filter or line-ending setting of one tree. So every KB file of this tree
is read and compared with the digest the copy holds, and those that differ
are derived again, beside the paths the two pins differ in
(`spec/KbCopy.tla`). The copy is not taken, and the index is built as
before, when its schema or extractor is wrong, when the pin it is at
cannot be compared with this tree's, or when the KB keeps changing.

**The copy is not checked** (#1533). Under the read transaction no writer
of SQLite writes the file, so the copy holds what the sibling's own
commands read there, and its trust is that file's. A check of the copy
could only find damage the file already has, and cost most of a takeover.
The price is that such damage comes with the copy, where a build would not
have had it. A damaged page is met by the first command that reads it and
costs one rebuild (#1223). A table and its SQLite index that disagree, both
well formed, give answers from rows the table does not have, in the
sibling and now in this tree: `kb index verify` compares them (its row
`check sqlite-integrity`) and replaces the index. A build syncs its file
before naming it, so what is left to cause either is a disk or a file
system that loses a write, or damage afterwards. The digests are taken on
up to eight threads. Git's own object IDs cannot stand in for them: what
Git calls clean is what the cases above hide.

**Two commands at once.** The takeover is under the build lock. The second
command in the same new work tree waits for it as for a build and answers
from the index the first put in place. Where the file system has no locks
both copy, each into a temporary of its own, and each pointer swap leaves a
whole index.

**A guard's hook copies nothing; it looks through the sibling's index.** A
takeover in a hook was tried and dropped: the copy and its refresh take
seconds on a large KB. A hook whose rules need only what a hook's view
covers (`run.current`, `saw:…`, `checkpoint.fresh`, `sites.whole`,
`invocation.prepared:…`, `kb.published`, `never`) puts that view (#1285) in
front of the sibling's index instead (`index/lens/borrowed.rs`,
`spec/KbSiblingView.tla`). The sibling is of the same repository, the same
KB root (the pointer's name) and the same schema and extractor. The rows of
an index depend on the paths and bytes of the KB's files and on no setting
of a work tree, so every file of this tree is compared by digest, additions
and removals included, and the view derives those that differ: a file only
the sibling has is not in it. The hook looks at the KB with Git once, after
the reads, and finds no file written and no path come or gone since before
them. In one read transaction on the sibling's file it then reads the pin,
the rows it kept and the pointer; a file that was written, replaced or
removed meanwhile is looked at again. No row is written to either index, so
no check of a copy is owed. A rule that needs another fact is told there is
no index, as before.

The try has one second. One that outlasts it leaves
`sibling-view-slow` in this work tree's `<git dir>/writfold/`: the sibling's
file, the tries of it that failed in a row and when. The next try waits five
seconds, twice as long after each further failure, a minute at most, since
what made it slow (a cold disk, many processes at once) passes. Another file
of the sibling is tried at once, and a try that succeeds or an index put in
place here removes the note. The clock decides only whether the work is
tried, never what is answered.

**What a hook says.** When a hook cannot decide and there is a sibling to
take, its "there is no index yet" also says that `writfold kb brief` takes
it over, how large it is and about how long that takes, and why the hook did
not look through it.

**Room.** A copy that does not fit in the free space of the index
directory, with a quarter of its size (64 MiB at least) for the refresh,
is refused with the error of a build on a full disk, and nothing is built.

## The index of older versions

It is left where it is and never renamed: renaming it would take it from
under the older version's processes, with the hazards above. It is not
copied either: it lived under the unsafe regime and may be damaged in ways
no cheap check finds. The first command of the new version in a work tree
builds its own index once (79 s on the field KB of 9,872 files). With the
build lock, twenty agents started at once after the upgrade make one
build, not twenty: nineteen wait up to 100 s and use the index as soon as
the pointer names it. `index rebuild` always builds, so it is not the
command to give twenty agents: any reading command builds once.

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
- **A crash at every step:** the test binary re-runs itself as a child
  that puts a build in place and aborts after a named step (the build
  locked, the file named, the pointer temporary written, the pointer
  renamed, the old file unlinked), as `tests/gate_faults.rs` does; after
  each, a reading command answers from an index that `index verify` finds
  equal, and the next builder leaves one index file and nothing else.
- **A refresh, and a `stale` save, of a file that was replaced** after it
  was opened: the refresh goes on with the index the pointer names, the
  save is given up and said; neither is an error.
- **The pointer:** missing, empty, a path, a name of another root or build,
  a name of a file that is gone: each is "no index", one build, never an
  error. A pointer read between a swap's steps 4 and 5 opens a file.
- **Two rebuilders** without the build lock: the second waits for the
  write lock of the file the first put in place, and one file is left.
  **Two first builders** without the build lock, in both orders: the
  pointer names a complete file, the other file is whole and readable, and
  a sweep removes it.
- **The build lock:** a second builder waits, builds nothing, and answers
  as soon as the first has put an index in place, while the lock is still
  held; past the bound it is refused with the holder's line; a lock whose
  holder is gone is free.
- **A repair** whose pointer moved under it replaces nothing.
- **The sweep:** an index file whose write lock is held and that no
  pointer names is kept; a free one is removed; with no build lock nothing
  is swept.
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

- 2026-12-24: a work tree without an index takes over a sibling's by copy
  and refresh (#1357), and reads every KB file to find what no pin shows.
- 2026-12-24: from the review of the built change: a hook builds no
  index and waits 500 ms for a builder; the wait for a builder is 100 s
  and its end is an error kind of its own; a pointer that is renamed
  stays although the directory cannot be synced, and the previous file is
  then kept; no lock means gone or damaged, never "could not open";
  older versions' temporaries and the files of a process without the
  build lock go after 7 days.
- 2026-12-24: from the prototype's stress runs: a command that waits for
  the build lock ends its wait when the pointer names a new index (a
  `find` had queued 51 s behind a verify and a rebuild that it did not
  need); every fault of the design that was tried turns a test red (12
  mutants, listed in the pull request of the change).
- 2026-12-24: accepted by the owner, with: ownership of a file is asked
  of the kernel (the build lock, a file's write lock) and never of a
  process id; a repair reads the pointer under its lock; the first build
  without the build lock is stated and tested; the build lock ships with
  this change; a row in the crash table for a builder killed while it
  holds the lock of its own new file.
- 2026-12-24: drafted from #1221 and #1226. Considered and rejected: a lock
  held by the process that renames (cannot protect a reader of the old
  file, nor against an older version that renames); one read transaction
  per process for its whole life (keeps writers from committing for as long
  as any command runs); online backup into the live file (readers wait for
  the whole copy).
