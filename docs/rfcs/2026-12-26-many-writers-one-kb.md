---
rfc: "2026-12-26-many-writers-one-kb"
title: "Many writers, one knowledge base: Writfold commits what it wrote, a run's records are written once, and two machines can hold one run"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/1732"
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Many writers, one knowledge base

A draft. It answers field experience running many agents on one knowledge
base, and the requirement that work continues on another, short-lived
machine. Everything in it was measured or modelled before it was written
down; nothing is built. The drafts beside this file
(`2026-12-26-many-writers-one-kb/`) were run: two TLA+ models with their
mutants and probes, one Lean file, and the scripts of the measurements.

## Summary

Several agents that write one KB get in each other's way in three places,
and in none of them is the write protocol at fault. The work tree is the
channel between writers, because no verb commits. A few records of a run
are rewritten in place or named by what they are about, so two machines
that hold one run meet as Git conflicts, or merge into a state no machine
could have written. And nothing leaves a machine by itself, so a machine
that disappears takes its work along.

This RFC decides five things and declines four.

1. **Writfold commits what it wrote.** In a KB that has a repository of
   its own and says so, each write verb commits exactly the paths of its
   plan, under the write lock. No push. (#1724, the first slice.)
2. **A run's records are files written once, and every fold reads a set.**
   Checkpoint entries and changes of a run's state become create-only
   files. A `done` and a `skip` get a name of their own and the step counts
   once. Receipts that tie on `seq` are decided by the worst outcome. A
   close covers what it saw.
3. **A run's records are never a gate's subject.** A gate whose scope
   covers the KB's `runs/` is stale by its own receipt today.
4. **`kb sync`, and a push by itself where the KB allows it.** Fetch, merge,
   push, never forced, never a rebase. With the allowance a vanished
   machine takes at most the last 60 seconds of writes.
5. **The proposals queue is tracked by default in such a KB**, a claim is
   settled by a record of its own, and one writer curates.

Declined: runs on refs of their own; a branch per open run; a KB without
a checkout; a merge driver over the vocabulary. Taken from the same list:
the commit of a write is built in Git's object store and the branch moves
by compare-and-swap.

Runs stay tracked in the KB's branch, where a plain `git clone` finds them.

## Motivation

### What was measured

Throwaway KBs, v0.6.0-dev.91.7.1, 5 and 10 writers, six rounds each. A
round is a checkpoint, two gate runs, a ticket, an observation, now and
then a `plan advance`, and one touch of something shared: a status change
of one of two shared tickets, a checkpoint in a run all writers know, or an
asset every writer creates under the same ID. Counts, not times
(`measure.py` beside this file).

| | KB in the repository, a worktree each, merged at the end | one shared clone beside the code, `git add -A` | a clone each, pull and push |
|---|---|---|---|
| write verbs refused for a lock or a busy file | 0 | 0 | 0 |
| the second create of one asset ID within one tree, refused with exit 3 as designed (10 writers) | 17 of 26 | 25 of 26 | 19 of 26 |
| entries of a writer's own run lost | 0 | 0 | 0 |
| conflicts on a writer's own run (receipts, observations, plan events, pins, manifest, sidecar) | 0 | 0 | 0 |
| merges or pulls stopped by a conflict (5 writers; 10 writers) | 4 of 5; 9 of 10 | | 12 of 32; 85 of 118 |
| on `checkpoint.md` of a run two writers hold | 3; 7 | | 8; 37 |
| on one asset ID created twice | 3; 8 | | 4; 43 |
| on a status change of one ticket | 1; 3 | | 0; 5 |
| commits that held another writer's files | | 22 of 23; 46 of 50 (148; 331 files) | |
| `git pull --rebase` refused (dirty tree, `index.lock`, HEAD moved) | | 10 of 20; 20 of 40 | |
| pushes rejected and retried; syncs given up after six tries | | | 12, 0; 84, 6 |
| write verbs that answered exit 2 after a write that was made | 0 | 0; 38 of about 415 | 0 |
| a gate with scope `**`, stale by its own receipt | 30 of 30; 60 of 60 | 0 (the code is another repository) | 30 of 30; 60 of 60 |
| longest wait for the write lock | none (a lock per work tree) | 1.1 s (median of a checkpoint 155 ms against 70) | none |

A conflict settled in a hurry, by keeping one side, kept 2 of 16 entries of
the shared run.

Two machines on one run, rehearsed by hand. Machine A starts a run, closes
a step, passes a gate, pushes; goes on (a second note, the next step, an
observation, a queued proposal) and does not push. A fresh clone on B:
`kb resume` names the run, the step and the gate's standing as they were
pushed, and `resume --packet` is complete, from tracked files alone. What
A did after its push is not there: the note, the step, the observation,
the proposal queued under the Git directory, the gate's output tails. B
goes on and pushes. When A comes back, its pull stops on `checkpoint.md`
and on `plan/done-<step>.json` (add/add), and until somebody edits both by
hand nothing of A's reaches the remote.

Three more cases, each tested: a run closed on both machines a second apart
conflicts in the sidecar; a run closed on one machine while the other adds
an entry merges cleanly into a closed run that holds an entry its close
never saw, which no single machine can write (`checkpoint` refuses a closed
run); and two receipts of one gate from two machines carry the same `seq`,
so the name decides between them, and the name starts with a wall clock.

### Four causes that field experience names, held against this code

1. *Run records beside domain knowledge cause the contention.* Not as
   stated. A writer's own run never collided. What holds: no verb commits
   (`crates/writfold-kb/src/write/mod.rs`, "committing is the user's (or
   agent's) step"), so in a shared clone every writer's `git add -A` takes
   the others' files; and in a repository that holds its KB, a gate with a
   wide scope sees the KB's own writes.
2. *Records rewritten in place.* Holds. `checkpoint.md` is extended by a
   replace (`write/run.rs`), the run's state is rewritten in the sidecar
   (`write/sidecar.rs`), `status --set` rewrites `status` and `updated`
   (`write/status.rs`), and authored records are edited in place by
   `write/lifecycle.rs`, `write/decide.rs` (a decision's fields and its
   log), `proposal/alias_accept.rs` (aliases) and `deliver/evaluate.rs` (a
   delivery's rendering). One part of it
   does not hold: an `updated:` line does not always conflict. A status verb
   against a hand edit elsewhere in the file merges; two status verbs with
   the same word on the same day merge; they conflict with different words
   or on different days.
3. *The work tree is written instead of Git's objects.* True as a
   description. The harm is the missing commit. Git's own partial commit
   under the write lock ends it, with a checkout in place.
4. *Workers write canonical records directly.* Within one tree the write
   protocol refuses the second create of an ID (exit 3). Across branches
   Git reports add/add. Both are seen. Two branches that create one asset
   with equal arguments merge silently, because the bytes are equal. Two
   names for one thing is real, and no layout of files prevents it.

One suggestion from the same experience would have broken an invariant:
to treat `plan/done-*.json` as free of conflicts. A `done` is named by its step on purpose
(`plan/event.rs`, `done-<step>.json`): `spec/RunGraph.tla` holds
`OneDonePerNode` by that name, and its mutant `TimeNamedDone` shows what a
unique name does while the fold counts files. Two machines that close one
step therefore conflict today, by design, and the design leaves the
conflict to the operator. Section 2 changes the fold, and only then the
name.

### What lives on one machine only

| What | Where | When the machine is gone |
|---|---|---|
| the index | `<git dir>/writfold/kb-index-*` | rebuilt |
| locks, the staging folder | `<git dir>/writfold/` | nothing |
| current-run pointers | `current-run`, `current-run.d/` | `resume` takes the newest open run and says how it chose; `--here` binds again |
| marks, the guard's log, the session ledger, the attempts ledger | `<git dir>/writfold/` | lost with the session they belonged to; a new session starts its own |
| uncommitted KB files, unpushed commits | the work tree, the branch | **missed**: everything since the last commit and push made by hand |
| the proposals queue (the default place) | `<git dir>/writfold/proposals/` | **missed**: a claim that was queued and not accepted |
| hook drafts | `<git dir>/writfold/drafts/` | **missed**: what the session last said, not yet confirmed as a checkpoint |
| a gate's output tails and artifacts | `<git dir>/writfold/gates/` | a pass loses nothing (the receipt has the digests); a failure loses its reason, and the next machine runs the gate again. Retained evidence is tracked (`runs/<run>/evidence/`) |
| report drafts about the tool | `<git dir>/writfold/reports/` | lost; they are about the tool, not the project |
| a session's journal | the harness's own folder | private, never in the KB; what a continuation needs is in the run |
| the sidecar's `worktree` | tracked, `runs/<run>/writfold-run.json` | wrong on every other machine: a path of the machine that made the run |

The three rows marked missed are findings. Section 4 answers the first,
section 5 the second, and the third is answered in section 4 without
publishing a session's words.

## Behaviour

### 1. Writfold commits what it wrote

A tracked file at the KB's root:

```toml
schema = "writfold-kb/1"
commit = "each-write"     # or "none"
sign = false              # true: the KB's commits are signed
push = "never"            # or "after-write", section 4
proposals = "tracked"     # or "local", section 5
```

`kb init` writes it with `commit = "each-write"` when it makes a KB in a
repository that had no commit and no other file. It is never written by
itself into a repository that also holds code, and below a repository's
root it is refused by `kb lint` and read as `none`: a commit per write
there would land on a person's branch and move HEAD under a rebase, a
bisect or a running gate.

With it, a write verb ends like this:

```text
# note: committed 3f2a91c kb: checkpoint run-20261226T224923Z-e07fc8
```

and where the commit could not be made:

```text
# note: written, not committed: signing did not answer; next: writfold kb sync
```

The commit is built without the shared index and touches nothing shared
before the commit object stands. Three steps under the KB write lock,
each of which can stop:

1. **Build.** The commit object, from the branch's tip, the plan's paths
   and the bytes the verb wrote (one `git fast-import`, onto a local ref
   `refs/writfold/pending/<id>`).
2. **Index.** The shared index gets the plan's entries.
3. **Ref.** One ref transaction moves the branch from that tip to the
   commit and removes the pending ref. If the branch moved meanwhile,
   nothing moves; the verb builds again, at most three times, then takes
   its entries out of the index and gives up.

All through the one place a Git is started, with no hook (`update-ref`
runs `reference-transaction`, so the hooks folder stays off and hooks from
the configuration are switched off by name), no editor, no terminal prompt
and a bound of 10 seconds, as the harness's commit has them
([commit from the session](2026-12-22-commit-from-the-session.md)); one
function in `writfold-runtime` serves both. The first draft of this section used Git's
partial commit, `git add -- PATHS` and `git commit -- PATHS`. Run against
Git, a commit given up after `git add` leaves the path staged and the
person's next commit takes it; a staged rename of a path the verb creates
is undone without a word; and it stats every tracked file (668 ms a write
at 49,980 files, against 71 ms for the three steps above).

The author is the operator's Git identity. The subject is `kb: <verb>
<id>`, with the trailers `Writfold-Verb`, `Writfold-Run`,
`Writfold-Session` and, once the author's fact exists (#1713),
`Writfold-Author` with its kind; no word of a note or a prompt. The commit is not signed unless the KB says
`sign = true`: a signature made unattended over a model's words says more
than is true.

A plan is committed only when every path of it is Git's to commit here
and only ours: a path with a staged change of the operator's, a replaced
path with open changes, an ignored path and a path inside another
repository each make the whole plan `written, not committed`, said once
with the reason, named by `kb lint` and `brief`, never forced and never
tried again. Nothing is committed during a merge, a rebase, a cherry-pick,
a revert or a bisect (the markers are read in the work tree's own Git
directory), or on a detached HEAD.

**The whole and the part.** The records store owes each record whole: a
reader, or a process stopped at any step, sees a file's old bytes or its
new bytes. A plan of several files it owes as a prefix: after a stop the
files before it are there and the others are not. After a stop no new
content is written by anybody: no later verb finishes another verb's
plan. A later KB verb may commit records that an earlier, judged verb had
already written, under the KB's own switch, and the commit's message says
that they are a part of an unfinished write. A reader of such a plan must
see it as a part and not as the whole. Each kind of plan with more than
one file was read as a part with the released binary: the receipts of a
`deliver evaluate`, the statements of a `gate set-aside`, the rows of a
checklist's covers and the evidence of a `gate run` (written before its
receipt) withhold and do not mislead; a folder is moved into place in one
step. Two mislead. A `plan set` stopped between two splices reads as a
whole plan of fewer steps (#1812): the pin is its first file and names the
splices it covers, so the order is right and the fold must read it. A
`checkpoint --artifact` stopped before its entry leaves an artifact row
that names a checkpoint which is not there: with entries as files (step 5
of the rollout) the entry holds its artifacts and the plan is one file.

Before a verb publishes, it notes its plan under the Git directory: the
verb, run, session and author, the branch, and each path's digest. The
next write verb commits what a note names, by the same three steps, when
the same branch is checked out and the paths hold the noted bytes, under
the message of the write that was left; otherwise it marks the note once
and leaves it. The full list, each case with the Git run that shows it, is
in #1724.

### 2. A run's records are written once, and a fold reads a set

The rule, in one sentence: **a record that closes or counts one thing
carries that thing's key in its bytes and has a name of its own, and the
fold counts keys, never files.** It is what `plan/` already does for
splices and snapshots, taken to the records two machines can both write.

| Record | Today | After |
|---|---|---|
| a checkpoint entry | appended to `runs/<run>/checkpoint.md` by a replace | `runs/<run>/checkpoints/<UTC>-<6 hex>.md`, create-only, the entry's bytes as they are today |
| a run's state | rewritten in `writfold-run.json` | `runs/<run>/state/<UTC>-<6 hex>.json` (`writfold-run-state/1`), create-only: `to` (closed or open), the note, who, what it closed over, `saw` (the names of the run's files its writer had) |
| the sidecar | rewritten; holds the work tree's path | written once with the run; no path of a machine (the binding of a run to a work tree is local, beside the pointers) |
| a `done`, a `skip` | `plan/done-<step>.json`, one name per step | `plan/done-<step>~<8 hex of its bytes>.json`; a step is done when some valid `done` names it and counts once |
| a gate receipt | `seq` one more than the highest in this tree; the order is (seq, name) | the same file; among the receipts with the highest `seq` the worst outcome decides |

What a user sees:

- `kb resume`, `timeline` and `brief` show the entries of `checkpoint.md`
  first (runs made before this change keep theirs, and their citations
  keep pointing at it) and then the entry files in the order of their
  names. Nothing else changes in their output.
- `plan status` on a step two machines closed:
  `step work#1/check [done] 2 records` with both under it. A step is
  `!stale` when every record of it is.
- A run closed on one machine while another went on reads
  `[closed] !unseen:2` with the two records named, in `runs`, `resume` and
  `brief`. `status RUN --set closed` again closes over them; `--set open`
  opens it. A run that one machine closed and another, not having seen the
  close, reopened or never closed reads `open`.
- A gate that failed on one machine and passed on the other for the same
  bytes, neither having seen the other's receipt, reads `failed` with both
  receipts named, until one more run on a machine that has both.
- A pull between two machines that hold one run does not stop on any file
  of the run.

Not changed here: status changes of tickets, decisions and investigations,
and an asset's fields, stay rewrites of an authored file. Two writers that
set one ticket to two different words disagree, and Git says so. The
rounds of `plan again`, premise adoptions and splices are named by a count
today and follow the same rule in an issue of their own, each with its own
model (`spec/Loop.tla` rests on the name for its bound).

### 3. A run's records are never a gate's subject

A receipt cannot be among the bytes it judges: its digest would have to
contain itself. So where the subject is a checkout of the KB's repository,
the paths under the KB's `runs/` are outside every scope. `policy --paths
GATE` and the receipt say so (`left out: the run's records`). A scope that
names `runs/` by itself is a `kb lint` error. The KB's other folders stay
in: a gate may judge records. Digests of scopes that never covered `runs/`
do not change; the ones that did were never satisfied.

### 4. `kb sync`, and a push by itself

```text
writfold kb sync [--quiet]
sync complete: pulled 4 commits, pushed 7 to origin/main @<git dir>
```

It fetches the branch's upstream, merges it when it has commits this clone
lacks (a merge, never a rebase: marks and `--at COMMIT` name commits),
looks at what the push would publish, and pushes, never forced. It runs
under a lock of its own; a second sync that finds it held does nothing.
The merge runs under the KB write lock, so no verb is in the middle of a
plan. It stops, and says where, on a conflict (the merge is aborted,
nothing is resolved for anybody), on a file with uncommitted changes that
the merge would touch, and on a rejected push after three tries.

With `push = "after-write"` a sync is started by itself: after a
checkpoint, a plan event and a change of a run's state; by the stop,
session-end and pre-compact hooks; and by any other write once the last
good push is older than 60 seconds. "Started" is one child process that
ends after one sync; the verb or hook does not wait for it. Whatever the
last sync left is in one local file and is the last line of every verb
until it is gone:

```text
# coverage=complete ... sync=behind:3 oldest=4m
# coverage=complete ... sync=stopped:conflict runs/<run>/... next: writfold kb sync
# coverage=complete ... sync=held:secret ktlo/2026/abc-1.md:14 next: writfold kb sync --publish 3f2a91c
```

**What may go out by itself.** Everything a write verb committed, and
nothing else: a commit made by hand is pushed too, since it is on the
branch, but Writfold stages nothing a person wrote. Before a push the
lines the new commits add are read by the secret finder the reports use
(`report/secret.rs`: a value this machine knows, a key block, a token by
its shape). A hit holds the push, not the commit, and names file and line;
`kb sync --publish COMMIT` is the operator's word for that commit. The
delivery rules do not apply: a KB's own remote is not a delivery.

**Drafts.** A hook's draft holds a session's words and stays where it is.
At a stop, a session end and before a compaction the hook files, in the
session's run, one entry of facts Writfold has itself: the session, the
step, each gate's standing, the subject's commit, and that a draft of so
many characters is kept on this machine. No word of the model. A KB may
say `drafts = "tracked"`; then the draft's text is the entry.

**Lost at most**, when a machine disappears without warning:

| | lost at most |
|---|---|
| today | everything since the last commit and push made by hand |
| `commit = "each-write"`, `push = "never"` | every commit not pushed; counted in `brief` and by `kb.published` |
| `push = "after-write"`, the remote reachable | the writes of the last 60 seconds that are neither a checkpoint, a plan event nor a change of state, and a push in flight; nothing when the machine was idle |
| the same, the remote not reachable | as `never`, for as long as it lasts, and every verb says so |

A machine that comes back with commits it never pushed syncs like any
other: its records are files of their own, so the merge is a union.

**No daemon.** A sync is started by a write verb or by a hook, and there
is no promise when neither runs: then nothing was written either. A verb
pays one process start for it and no wait.

### 5. Claims

The tracked queue exists: `propose --tracked` writes
`.writfold/proposals/<call's digest>-<session8>.json`, a file per proposer,
and readers fold the copies of one call into one pending proposal
(`proposal/store.rs`). A file there does not move the policy's identity
(tested). What changes:

- `proposals = "tracked"` in `.writfold/kb.toml` makes tracked the default
  (the marker file `.tracked` does this today), and `kb init` writes it
  where it writes `commit = "each-write"`.
- The form follows the author's fact, which
  [its own RFC](https://github.com/writfold-dev/writfold/issues/1713)
  defines and this one takes: the file named by the call's digest holds
  the call only; each act of proposing is a create-only file beside it
  (`<call's digest>.by-<8 hex>.json`) with its `author` (`kind`: model, operator or unwitnessed; `witness`;
  session, agent, model), its run and its time. The same call by an
  operator and by a model is one proposal said twice. No path outside the
  KB and no text of a prompt is in either file.
- Accepting and dropping leave a record: `.writfold/proposals/<call's
  digest>.settled-<8 hex>.json` with the outcome and the acceptor's `author`. No
  file is removed by a verb; `proposals` lists the calls without one. A
  claim is never accepted by the session that made it unless the acceptor
  is the operator.
- `kb find` and `kb context` show a pending claim whose call names or
  links the record asked for, as a row flagged `!proposed`, after the
  records and never among them.
- A worker still writes with `record`. The queue is for what it found
  beside its task and for what it may not decide. One writer at a time
  curates: `proposals accept` replays the call through `record`, which
  refuses a stale citation and an ID that exists.

### What an existing setup can notice

Nothing, until `.writfold/kb.toml` exists. With it: commits by Writfold in
the KB's history; nobody runs `git add` in the KB. After the release that
changes the records: new runs have `checkpoints/` and `state/` and no
`checkpoint.md`; an older binary reads such a run as it reads an unknown
state (see Compatibility).

## Proof obligations

House order: the models and laws first, then the kernels, then the wiring.

**Models** (drafts beside this file; they move to `spec/` with rows in
`bounded.toml` when their step is built).

The planned `spec/KbCommit.tla`, drafted as
[`KbCommit.tla`](2026-12-26-many-writers-one-kb/KbCommit.tla): the commit of
a write. Two writers in one clone, two plans of two files each, two
crashes, a commit that can be given up at build, index or ref, recovery by
the same steps with the same stops, and an operator who has an entry
staged, an open edit and a staged change to a path one plan writes, and
who commits the index once at any moment. 92,132 distinct states, no
error.

| Property | Says |
|---|---|
| `CommitHoldsOnePlan` | a commit of Writfold's holds files of one plan and nothing else: all of it, or the files before a stop, and then it says it is a part; only a recovery commits a part |
| `NothingWrittenLater` | a file is in the work tree only by the verb whose plan it is: nobody writes the rest of a cut plan |
| `OperatorKept` | no commit of Writfold's holds a path of the operator's, and what the operator staged stays staged until the operator commits it |
| `IndexOnlyInWindow` | an entry of ours is in the shared index only between the index step and the ref step, never after a give-up |
| `NothingLeftUnnoted` | a published file that is not committed is named in a note |
| `CleanAfterVerb` | after a verb that gave nothing up, what is uncommitted is a plan that is also theirs |
| `LeftIsTrue`, `CommittedOnce` | only such a plan is ever left; no file of ours is committed twice |

| Mutant | Fails |
|---|---|
| `StageFirst`: the shared index first and the commit after (`git add`, then `git commit`) | `IndexOnlyInWindow` |
| `NoLook`: a path that is also theirs is committed | `OperatorKept` |
| `PartUnmarked`: a part committed with the words of a whole write | `CommitHoldsOnePlan` |
| `PartFinished`: the verb that finds a cut plan writes the rest | `NothingWrittenLater` |
| `AddAll`, `CommitIndex`: `git add -A`; a commit of the whole index | `OperatorKept` |
| `NoteAfterPublish`, `UnnoteFirst` | `NothingLeftUnnoted` |
| `NoRecovery` | `CleanAfterVerb` |
| `NoLockAddAll`: writers as they are today | `CommitHoldsOnePlan` |

Three probes are reachable and are honest outcomes: the operator's commit
takes a file of ours in the window between index and ref (with its right
bytes; the verb then finds it in HEAD), a plan that is also theirs is left
for good, and a part is committed. Not modelled: the bytes of a file, a
second branch, an ignored path (each a field of the note and a reason to
leave a plan).

The planned `spec/KbUnion.tla`, drafted as
[`KbUnion.tla`](2026-12-26-many-writers-one-kb/KbUnion.tla): two machines on
one run and one KB with a remote, a
curator, and a machine that vanishes at any step: two records each, a
push after at most two, one vanish. 1,199,081 distinct states, no error.
Three records each has not been run to its end.

| Property | Says |
|---|---|
| `OrderFree` | two places that hold the same files give the same standing, however the files arrived |
| `StepCountsOnce`, `RecordOnce` | a step and a call count once |
| `NeverBlocked` | no name carries different bytes in two places: no pull is refused |
| `FailNotHidden` | a failure about the present bytes that nothing later answered is not read as a pass |
| `CloseCovers` | a run reads closed only when a deciding close saw every record of the run |
| `Accounted` | a record is on the remote, on a machine, or was on a machine that vanished before its push |
| `LossBounded` | a vanished machine takes at most the push bound |
| `OriginOnlyGrows` | the remote never loses a record |

Its mutants are today's behaviours and the proposals that were declined:

| Mutant | What it stands for | Violates |
|---|---|---|
| `NodeNamedDone` | today: a `done` named by its step alone | `NeverBlocked` |
| `CountDoneFiles` | unique names for `done` with today's fold | `StepCountsOnce` |
| `LastStateWins` | the last change of state to arrive decides | `OrderFree` |
| `LastReceiptWins` | the last receipt to arrive decides | `OrderFree` |
| `NameBreaksTie` | today: the receipt order (seq, name) on a tie | `FailNotHidden` |
| `CloseIgnoresLater` | today: a closed run is closed whatever arrived | `CloseCovers` |
| `OursOnConflict` | today: entries in one rewritten file, a conflict settled by keeping one side | `OriginOnlyGrows` |
| `NoPushBound` | nothing makes a machine push | `LossBounded` |
| `RecordByAcceptor` | a call's record named by who accepted it | `RecordOnce` |

Probes, each reachable: a run that reads `closed-unseen`; a step done on
both machines as two files and one step; two curators that accept one call
on two machines, which is one name with two contents and a refused pull
(so: one curator at a time, and Git says it when there were two).

**Laws** (`Union.lean` beside this file, plain Lean, checked with Lean
4.35; it becomes `proofs/Calculus/Union.lean`): `union_comm`, `union_idem`,
`union_grows` for any fold that reads membership; `done_stays`,
`done_counts_once`; `fail_not_hidden`, `later_decides` (a receipt written
after its writer saw every other one is the only one that decides);
`closed_not_open`, `unseen_record_not_closed`, `unseen_opening_opens`;
`recorded_stays`. Three mutants of the definitions each break a theorem
(`check.sh lean`).

**Kernels**, each written with its theorems before it is wired:

- `writfold_core::plan`: the done set is the steps some valid `done`
  names. Changes `plan::current`'s input, not its rule. Theorems:
  `done_counts_once`, `done_stays`; the existing ones restated over the
  set of steps.
- `writfold_core::order`: `newest` becomes `deciding` (the receipts of the
  highest `seq`) with `worst` over them. `newest_is_max` is replaced by
  `fail_not_hidden` and `later_decides`; `order_total`, `order_seq_first`
  and `order_clock_free` stay. Statements take the same order.
- `writfold_core::runs`: `state_of(changes, records) -> Open | Closed |
  ClosedUnseen(n)`. Theorems: the three of the state fold. `runs::keyed`
  counts a `ClosedUnseen` run as closed.
- `writfold_core::gate::scope`: a path under the KB's `runs/` is outside
  the universe of a subject that is a checkout of the KB. One theorem
  (`run_records_never_subject`) and one mutant.
- Mutants: count files; the last arrival decides; ignore `saw`; keep
  `runs/` in scope. Each must break one theorem above.

**Existing models and laws that change.**

- `spec/RunGraph.tla`: `Name` of a `done` and a `skip` gets the bytes'
  digest; `OneDonePerNode` becomes `StepCountsOnce` over the fold; the
  mutant `TimeNamedDone` goes and `CountDoneFiles` comes; `Merge` keeps its
  guard for every other name. `DonePrefix` still fails across clones (its
  probe says so today).
- `spec/RunKey.tla`: a close and a reopen are create-only files, no longer
  a replace of the sidecar; its invariants are about one clone and hold as
  they are; the probe `MergeTwoReopened` stays.
- `spec/KbWrite.tla`: unchanged. Its appenders stand for a front-matter
  change; the checkpoint no longer is one. The planned `KbCommit.tla` is the model of
  the steps after it.
- `spec/KbHookRead.tla`, `spec/KbRefresh.tla`, `spec/KbSiblingView.tla`:
  unchanged. A commit moves HEAD, which a reader observes as it observes
  any change; no file's bytes change by a commit.
- `proofs/Calculus/Entity.lean` and `laws/laws.toml`: the kind
  `checkpoint` leaves the sort `run` (rewritten) for a create-only sort;
  `writfold-run-state/1` joins it; `writfold-kb/1` joins `definition`; the
  sort `run` is written once. `docs/writfold/entities.md` is generated
  from them.
- [Order statements without a clock](2026-11-20-statement-order-without-clock.md):
  amended by the tie rule.

**Tested and unproved:** the Git commands, the marker files, the signing
bound, the child process of a sync, the secret finder over a diff, the
readers of the new files, the migration.

**Referent.** `committed <commit>`: the commit of this clone's branch that
holds the verb's paths. `sync=behind:<n>`: commits of this branch not on
its upstream as last fetched or pushed, the resolver `kb.published`
already uses. `!unseen:<n>`: records of the run not named in `saw` of any
deciding close.

**Universe.** A sync publishes the commits of the checked-out branch. What
it does not look at: stashes, other branches, ignored files (as
`published` declares them out).

**Site.** A commit is decided at the write protocol's end; when it cannot
be made the write stands and the note says why. A sync that cannot decide
(no upstream, a remote that does not answer) says `sync=unknown` and
pushes nothing.

## Design

### Where each part lands

Core works alone under Claude Code's hooks; the harness depends on Core
and never the other way. For each part: what another harness that uses
Core gets.

| Part | Lands in | Another harness on Core |
|---|---|---|
| the commit of a write | Core (`writfold-kb` write protocol, `writfold-runtime` Git) | has it: it is in the verb |
| the records written once and their folds | Core (kernels, readers) | has it |
| a gate's scope without the run's records | Core | has it |
| a run taken from the shared pointer is named or refused (#1718) | Core | has it. Today it believes its runs are apart and they are not |
| a session's marker (`WRITFOLD_SESSION`) | the harness exports it; Core reads it | must export it; without one Core asks for `--run` and does not guess |
| `kb sync` and its triggers in the write verbs | Core | has it whenever it calls a write verb |
| the triggers in the stop, session-end and pre-compact hooks | Core's hook verbs | has them if it calls the hooks; if not, the verbs' own trigger and the 60 seconds remain |
| a push from outside a sandbox | the harness's host calls Core's sync | must build it: a harness that runs verbs where the network is closed gets `sync=unknown` and `sync=behind:<n>` on every verb, so it cannot believe it pushed |
| the fact entry at a stop | Core's hook verbs | as the hooks |
| the author of a claim and of a settlement | the type in Core, the witness from the harness (the author-fact RFC) | reads as `unwitnessed` unless it vouches, never as operator |
| curation | Core (`proposals accept`), any one writer | has it |
| a session's journal | the harness, local | not in the KB at all |

The harness's `commit` tool and its planned `vcs` primitive
(`commit`, `integrate`, trees, done by the host) and Core's commit and
sync are one mechanism: the functions live in `writfold-runtime` and both
call them. Advancing a ref is Git's own compare-and-swap in each case: a
commit names its parent, a merge its two, and a push that is not forced
fails when the remote moved.

### The state of a run, as a fold

A change names in `saw` the run's files its writer had, the earlier
changes among them. The changes that no other change saw decide. One of
them an opening: open. All of them closes: closed, and `!unseen` counts
the run's records in none of their `saw`. No clock is read. A run of 300
files costs a close of about 12 KiB once.

### Many small files

Counted on generated KBs with v0.6.0-dev.91.7.2 (`perf.py` beside this
file; 4 cores, a busy machine; work first, time second).

Each cell: milliseconds (median), then files and folders opened by the
call and the Git processes it starts.

| Call | Git starts | 64 files | 3,034 files | 19,984 files, 566 runs | 49,984 files, 1,566 runs |
|---|---|---|---|---|---|
| index cold (a `brief` after the index is deleted) | 4 | 54; 224 | 567; 210 | 3,223; 12,637 | 8,637; 34,622 |
| `brief`, index warm | 2 | 26; 123 | 38; 116 | 122; 5,761 | 233; 15,755 |
| `find`, a short phrase | 1 | 35; 89 | 35; 66 | 117; 3,458 | 251; 9,451 |
| `plan status` | 3 | 36; 152 | 47; 145 | 157; 3,526 | 364; 9,517 |
| hook session-start | 9 | 76; 382 | 114; 375 | 404; 5,991 | 896; 15,985 |
| hook pre-tool-use (no rule), hook stop | 0 | 12; 0 | 12; 0 | 8; 0 | 4; 0 |
| `checkpoint` (an entry written, 6 syncs) | 4 | 54; 251 | 68; 251 | 274; 13,820 | 519; 37,822 |
| `gate run` (a receipt written, 8 syncs) | 15 | 119; 632 | 173; 590 | 781; 24,296 | 1,607; 66,254 |
| `git status` by itself | | 11; 58 | 10; 58 | 66; 3,454 | 123; 9,451 |
| `git add` and `git commit` of a write's paths (the first draft; 668 ms and 58,050 stat calls at 49,980 files on a busier machine, with `git add -N`) | 2 | 32 | 41 | 103 | 165 |
| the commit of a write as designed: `fast-import`, the shared index, one ref transaction (as a shell script of 6 starts, 3 of them needed) | 3 | 33 | | | 71 |
| `git clone` from a local path, with checkout | | 53 | 741 | 611 | 1,132 |

Writers side by side in one clone, each a checkpoint and a gate run, four
rounds (median and longest, milliseconds):

| | 64 files | 3,034 files | 19,984 files | 49,984 files |
|---|---|---|---|---|
| `checkpoint`, 1 writer | 50; 54 | 70; 79 | 331; 432 | 1,071; 1,150 |
| 5 writers | 74; 229 | 104; 386 | 812; 1,738 | 1,523; 2,480 |
| 10 writers | 158; 1,090 | 502; 1,106 | 1,220; 2,224 | 2,885; 5,065 |
| `gate run`, 1 writer | 97; 139 | 184; 192 | 732; 840 | 2,508; 3,271 |
| 5 writers | 120; 313 | 252; 979 | 1,846; 2,868 | 3,364; 5,670 |
| 10 writers | 317; 1,193 | 624; 1,321 | 2,651; 3,941 | 5,996; 10,282 |

What the steps of this RFC cost against it:

| Step | Cost | Could it be faster than today |
|---|---|---|
| the commit of a write | 2 Git starts a write, under the write lock | by itself slower by those two; with the status asked differently (below) a write does less than today |
| checkpoint entries as files | one file more for each entry after the first; the same bytes | the same; an entry no longer rewrites a growing file |
| changes of state as files | one small file a close | the same |
| `done` with a name of its own | none | the same |
| the tie rule, the scope | none | the same |
| a sync | one process start a trigger, no wait; a fetch, a merge and a push in the child | not on a hot path |
| claims shown by `find` | reads the queue's folder | bounded by the queue |

What the counts say:

- **The work grows with the folders in the work tree, and Git does it.**
  Writfold asks `git status` for every untracked file (`git/kb.rs`), so
  Git opens every folder: 9,451 at 49,984 files. A verb asks one to seven
  times: `find` once (9,451 opens), `checkpoint` four times (37,822),
  `gate run` seven (66,254). Beside that, `brief` opens four files for
  each run, closed or not, and `kb runs` thirty (47,031 opens, 903 ms).
- **Ten writers in one clone of the 19,984-file KB are refused their own
  run.** Of 80 writes (a checkpoint and a gate run each, four rounds), 17
  in one run of the workload and 35 in another were refused with `no run
  <id> in the KB`, the run being the writer's own, made a moment before
  and on disk; 36 and 24 more answered exit 2 after a write that was made
  (#1720). The index was behind and the verb believed it. Nothing was
  lost: the refused writes were not made. None of this appears on the
  small KB. It is a fault of its own (#1772), and a reason the walk has to
  become cheap before ten writers share a large clone.
- **A file per entry adds a folder per run** (`checkpoints/`), and
  `state/` one more for a run that was closed. A run has six folders
  today, so that walk grows by a sixth to a third. Not acceptable by
  itself; with either of the next two it does not matter.
- **Git's untracked cache** takes the walk away for a status that does not
  list every untracked file: 9,443 opens and 247 ms became 32 and 102 ms.
  Writfold's status lists them all, so the cache set in the repository
  changed no count (a checkpoint at 19,984 files: 13,965 opens with it,
  13,820 without). The change is in how Writfold asks: folders, and then
  the inside of a folder Git names. A status of tracked files only is 33
  opens and 80 ms.
- **Closed runs out of the work tree** (a sparse checkout that leaves
  them in Git): `git status` 52 opens and 26 ms, `brief` 93 and 58 ms
  (from 15,733 and 238), `find` 52 and 65 ms (from 9,441 and 203), a
  checkpoint 232 and 158 ms (from 37,822 and 519). The index kept its
  rows and still answered `coverage=complete records=48439/48439`. Not
  tested: a cold index in such a checkout, which has to read the closed
  runs from Git's objects. This is the compaction worth having: no record
  is rewritten or folded away, and a clone on a new machine checks out
  3,057 files instead of 49,984.
- **A commit of one entry** at 1,566 runs writes six objects (the file,
  four folders, the commit) and 64 KiB, nearly all of it the `runs/`
  folder's listing with a line for each run. Twenty such commits packed
  to nothing measurable in 184 ms of `git gc`. Ten writers with a write
  every ten seconds each make 60 commits and about 4 MiB a minute until
  something packs them, and Writfold's Git starts switch Git's own
  maintenance off. So the sync's child runs `git maintenance run --auto`
  after its push, and `kb sync` does when called. Folders by month under
  `runs/` would shrink that listing; not proposed, since every citation of
  a run's file would move.
- **The commit of a write is two Git starts more under the write lock**:
  41 ms at 3,034 files, 165 ms at 49,984. That is slower than today by
  itself, and less than one of the four walks a checkpoint already pays.
  The acceptance of #1724 holds it at two starts; the step that changes
  how Writfold asks for status gives back more than it takes.

Budgets belong in each issue's acceptance and are held by the counting
gate (`scripts/kb_counts.py`), which today has no row for a write verb.

### From a clean slate

If only the guarantees had to stay (text in Git as the truth, evidence
bound to bytes, nothing lost), ten agents at once would get this:

- A KB is a repository of its own. A project that wants its KB beside its
  code keeps it as a second work tree of the same clone or as a folder,
  and then commits are a person's.
- Every record a tool writes is a file written once, named by what it is
  about and a digest of its bytes. Standing is a fold over a set of files.
  Only what a person authors (an asset's fields, a decision's text, a
  ticket's body) is a file that is rewritten, by one author at a time, and
  its state changes are records beside it.
- Each write is a commit of its own paths; there is one history; a sync is
  a union.
- The index is derived from a commit and the files that differ from it,
  and reads closed runs from Git's objects, so they need not be in the
  work tree.

The shortest way from here is sections 1 to 5 in that order. What is left
out on purpose: state changes of tickets, decisions and assets as records
beside the file (a format change that belongs to the study of the
canonical records, which runs beside this one), and the index reading
closed runs from Git's objects (worth it only if the counts above say so).

## Compatibility and reversibility

No backward compatibility is owed beyond one command.

- **`writfold kb migrate`** writes `.writfold/kb.toml` after showing what
  it will say (in a repository of the KB's own: `commit = "each-write"`,
  `proposals = "tracked"`, `push = "never"`; elsewhere `commit = "none"`),
  moves each run's work-tree path from the sidecar to the local binding,
  and commits. It rewrites no entry, no receipt and no plan event: runs
  made before keep `checkpoint.md` and their state in the sidecar, and
  the readers take both forms. Citations of old files stay valid.
- **An older binary on a new KB.** It ignores `.writfold/kb.toml` and
  leaves its writes uncommitted, which the next write verb of a newer
  binary does not sweep up (it commits its own notes only): they stay
  dirty and `brief` counts them. It does not see entry files or changes
  of state. Tested with v0.6.0-dev.91.7.2 on a run whose sidecar says a
  state it does not know: it prints the word with `!vocab=unknown`,
  refuses nothing, and writes its checkpoint into `checkpoint.md` there.
  So the newer readers take `checkpoint.md` in any run, and an entry an
  older binary wrote into a run that was closed is a record no close saw:
  the run reads `!unseen:1`, which is what happened. It names a `done` by
  the step alone; a newer binary reads that form too. Nothing an older
  binary writes is lost or read wrongly by a newer one; the older one does
  not see what the newer wrote. One KB, one version, is the advice.
- **Reverting** the switch is one line. Reverting the record forms after
  runs were written in them needs the newer binary to read those runs.

What a user must know: with the switch on, nobody runs `git add` or `git
commit` in the KB; a push by itself is a decision made once in
`.writfold/kb.toml`; two people who curate at once will meet as a Git
conflict; a KB inside a code repository keeps its commits a person's.

## Alternatives

**Runs on refs of their own** (`refs/writfold/runs/<run>`). Out. A plain
`git clone`, `fetch` and `push` carry only branches and tags, so a fresh
machine would need a refspec before it could continue a run, and a forge
that accepts only branches refuses the push. Also lost: the run reviewed
in the pull request with its change; branch protection (such a ref can be
rewritten); a receipt whose ref was never pushed means nothing to a
receiver; and every reader under a hook would read a ref beside the work
tree. `git gc` keeps what a ref reaches, so that alone was no reason. The
middle way exists and is section 2: the branch, and a file of its own for
each write.

**A branch per open run.** Out.

| | all on the KB's branch | a branch per open run |
|---|---|---|
| a plain clone | every run is a folder | every run is a remote-tracking branch; a work tree shows one of them |
| ten open runs | one history, pushes retried when two machines push at once (3 of 43 syncs in the measurement) | ten branches, no retries |
| a review of a change with its run | in a code repository the run is on the change's branch already | the same |
| a run never closed | a folder that `runs --idle` lists | a branch that nobody merges or deletes |
| the index | one tree | one tree per branch, read from Git's objects |

It removes retries that cost little and takes away the folder.

**Writes built in Git's object store, advanced by compare-and-swap,
without a checkout.** Taken for the commit, declined for the write. The
first draft of this RFC declined both and used Git's partial commit; the
runs in #1724 showed what that costs, and the commit is now built in the
object store and the branch moved by compare-and-swap on the tip it was
built on. What the draft feared (a commit built beside the index leaves
`git status` showing each new file as deleted and untracked at once) is
met by the order of the steps: the shared index gets its entries before
the branch moves, and a crash between the two leaves a staged file with
its right bytes and a note. The write itself stays a file in a checkout:
every reader, the person's editor and `git clone` find records as files,
and all three layouts have a checkout. A bare KB on a server would ask
for more, and no layout asks for it.

**A merge driver over the vocabulary.** Out. `.gitattributes` travels with
the repository; the driver's command is local configuration and does not.
A clone without it merges as text and says nothing, and a forge never
runs it. A guarantee that holds only in clones somebody prepared is the
kind this project does not give. The check after a merge is `vocab check`,
which every clone has.

**Per-session files instead of per-entry files** (one file a session
appends to). Fewer files, and safe as long as one session writes on one
machine. It rests on that premise; a file per entry rests on none. Kept
in reserve if the file counts ask for it.

**Doing nothing.** The shared clone keeps working as measured: no write
lost, and nearly every commit a mix of several writers' half-finished
rounds.

## Evidence and tests

- `measure.py` (the three layouts, and the wrapper that stands for
  section 1) becomes a test with ten writers.
- The rehearsal as an acceptance test of sections 2 and 4 together: work
  on A; A vanishes; a fresh clone on B; `kb resume`: the same step, the
  same standing of every gate, nothing counted twice; A comes back with
  commits it never pushed, syncs, and both machines read the same.
- Fault tests at every step of the commit and of a sync.
- The models and the laws above; the counting gate's new rows.

## Rollout

Each step is safe by itself. Placement is the owner's and the curation's;
this is the order, what each needs, and what it would push back. The
tracker is #1732.

| Order | Step | Issue | Size | Needs | Proposed place |
|---|---|---|---|---|---|
| 1 | three faults found on the way: a shared pointer, conflict markers shown as text, exit 2 after a made write | #1718, #1719, #1720 | S each | nothing | v0.6.0-dev.91.7.4 (placed) |
| 1 | a writer refused its own run on a large shared clone | #1772 | S | nothing | v0.6.0-dev.91.7.4, beside #1720 |
| 2 | Writfold commits what it wrote | #1724 | M | no kernel; the planned `KbCommit.tla` moves to `spec/` | a release of its own after v0.6.0-dev.91.7.4 (placed) |
| 3 | the counting gate sees write verbs and folders; Git's walk asked differently | #1781 | M, four small changes | no kernel | performance releases, the gate's rows first; before or beside step 4 |
| 4 | a checkpoint entry is a file of its own | #1774 | M | the sort of `checkpoint` in the laws | rider of v0.6.0-dev.91.8 |
| 4 | a run's records are never a gate's subject | #1773 | S | one law | rider of v0.6.0-dev.91.8 |
| 4 | receipts that tie are decided by the worst outcome | #1777 | S | the order kernel's rule | rider of v0.6.0-dev.91.8 |
| 5 | a `done` with a name of its own, a step counts once | #1775 | M | `RunGraph.tla`, the plan kernel's input | v0.6.0-dev.91.8 if it fits, else the next proof run |
| 5 | a run's state as a fold, no machine's path in the sidecar | #1776 | M | a new fold in `writfold_core::runs` | as #1775 |
| 6 | `kb migrate` | #1783 | S | step 4 | with the first changed record form |
| 7 | `kb sync` | #1778 | M | #1724, #1774 | after the proof run |
| 8 | a push by itself, the bound, the fact entry at a stop | #1779 | M | #1778, the owner's word | after #1778 |
| 9 | the tracked queue, settled records, one curator | #1780 | M | the author's fact (#1713, #1714) | after those |
| | `kb commit` for a KB inside a code repository | #1784 | S | #1724, the owner's word | when wanted |
| | closed runs out of the work tree, a study | #1782 | S | #1781 | when the file counts ask for it |

**What it pushes back.** Nothing in v0.6.0-dev.91.7.2 to 91.7.5 but the
one small fault added to 91.7.4. #1724 takes a release slot between
91.7.4 and the moves, as placed. The proof run of v0.6.0-dev.91.8 gets
three riders that touch laws (one sort, one scope law, one order rule)
and, if they fit, two that touch a model and a kernel each; every rider
makes that run's preparation longer, and the two larger ones are the
first to wait for v0.6.0-dev.95 if 91.8 is full. Without them the
rehearsal of two machines on one run stays red at `done` and at the
close; with only step 4 it is green for everything a second machine
does except closing the same step or the same run. v0.6.0-dev.91.9 and
92 are not touched; steps 7 to 9 come after them or beside them, as the
curation decides.

## Unresolved questions

Owner questions, each with the default this draft assumes.

1. A push by itself: `push = "never"` unless the KB says otherwise, and
   `kb init` never writes `after-write`. Default: yes.
2. Signing: follow the Git configuration, and give the commit up when
   signing does not answer within the bound; `sign = false` for KBs whose
   commits may be unsigned. Default: yes.
3. A run closed on one machine while another went on reads
   `[closed] !unseen:<n>` and counts as closed for a run's key. Default:
   yes. The other choice is to read it as open.
4. A gate that failed and passed on two machines for the same bytes reads
   failed until it is run once more. Default: yes.
5. A secret found in what a push would publish holds the push. Default:
   yes, with the reports' finder as it is.
6. The draft's words stay on the machine and a fact entry travels.
   Default: yes.
7. A KB inside a code repository gets sections 2, 3 and 5 and no commit by
   itself. Default: yes. A `kb commit` verb that commits exactly what
   Writfold wrote, called by a person or an agent, could follow.

Open with other studies: the `vcs` primitive of the harness's verbs (one
mechanism with Core's commit and sync); the canonical records' format
(whether verbs keep writing `updated:`, which conflicts when two verbs
touch one file on different days).

## Decision log

- 2026-12-26: drafted from the measurements and models named above. Left a
  draft: the owner accepts the studies of this round together.
