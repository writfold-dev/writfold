---
rfc: "2026-12-22-commit-from-the-session"
title: "Committing from a session: the host makes the commit, and .git stays read-only"
status: accepted
implementation: in-progress
authors: [Fable]
created: 2026-12-22
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/852"
milestone: "v0.6.0-dev.92"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Committing from a session

## Summary

A session cannot commit today, and the one way round it is the least safe
thing the harness offers. This RFC adds a `commit` tool. The model names the
paths and writes the message. The operator sees exactly that in a box. The
host then makes the commit itself, as the operator, with every hook off.

`.git` stays read-only inside the sandbox, and no part of it becomes
writable. A new effect, `commit`, has its own standing, so the operator can
hold commits and still be asked about a push. A `push` tool is the second
slice. A fix that lets Git be *read* in a linked worktree comes first.

## Motivation

Found by reading the sandbox on 22 December 2026:

1. **`git add` and `git commit` cannot work in a contained `run`.** The
   sandbox binds `.git` read-only even for a write call
   (`crates/writfold-runtime/src/contain/sandbox.rs`). Core's command reader
   sees `git commit`, the `publish` site judges it, the operator is asked,
   and then Git fails on a read-only file system.
2. **The way round is `outside`.** A run outside the sandbox is the whole
   command line as the operator, uncontained, asked every time. For a commit
   it also runs the repository's hooks, and a hook commonly runs a script
   from the work tree, which the agent has just been editing. So the route
   left open is the one where the agent's own files run with the operator's
   rights.
3. **In a linked worktree Git cannot even be read.** Its `.git` is a file
   that names a directory under the main checkout, which the sandbox hides
   with the home folder. `git status` answers `fatal: not a git repository`.
   Reproduced with the sandbox's own flags
   ([#845](https://github.com/writfold-dev/writfold/issues/845)).

The flow-gaps work met the other side of this under Claude Code: a guard that
reads a command line can be spelled around, which is why its recipe checks
from Git's own hooks ([#722](https://github.com/writfold-dev/writfold/issues/722)).
In the harness the commit is a call of its own, so there is no spelling.

## Why `.git` is not made writable

Binding `.git` writable, in whole or in part, hands a contained command a way
to run code as the operator later, when the operator next types `git`:

| Writable | What a command could plant |
|---|---|
| `.git/hooks/` | a hook, run by the operator's next commit, merge, checkout or push |
| `.git/config` | `core.hooksPath`, `core.fsmonitor`, `core.sshCommand`, `core.pager`, an alias, a credential helper, a filter or diff driver: each names a program Git runs |
| `.git/rebase-merge/`, `.git/sequencer/` | a rebase in progress whose todo list has `exec` lines, run by `git rebase --continue` |
| `.git/modules/NAME/` | the hooks and configuration of a submodule |
| `.git/info/attributes` with a driver named in the configuration | a program selected for a path |

Binding only `objects/`, `refs/` and the index writable does not escape this:
Git writes lock files and state directories at the top of `.git`, so the top
must be writable, and then the rows above are a list to keep complete for
ever. The sandbox's rule stays as it is: nothing a session runs can write
under `.git`.

## Proof obligations

Before any wiring ([#852](https://github.com/writfold-dev/writfold/issues/852)).

**Kernel.** `native::commit` in `crates/writfold-core`, pure and IO-free:

- `admit(grants, paths, branch, standing, approval) -> Commit / Ask /
  Refuse(reason)`: whether this exact commit may be made now. `paths` is the
  host's classification of each named path (inside the tree, reserved,
  missing). `branch` says whether a new branch was asked for, whether its
  name is well formed and whether it exists. `approval` is the operator's
  answer, if any, with the digest it named.
- `covers(held, call) -> bool`: whether a session approval for commits covers
  this call.
- A new effect `commit` in `native::approval`, beside `change`, `network`,
  `folders`, `deliver`, `publish` and `outside`.

**Theorems** (`proofs/Calculus/Commit.lean`).

| Theorem | Statement |
|---|---|
| `commit_needs_write` | without the write grant no commit is admitted |
| `commit_within_tree` | an admitted commit names only paths inside the work tree, none reserved |
| `commit_exactly_approved` | above a held standing, a commit is admitted only with an approval whose digest is this call's: message, paths, branch and parent |
| `session_commit_same_branch` | a session approval admits a commit only on the branch it was given for |
| `commit_never_publishes` | no standing or approval for `commit` admits a push or a post |
| `new_branch_only` | a commit that names a branch is admitted only when the name is well formed and no such branch exists |
| `project_never_widens`, `approval_never_lifts_deny` | proved again with the new effect |

**Mutants.** Admit without the grant; accept a reserved path; accept an
approval for another digest; ignore the branch of a session approval; let a
commit standing cover `publish`; move an existing branch; let a project file
hold `commit`.

**Tested and unproved.** The Git commands; that no hook runs (a hook in
`.git/hooks`, and one reached through `core.hooksPath` into the work tree,
each of which would write a marker); that the commit holds exactly the named
paths; the refusal of a filter program inside the tree; the bind of a linked
worktree's Git directories.

**Referent.** `commit:77b2e10` is the object the host created, read back with
`git rev-parse`. `parent` is the `HEAD` read when the box was shown. `hooks
not run: NAMES` lists the hook files that exist where Git would look.

**Universe.** The paths named by the call. What else the tree holds is not
committed and not claimed; the result is `complete` only when `git diff-tree`
of the new commit lists exactly the paths the box showed, else `unknown`.

**Site.** `pre-tool`, then `publish` with the command words `git commit`. An
undecided site never passes. A rule's deny is a refusal and no box.

No new protocol model: the host's commit is one Git transaction guarded by
Git's own lock. A crash between the intent and the outcome leaves the call
uncertain, as any call is.

## Behaviour

### Git inside the sandbox

Unchanged in a main checkout. In a linked worktree, and in a submodule, the
host resolves the Git directory and the common directory at session start and
binds both read-only at their own paths. They are reserved places: a change
seen there is a violation and `edit` refuses a path under them. Nothing else
of the main checkout appears.

A contained command can read the Git configuration. When a remote URL in it
holds a credential, session start says so once, naming the remote and never
the secret ([#845](https://github.com/writfold-dev/writfold/issues/845)).

### The tool

```json
{"message": "Restore the 5 ms default\n\nThe loader rewrite changed it to 50.",
 "paths": ["src/config.rs", "tests/slow.rs"],
 "branch": "fix/timeout-default"}
```

- `paths` is required: files or folders of the work tree. A folder means
  every change under it. There is no "everything" by default; the model says
  what it commits.
- `branch` is optional: a *new* branch, made at `HEAD` and switched to before
  the commit. Switching to an existing branch changes the work tree and is
  not this tool's.
- No amend, rebase, reset, stash, tag or merge. Each rewrites history or the
  work tree. They stay with the operator's shell, or with `outside`, which
  shows the exact command and asks every time.

### Judged as a commit already is

The call is judged at `pre-tool` and at `publish` with the command words `git
commit`. A guard rule or a `guard.toml` route written for `git commit` under
Claude Code judges the tool with no change, and the delivery guard reads the
message as the body, as it does today.

`git commit` typed into `run` is refused before it runs, with `next: use the
commit tool`.

### The effect

`[effects] commit` in both harness files: `ask` by default; the operator's own
file may say `held`; a project file may say `ask` or `off`, never `held`.
Confirm mode asks. A commit is local and can be undone by the operator, which
is why it is not `publish`; a push leaves the machine and stays `publish`.

### The box

```text
╭─ main asks · 1 of 1
│  commit: make one local commit on fix/timeout-default?
│  Restore the 5 ms default
│  · The loader rewrite (a41c9e2) changed the fallback to 50. D-014 says 5 ms.
│  files       src/config.rs +1 −1 · tests/slow.rs +2 −1
│  parent      4f2a91c
│  adds        one commit on this branch, made by the harness as you; nothing leaves this machine
│  hooks       not run: pre-commit
│  without it  the changes stay in the work tree, uncommitted
│    1. Yes, this commit
│    2. Yes, and commits on fix/timeout-default for this session
│  ❯ 3. No
│    4. No, and say what to do instead
╰─
```

The message is shown whole and never cut. The box starts on No. The session
answer holds commits on this branch only. `Ctrl+O` shows the whole request,
with the diff.

### What the host runs

As the operator, outside the sandbox, in the work tree:

```text
git switch -c BRANCH                 (only when asked)
git add -- PATHS
git commit -F MESSAGE-FILE -- PATHS
```

each with `core.hooksPath=/dev/null` and `core.fsmonitor=false`, no editor, no
terminal prompt and a 60 second bound.

- **No hook runs.** Not `pre-commit`, `prepare-commit-msg`, `commit-msg`,
  `post-commit` or `reference-transaction`. The result names the hooks that
  exist and did not run, so nobody believes they ran. A check a project
  needs before a commit is a gate and a guard rule on the commit, which the
  harness enforces at the site.
- **The configuration is the operator's.** The identity, signing and the
  filters `.gitattributes` selects come from the Git configuration, which no
  session can write. Before it runs anything the host reads the filter,
  signing and merge programs the configuration names; when one resolves to a
  file inside the work tree, the commit is refused with a `next:` line naming
  a shell, because that program would run outside the sandbox.
- **Only the named paths.** What the operator had staged for other paths
  stays staged and is not committed.
- **The parent is fixed.** The `HEAD` read when the box was shown is part of
  the digest. If it moved, the commit is refused and asked again.

The author is the operator. The agent is not a Git identity; a trailer that
names it is the project's convention, written by the model into the message.

### The result

```text
● Commit(fix/timeout-default)
  ⎿ 77b2e10 Restore the 5 ms default
  ⎿ 2 files · +3 −2 · src/config.rs, tests/slow.rs
  ⎿ hooks not run: pre-commit
  ⎿ complete · commit:77b2e10 · parent 4f2a91c · approved once by you (#31) · #32
```

A failure prints Git's own words and `unknown · nothing committed` when `HEAD`
did not move.

### Children

A child commits only when its profile lists `commit` and its parent holds it.
A child with a tree of its own is still sealed by the host as one commit and
taken with `adopt`; that path does not change.

### Push

Second slice ([#858](https://github.com/writfold-dev/writfold/issues/858)). A
`push` tool: one named branch to one named remote, `refs/heads/B` to
`refs/heads/B`, never forced, hooks off, with the operator's credential
helpers, outside the sandbox. It is `publish`: asked every time unless the
operator's own file holds it. The box shows the remote's URL with any
credential masked and the commits to be sent. Until it is built the operator
pushes from a shell, and a `guard.toml` route posts a pull request as today.

### What an existing setup can notice

A `commit` tool in the model's tool list; `[effects] commit`; `git commit` in
`run` refused with a `next:` line where it used to ask and then fail; Git
readable in a linked worktree.

## Design

The digest of a commit call is over the message bytes, the sorted paths, the
branch and the parent commit. The intent is journaled before the first Git
command. `git add` and `git commit` are two commands; a crash between them
leaves the paths staged and the call uncertain, which the next `git status`
shows.

The host's Git runs with an environment of its own: `PATH`, `HOME` and the
variables Git's signing needs, and none of the session's.

## Compatibility and reversibility

No KB format changes. `writfold-harness/1` gains one effect name; a file that
does not name it is read as `ask`. Removing the tool leaves the sandbox as it
is today.

## Alternatives

- **Bind `.git` writable, or parts of it.** Rejected above.
- **Build the commit inside the sandbox in a quarantine, and let the host
  move only the ref.** A contained `git add` and `git commit-tree` writing
  to a private object directory and index; the host checks the objects and
  updates the ref. It keeps every program Git runs inside the sandbox. It is
  more machinery than the commit needs while the configuration cannot be
  written by a session. Kept as the next step if the filter check proves too
  blunt.
- **Run the project's hooks in the sandbox before the commit.** Many hooks
  rewrite files and stage them, which needs the index. Not in the first
  slice; the gate is the supported way to require a check.
- **Keep `outside`.** That is today, and it is the unsafe route.
- **A clone per session, pulled by the operator.** A child's own tree already
  works this way. For the main agent it changes where the operator's work
  lives.

## Evidence and tests

The proofs gate with `native::commit`. Repository fixtures for each row of
"tested and unproved". `tests/decide.py` for the box at 100 and 60 columns.
The bubblewrap tests for the linked worktree, skipped with a stated reason
where bubblewrap is missing.

## Rollout

1. v0.6.0-dev.84: Git readable in a linked worktree
   ([#845](https://github.com/writfold-dev/writfold/issues/845)).
2. v0.6.0-dev.85: the laws
   ([#852](https://github.com/writfold-dev/writfold/issues/852)), proved
   before step 3.
3. v0.6.0-dev.85: the tool, the effect and the box
   ([#853](https://github.com/writfold-dev/writfold/issues/853)).
4. Unscheduled: push
   ([#858](https://github.com/writfold-dev/writfold/issues/858)).

## Unresolved questions

None blocks steps 1 to 3. For the owner, each with the default taken:

1. **Hooks never run on the host's commit.** Default: never, and the result
   says which did not. The other choice is to run them contained first.
2. **A commit asks by default.** Default: `ask`, with the session answer
   scoped to the branch. `commit = "held"` in the operator's own file makes
   it silent.
3. **No amend.** Default: none. A safe amend exists (the last commit, made by
   this session, not yet on any remote) if use asks for it.
4. **`git commit` in `run` is refused, not rewritten.** Default: refused with
   the `next:` line. A hook never rewrites a call the model wrote.

## Decision log

- 2026-12-22: drafted after reading the sandbox's binds and reproducing the
  linked-worktree failure. Accepted under the owner's accept-by-default rule
  and blanket approval; the owner reviews, amends or rejects afterwards.
- 2026-12-22: the laws are proved ([#852](https://github.com/writfold-dev/writfold/issues/852)).
  Three things are stricter or clearer than the draft. `commit` is a grant of
  its own beside `write`, so a child's right to commit narrows by the laws
  every grant has. A session approval answers for the effect only: when a rule
  asked, the answer has to name that very commit. Which standing governs an
  act is a function of its own (`governing`), so that `commit` never speaks
  for a push or a post is a theorem and not a convention.
