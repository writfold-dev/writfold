---
rfc: "2026-12-26-one-change-three-stores"
title: "One change over three stores: files, refs and records under one law"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-26
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/1737"
milestone: "v0.6.0-dev.92.1"
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-26-harness-calculus"
---

# RFC: One change over three stores

## Summary

The [harness calculus](2026-12-26-harness-calculus.md) has one operation
that writes what the host owns: `change`. It names cells, the value each
must hold now and the value each gets. This RFC says what that is for the
three stores a session writes, and what a model and a person see of it.

1. **Files.** `edit` learns the three things it cannot do, which is why
   files are written through the shell today: write a whole file over one
   that exists, delete, move. And it takes several files in one call.
2. **Refs.** `commit`, a fast-forward, a merge without conflicts, `adopt`
   and a worktree are each a change of a ref or of a tree. There is no
   tool per Git verb and no rewriting of history.
3. **Records.** What a model writes to the memory
   ([#1713](https://github.com/writfold-dev/writfold/issues/1713)) is a
   change of records. This RFC adds nothing to that design but its law.
4. **One kernel**, `change::admit`, and one statement of what each store's
   writer owes when it is cut off: a ref the whole, a record the whole,
   a plan of several records and a change of several files a prefix. After the host stopped in the middle, the next start writes
   nothing: it says what stands, and finishing is a new change.
5. **Undo.** A change that kept its preimage is undone by a change.

Nothing here is a transaction over files, and the text never says so.

## Motivation

Checked on `origin/main` of 26 December 2026.

| Seen | Where |
|---|---|
| `edit` replaces text and creates a file. It cannot delete, move or write over a file | `apps/writfold-agent/src/provider/tools.rs`, the `edit` definition: "`create` ... never overwrites" |
| So files are written by commands: 13 commands against 23 edits in one session; four scripts that edit files in another | [#1584](https://github.com/writfold-dev/writfold/issues/1584); [session friction](2026-12-24-session-friction.md) |
| A command's writes come back with no digest before and after, and renew no view | `apps/writfold-agent/src/tools/run/inventory.rs`: kind, size, permissions and time, no content |
| Four kernels say "the preimage stands and nothing else moves", each in its own words | `native/splice.rs` (a file), `native/commit.rs` (a branch), `native/fleet.rs` `adopt` (a tree), Core's write of a record |
| A fast-forward needs a free run and a box, three times in one session | [#1313](https://github.com/writfold-dev/writfold/issues/1313) |
| "A host tool for every Git verb" was rejected: each is a way to rewrite history with hooks off | [session friction](2026-12-24-session-friction.md), Alternatives |
| A worktree can be made and not removed | `provider/tools/worktree.rs`: "It removes no worktree" |
| Nothing undoes a change | no code path restores a file |

## Behaviour

### Files

`edit` keeps its name and its three present forms. It gains:

```json
{"path": "src/old.rs", "delete": true}
{"path": "src/old.rs", "move": "src/new.rs"}
{"path": "src/a.rs", "write": "the whole new text"}
{"changes": [
  {"path": "src/a.rs", "before": "fn old(", "after": "fn new("},
  {"path": "src/b.rs", "write": "..."},
  {"path": "src/c.rs", "delete": true},
  {"path": "src/d.rs", "move": "src/e.rs"}]}
```

What must stand, for each:

| Form | Preimage | Why |
|---|---|---|
| `before`, `after` | as [#1584](https://github.com/writfold-dev/writfold/issues/1584): `before` occurs once; a view the agent holds is current; no view is as current; a lost view is never current | the call names every byte it removes |
| `create` | the file is absent | as today |
| `write` | the file is absent, or the agent holds a **current view of the whole file**: it read it whole or wrote it | every byte of the file is replaced, and the call names none of them |
| `delete` | a current view of the whole file | the same |
| `move` | the target is absent; the source is as the host finds it at the decision, and a view of it, if held, is current | no byte changes. The host takes the source's digest at the decision, writes it in the journal's line and compares it at the rename. The target is written first, by a call that fails if the name exists (a link, or a rename that does not replace), and the source is removed after: a plain rename would write over a file that another program made in between, and a move cut off after its first step holds the bytes at both names, never at neither (`move_keeps_bytes`). Across two file systems it is refused |
| `changes` | each of the above, for its file; **no file twice, and a move names two**: its source and its target | a move onto a file another entry writes, or a write of a move's source, is refused whole |

The decision is made once for the whole call, before any write. A refusal
names the first file whose preimage did not stand and why, in #1584's
words, and nothing is written:

```text
refused: src/b.rs was not read whole by you, and `write` replaces all of it; nothing was changed
next: read src/b.rs, or use before/after
```

The result names each file with its digests, and says which kind of
store it was written to:

```text
changed 4 files
  src/a.rs   sha256 1a2b… -> 3c4d…   1 place
  src/b.rs   sha256 5e6f… -> 7a8b…   written whole
  src/c.rs   sha256 9c0d… -> absent
  src/d.rs   -> src/e.rs             moved, bytes unchanged
```

**When it is cut off.** Files have no commit of several at once. The host
writes them in the order named, each by rename where its preimage still
stands. If a file is found not as it was decided on, the change ends
there, whatever the file holds, and the result names what holds the new
value:

```text
changed 2 of 4 files, then stopped: src/c.rs is not as you saw it
  hold the new text: src/a.rs, src/b.rs      not changed: src/c.rs, src/d.rs
next: read src/c.rs, then ask for the two that are left
```

**When the host itself stopped in the middle**, the next start writes
nothing. It reads the journal's open line, which holds the digests of
each file before and after and no bytes, looks at the files, and says in
the session's first row what stands:

```text
a change of 4 files was cut off when this session stopped
  hold the new text: src/a.rs, src/b.rs      as before: src/c.rs, src/d.rs
nothing was finished: ask for the rest if it is still wanted
```

It finishes nothing, because nobody judged the rest in the state the
session wakes in: another branch may be checked out, the mode may be
stricter, a no may have been said, days may have passed. Finishing is a
new call, judged as any other, and it costs one call. The result says
"holds the new text" and never "was written by this change": the bytes
do not say who wrote them. A change of one file is whole, as an edit is
today.

A file found to hold the new text gets the view the call would have
given it, so the next edit of it needs no read: the agent wrote those
bytes, and the digest says they stand. That is no write.

### Undo

Every change keeps the preimage of each file it wrote for the session: a
hard link to the old file, made before the rename, which is one call and
no copy on one file system (a copy where a link cannot be made). The kept
files stay on this machine, ignored files among them, and travel with no
run. `/undo` by the person, and `edit {"undo": N}` by a
model for a call of its own, is a change whose preimages are the values
the call left and whose values are those it found. So an undo is refused
for a file somebody wrote since, and says which. What a call "left" is
what its result or, after a stop, its report named: an undo of a change
that was cut off takes back the files that hold the new text and no
others. Else a person would be left with half a change that can be
neither finished without a new call nor taken back.

Not undone: what a command wrote (it kept no preimage; a child or a
command with a tree of its own is dropped instead), a commit (Git has its
own way, and it is the person's), anything sent.

### Refs

| Tool | Is a change of | Preimage | Not offered |
|---|---|---|---|
| `commit` | a branch's tip, to a commit of the named paths on it | the tip it was planned on | amend |
| `worktree` | a new branch and a new tree | both absent | |
| `worktree` with `"remove": true` | the tree and its registration | the tree holds nothing uncommitted and nothing untracked that is not ignored | removing with changes; deleting the branch |
| `merge` with `"how": "forward"` | a branch's tip, to a commit that is here | the tip is an ancestor of it; no changed file stands in the way ([#1313](https://github.com/writfold-dev/writfold/issues/1313)) | fetch |
| `merge` with `"how": "merge"` | a branch's tip, to a merge commit | Git finds no conflict; the tree is clean in the files it touches | resolving a conflict for the model: it is told the files and merges by hand |
| `merge` with `"from": "agent:main/NAME"` | the parent's files, to the child's | each file the child changed is as it was when the child began (today's `adopt`) | |

`adopt` becomes a form of `merge` and keeps its laws
(`adopt_needs_base`, `adopt_once`). Rebase, cherry-pick, reset and a
forced update are not changes that only move forward. They stay what they
are today: a command outside the sandbox, with the person's yes.
Pushing is `emit` and is not touched here.

The writer is Git, started by the host with hooks and filters inert
(the one Git start, [#1440](https://github.com/writfold-dev/writfold/issues/1440),
[#1674](https://github.com/writfold-dev/writfold/issues/1674)).

What is owed differs by what moves, and the text keeps them apart:

- **A ref alone** (a commit on a branch from named paths, a branch that
  is not checked out moved forward) moves by Git's ref transaction,
  whole. The commit is built first with no ref on it (`commit-tree`), its
  name is written in the journal's line, and then the ref moves from the
  planned tip to it (`update-ref` with the old value). Today `commit`
  runs `git commit`, which names the commit and moves the ref in one
  step, and the plan holds the parent and no name: after a stop there
  would be nothing to look for. The ref's move and the journal's closing
  line are two steps.
  After a stop between them the next start reads the tip: the change
  stands when the planned commit is the tip or an ancestor of the tip
  (somebody committed on top). A reflog may be off or expired and is not
  read. A commit that was made and then reset away cannot be told from
  one never made, and the result says "does not stand", not "was
  refused".
- **A checked-out branch** (a fast-forward or a merge where the session
  stands) is one Git operation over a ref, the index and files. It owes
  neither the whole nor a compared prefix: Git checks once, writes
  files, then moves the ref, and a stop leaves files moved under the old
  ref. It is refused beforehand when a changed file is in the way, and
  after a stop the look names the files that differ from the tip. This
  is the case [#1313](https://github.com/writfold-dev/writfold/issues/1313)
  is about.

The KB's own commits
([#1724](https://github.com/writfold-dev/writfold/issues/1724),
[many writers, one KB](https://github.com/writfold-dev/writfold/pull/1785))
are the same change in the KB's repository: one ref, its preimage the tip
the commit was built on, moved by one ref transaction, holding the files
of exactly one plan.

### Records

A model's write to the memory is designed in
[#1713](https://github.com/writfold-dev/writfold/issues/1713) and
[#1714](https://github.com/writfold-dev/writfold/issues/1714). In this
calculus it is a change of records: a create over absence (a record, a
proposal, a checkpoint line), or a move of a state along its table
(`Calculus.Life`), under Core's lock. Its author is the caller.

**The whole and the part.** The records store owes each record whole: a
reader, or a process stopped at any step, sees a file's old bytes or its
new bytes. A plan of several files it owes as a prefix: after a stop the
files before it are there and the others are not. After a stop no new
content is written by anybody: no later verb finishes another verb's
plan. A later KB verb may commit records that an earlier, judged verb had
already written, under the KB's own switch, and the commit's message says
that they are a part of an unfinished write. A reader of such a plan must
see it as a part and not as the whole. (The same words stand in the RFC
of many writers.) That commit is recording what stands, as the look
after a stop is; it is not finishing the change. So the order of a
plan's files matters as it does for files: what is referred to is
written before what refers to it.

One thing is said here because the calculus needs it. A record write
that allots something (an ordinal, an id, the next line of the ledger, a
plan's position) cannot name its value in the call: the value is taken
under Core's lock. Such a change carries a rule from a closed list
("append this line", "the next ordinal"), and Core's writer applies it
under the lock. The same holds of a splice, which is applied to the bytes
as they are at the write. The draft proves the laws of such a change
(`rewrite_cas`, `rewrite_exact`, `rewrite_frame`, `rewrite_sound`,
`rewrite_determined`): what was wanted held of the value found, each cell
holds its rule of that value, and the world after is fixed by the world
before and the call. A change with values is the constant case
(`changes_iff_rewrites`).

## Proof obligations

### Kernel

`crates/writfold-core/src/native/change.rs`, in the extractable style.

- `Standing` of one cell, as its store's reader found it: `Absent`,
  `Stands(view)`, `Moved`, `Unknown`.
- `Want` of one write: `Absent`, `View { whole }`, `Named` (the bytes
  removed are in the call), `Found(digest)` (a move's source: what the
  host found at the decision, kept in the journal's line).
- `Rule` of one write: put these bytes, splice, delete, move to, append.
  The value is the rule applied to what stands, by the proved function
  for it.
- `admit(held, writes) -> Admitted | Refused { at, why }`: every cell
  held; every standing meets its want; no cell twice, a move's two among
  them. The first that fails is named.
- `stands(writes, found) -> All | Some { hold } | None`: after a stop,
  from what each cell holds. It returns no write.

### Theorems

In `proofs/Calculus/Change.lean`, from the draft of the calculus
([Term.lean](2026-12-26-harness-calculus/Term.lean), sections 3 and 8),
linked from `proofs/Writfold/Conform/Change.lean`.

| Law | Statement | Planted mistake | In the draft |
|---|---|---|---|
| `change_cas`, `change_exact`, `change_frame`, `change_sound`, `change_determined` | as in the calculus | no preimage; not held; a cell twice; the old value written | yes |
| `prefix_admitted` | every prefix of an admitted change is admitted | | yes |
| `rewrite_cas`, `rewrite_exact`, `rewrite_determined`, `changes_iff_rewrites` | a change that carries a rule is admitted where what it wants holds of the value found, leaves in each cell its rule of that value, and is fixed by the world and the call; a change with values is its constant case | the rule is not applied; nothing is wanted | yes |
| `move_keeps_bytes` | however far a move got when it was cut off, the bytes are at its source or at its target | the source removed first | yes |
| `move_two_cells` | a move found the bytes at its source and nothing at its target, and the two are not one cell; a move and a write of its source in one call are refused | a move read as its target alone | yes |
| `whole_needs_whole_view` | a `write` over a file or a `delete` is admitted only with a current view of the whole file | a partial view admits | yes |
| `observed_never_whole` | a digest shown after a command is no view of the whole file | a digest read as a whole view | yes |
| `unknown_never_admits` | a cell whose standing could not be taken is refused, whatever is wanted | unknown read as absent | to write |
| `stands_writes_nothing` | what the next start does with an open line is a function to a report: it yields no write | a finish at the next start | modelled: `FinishForward` |
| `stands_names_what_holds` | the report names exactly the cells that hold the new value; of a ref, those whose tip is the planned commit or has it as an ancestor | the cells believed written; the tip alone | modelled: `NoLook`, `Redecide`, `TipOnly` |
| `undo_is_a_change` | an undo is admitted exactly when each cell that the call's result or report named holds what the call left there | an undo over a later write; an undo of a cut-off change refused for the files it never wrote | to write |

Bridges, so that present laws follow and their kernels can go:

| Bridge | Says | Laws that follow |
|---|---|---|
| `splice_is_change` | a splice that applies is a change of one cell whose want is `Named` | `chain_complement`, `complement_unchanged_all`, `all_or_nothing` |
| `create_is_change` | a create is a change over `Absent` | `create_needs_absent`, `create_exact` |
| `commit_is_change` | a commit is a change of one ref whose want is the planned tip | `new_branch_only`, `commit_within_tree` |
| `adopt_is_change` | an adoption is a change whose wants are the base | `adopt_needs_base`, `adopt_once` |

### Model

[ChangeCrash.tla](2026-12-26-harness-calculus/ChangeCrash.tla) becomes
`spec/HarnessChange.tla` (planned) with its eleven configurations: a file tree and
a ref transaction with another program writing (its own value, the very
value the change would write, a commit on top) and one stop; seven
planted mistakes; two probes (a file tree is no transaction; a look says
what stands and not what happened). It does not model
the window between comparing a file and renaming over it;
`spec/HarnessEdit.tla` keeps that (`WindowLoss`), and the work tree still
must have one writer besides commands in their box. A last step that
finds and keeps such a write, without refusing it beforehand, is
proposed in [#1832](https://github.com/writfold-dev/writfold/issues/1832)
and described in the calculus under "What a store owes".

### Tested and unproved

The file writer (temporary file, sync, compare, rename; a delete; a
create and a move's target by a call that does not replace), with real
files and a writer beside it, and one that makes the target of a move
between the decision and the write; the journal's line
before the first write and its reading after a stop; Git's ref
transaction, its ancestry check and that no hook or filter runs; what Git
leaves when a merge of a checked-out branch is cut off; the kept
preimages and their bound.

## Design

- `apps/writfold-agent/src/tools/edit*`: the forms are read into writes;
  the tool yields one `change`. The writer moves to the performer of the
  tree store.
- `apps/writfold-agent/src/tools/commit*`, `adopt.rs`: `merge`; `adopt`
  is read as `merge` from a child.
- The journal gains one line kind: a change that names more than one
  cell, written before its first write and closed after its last. It
  holds each cell's digest before and after and no bytes, so no file
  content enters a journal that travels between machines.
- Preimages are kept under the session's folder as hard links, at most
  64 MiB a session of what had to be copied; beyond that the oldest go,
  and an undo of one that went says so.

## Performance

Counted work, with a test for each row.

| Path | Today | With this |
|---|---|---|
| One file changed | read, digest, temporary file, sync, digest, rename | the same, and one hard link kept for undo |
| n files changed | n calls, or one command | one call: n times the above, one journal line of digests before, one after |
| Delete or move | a sandbox start, a shell, two walks of the tree | one unlink or rename, one digest |
| A ref moved forward | a free run and a box | one Git start |

## Compatibility and reversibility

The three present forms of `edit` are unchanged. `adopt` stays as a name
the decoder accepts until `merge` has shipped one release, then goes; no
backward compatibility is owed beyond that. Reverting removes the new
forms and leaves the kernel unused, which the gate of
[one owner per concept](2026-12-26-one-owner-per-concept.md) then
refuses, so a revert removes the kernel too.

## Alternatives

- **A digest in the call** (`expected_sha256`). The host already holds
  what the agent was told; a model copying 64 characters adds a way to
  fail and no safety. Rejected for the model's surface; a program that
  drives the harness may name one.
- **A real transaction: every change in a tree of its own, then taken.**
  It costs a tree for each edit. Kept for what needs it: a child, and a
  term that runs a command ([terms before a guest](2026-12-26-terms-before-a-guest.md)).
- **Stop at the first file and roll the earlier ones back.** A roll-back
  is itself a write that can be cut off, and after a stop nobody judged
  it either.
- **Finish forward at the next start, from the journal's line.** The
  first draft had it. It writes under a judgment made in another state
  of the world: the permit may be gone. The model shows it
  (`FinishForward`). Going forward stays inside one living host, where
  it is one judged operation still running.
- **A tool per Git verb.** Rejected on 24 December and again here.
- **Leave delete and move to the shell.** That is today, and the shell's
  writes carry no record.

## Evidence and tests

- The drafts check (`sh check.sh lean`, `sh check.sh tlc` in the folder
  of the calculus).
- Accepted when a scripted session deletes, moves and rewrites files
  with `edit` alone; when a move onto a file that another entry of the
  same call writes is refused whole; when after a stop planted between
  two writes of one call the next start writes nothing and names the
  files that hold the new text; when an undo of a call restores the bytes
  and an undo over a later write is refused; and when the counted-work
  tests hold.

## Rollout

1. The forms `write`, `delete`, `move` and `changes`, with
   `whole_needs_whole_view`, `move_two_cells` and the report after a
   stop: they change what is admitted,
   so their laws ride a proof run. Dev.91.8 as a rider behind #1584 if
   ready, else the next one
   ([#1736](https://github.com/writfold-dev/writfold/issues/1736)).
2. `change::admit` as the one kernel, with the four bridges; the splice,
   create, commit and adopt kernels go
   ([#1737](https://github.com/writfold-dev/writfold/issues/1737)).
3. `merge` (forward, merge, from a child) and a worktree's removal
   ([#1738](https://github.com/writfold-dev/writfold/issues/1738)),
   in the release that holds [#1313](https://github.com/writfold-dev/writfold/issues/1313).
4. Undo ([#1739](https://github.com/writfold-dev/writfold/issues/1739)).

## Unresolved questions

For the owner; a default is taken for each.

1. A `write` over a file and a `delete` need a view of the whole file.
   The looser choice lets a delete through with any view. Default: whole.
2. `merge` with `"how": "merge"` is offered. The stricter choice offers
   only the fast-forward. Default: offered, refused on any conflict.
3. Undo by a model of its own call. Default: yes; it is a change like any
   other and is judged as one.
4. Preimages are kept for the session, as hard links, and at most 64 MiB
   of copies. Default: so.
5. After the host stopped in the middle of a change, the next start
   writes nothing and says what stands. Default: so. The looser choice
   finishes what the journal holds.

## Decision log

- 2026-12-26: drafted beside the harness calculus. A draft until the
  owner accepts it with the other studies of the day.
- 2026-12-27: revised after two reviews. A move is two cells, and its
  source's digest is taken at the decision and kept in the journal's
  line. A cut-off change is not finished at the next start. A ref's
  commit and the journal's close are two steps, and what stands is read
  from the tip and its ancestry. A checked-out branch has its own row.
  The journal's line holds digests and no bytes; undo keeps a hard link.
  A change may carry a rule that the performer applies under the store's
  lock.
- 2026-12-27, later: after one more round with the outside reviewer and
  two rulings. A move writes its target first and by a call that does not
  replace; the first revision's "rename" would have written over a file
  made in between and, as a prefix, could have left the bytes at neither
  name. The planned commit is named in the journal before the ref moves.
  An undo of a cut-off change takes what its report named. The records
  store owes a record whole and a plan as a prefix, in the same words as
  the RFC of many writers; a later commit of what stands is recording,
  not finishing. A change that carries a rule has its laws in the draft.
- 2026-12-27: accepted at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards).
  Reason: one law for files, refs and records, with a model of a stop in
  the middle; its first step (#1736) ships on today's kernels. First
  release: v0.6.0-dev.92.1; the order is in
  `docs/writfold/release-plan.md`.
