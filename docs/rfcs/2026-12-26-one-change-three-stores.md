---
rfc: "2026-12-26-one-change-three-stores"
title: "One change over three stores: files, refs and records under one law"
status: draft
implementation: not-started
authors: [Fable]
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/1737"
milestone: null
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-26-harness-calculus"
  - "owner: accepted together with the other studies of 26 December 2026, then placed in milestones"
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
   writer owes when it is cut off: refs and records the whole, files a
   prefix that the host finishes or names.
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
| `move` | the target is absent; a view of the source, if held, is current | no byte changes |
| `changes` | each of the above, for its file; no file twice | |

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
stands. If another program wrote one in the meantime, or the host stopped,
the result says so and names what stands:

```text
changed 2 of 4 files, then stopped: src/c.rs is neither as you saw it nor as you asked
  written: src/a.rs, src/b.rs      not written: src/c.rs, src/d.rs
next: read src/c.rs
```

After a stop of the host, the next start goes over the open change: a
file found new is done, one found old is written, one found neither ends
it. The session's first row says what it did. A change of one file is
whole, as an edit is today.

### Undo

Every change keeps the preimage of each file it wrote, in the session's
store, for the session. `/undo` by the person, and `edit {"undo": N}` by a
model for a call of its own, is a change whose preimages are the values
the call left and whose values are those it found. So an undo is refused
for a file somebody wrote since, and says which.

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
[#1674](https://github.com/writfold-dev/writfold/issues/1674)). A ref
moves by Git's ref transaction, whole. Where a checked-out branch moves,
its files move too; that part is Git's own and owes what Git owes.

The KB's own commits
([#1724](https://github.com/writfold-dev/writfold/issues/1724)) are the
same change in the KB's repository: a tip moved to a commit of exactly
the paths the verb wrote.

### Records

A model's write to the memory is designed in
[#1713](https://github.com/writfold-dev/writfold/issues/1713) and
[#1714](https://github.com/writfold-dev/writfold/issues/1714). In this
calculus it is a change of records: a create over absence (a record, a
proposal, a checkpoint line), or a move of a state along its table
(`Calculus.Life`), whole under Core's lock. Its author is the caller.
Nothing more is decided here.

## Proof obligations

### Kernel

`crates/writfold-core/src/native/change.rs`, in the extractable style.

- `Standing` of one cell, as its store's reader found it: `Absent`,
  `Stands(view)`, `Moved`, `Unknown`.
- `Want` of one write: `Absent`, `View { whole }`, `Named` (the bytes
  removed are in the call), `Any` (a move's source with no view).
- `admit(held, writes) -> Admitted | Refused { at, why }`: every cell
  held; every standing meets its want; no cell twice. The first that
  fails is named.
- `mend(writes, found) -> Done | Write(n) | Torn { stands }`: after a
  stop, from what stands in each cell.

### Theorems

In `proofs/Calculus/Change.lean`, from the draft of the calculus
([Term.lean](2026-12-26-harness-calculus/Term.lean), section 3), linked
from `proofs/Writfold/Conform/Change.lean`.

| Law | Statement | Planted mistake |
|---|---|---|
| `change_cas`, `change_exact`, `change_frame`, `change_sound`, `change_determined` | as in the calculus | no preimage; not held; a cell twice; the old value written |
| `prefix_admitted` | every prefix of an admitted change is admitted | |
| `whole_needs_whole_view` | a `write` over a file or a `delete` is admitted only with a current view of the whole file | a partial view admits; no view admits |
| `unknown_never_admits` | a cell whose standing could not be taken is refused, whatever is wanted | unknown read as absent |
| `mend_is_a_prefix`, `mend_never_over` | what a mend writes continues the prefix; it writes no cell that holds neither value | a mend that writes over another program's file |
| `torn_names_what_stands` | a torn result names exactly the cells found new | the cells believed written |
| `undo_is_a_change` | an undo is admitted exactly when each cell holds what the call left | an undo over a later write |

Bridges, so that present laws follow and their kernels can go:

| Bridge | Says | Laws that follow |
|---|---|---|
| `splice_is_change` | a splice that applies is a change of one cell whose want is `Named` | `chain_complement`, `complement_unchanged_all`, `all_or_nothing` |
| `create_is_change` | a create is a change over `Absent` | `create_needs_absent`, `create_exact` |
| `commit_is_change` | a commit is a change of one ref whose want is the planned tip | `new_branch_only`, `commit_within_tree` |
| `adopt_is_change` | an adoption is a change whose wants are the base | `adopt_needs_base`, `adopt_once` |

### Model

[ChangeCrash.tla](2026-12-26-harness-calculus/ChangeCrash.tla) becomes
`spec/HarnessChange.tla` with its seven configurations. It does not model
the window between comparing a file and renaming over it;
`spec/HarnessEdit.tla` keeps that (`WindowLoss`), and the work tree still
must have one writer besides commands in their box.

### Tested and unproved

The file writer (temporary file, sync, compare, rename; a delete; a move
by rename), with real files and a writer beside it; the journal's line
before the first write and its reading after a stop; Git's ref
transaction and that no hook or filter runs; the store of preimages and
its bound.

## Design

- `apps/writfold-agent/src/tools/edit*`: the forms are read into writes;
  the tool yields one `change`. The writer moves to the performer of the
  tree store.
- `apps/writfold-agent/src/tools/commit*`, `adopt.rs`: `merge`; `adopt`
  is read as `merge` from a child.
- The journal gains one line kind: a change that names more than one
  cell, written before its first write and closed after its last.
- Preimages are kept under the session's folder, at most 64 MiB a
  session; beyond that the oldest go, and an undo of one that went says
  so.

## Performance

Counted work, with a test for each row.

| Path | Today | With this |
|---|---|---|
| One file changed | read, digest, temporary file, sync, digest, rename | the same, and one copy kept for undo |
| n files changed | n calls, or one command | one call: n times the above, one journal line before, one after |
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
  is itself a write that can be cut off. Finishing forward from a journal
  line is simpler and says the same thing.
- **A tool per Git verb.** Rejected on 24 December and again here.
- **Leave delete and move to the shell.** That is today, and the shell's
  writes carry no record.

## Evidence and tests

- The drafts check (`sh check.sh lean`, `sh check.sh tlc` in the folder
  of the calculus).
- Accepted when a scripted session deletes, moves and rewrites files
  with `edit` alone; when a stop planted between two writes of one call
  is mended at the next start and said; when an undo of that call
  restores the bytes and an undo over a later write is refused; and when
  the counted-work tests hold.

## Rollout

1. The forms `write`, `delete`, `move` and `changes`, with
   `whole_needs_whole_view` and the mend: they change what is admitted,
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
4. Preimages are kept for the session and at most 64 MiB. Default: so.

## Decision log

- 2026-12-26: drafted beside the harness calculus. A draft until the
  owner accepts it with the other studies of the day.
