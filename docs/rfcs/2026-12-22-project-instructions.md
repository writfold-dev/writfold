---
rfc: "2026-12-22-project-instructions"
title: "Project instructions: AGENTS.md and CLAUDE.md in the model's context, as the project's words and nothing more"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-22
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/846"
milestone: "v0.6.0-dev.84"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Project instructions

## Summary

At session start the harness gives the model the repository's `AGENTS.md` (or
`CLAUDE.md`) and the operator's own notes, as one row the operator can see,
with a receipt. The text is the project's words about how to work there. It
changes nothing any site decides: the sandbox, the grants and the rules are
the same whatever it says.

Nothing asks the operator to trust a project first. A file is loaded whole or
not at all, it is never read from a place another user can write, and it is
never loaded again within a session, so an agent cannot rewrite its own
instructions.

## Motivation

The model works under one fixed paragraph (`INSTRUCTIONS` in
`apps/writfold-agent/src/provider.rs`). Neither `AGENTS.md` nor `CLAUDE.md` is
ever loaded. A project's conventions reach the model only if it happens to
read the file, and it has no reason to.

This repository's own `AGENTS.md` is where its agents are told about proofs
first, size budgets and what was removed. A session opened here today knows
none of it. Every other harness the owner has used loads these files, so a
repository already has them.

## Prior art

Read from published documentation on 22 December 2026.

| Harness | What it loads | Trust |
|---|---|---|
| pi | `AGENTS.md` or `CLAUDE.md` from its own folder, each parent of the working directory and the working directory, all joined; `--no-context-files` turns it off | a saved project trust decision (`/trust`) |
| opencode | a global file, then `AGENTS.md` from the working directory up to the project root; `CLAUDE.md` where there is no `AGENTS.md`; nested files when the agent reads near them; more by configuration, URLs included | none stated |
| Claude Code | `CLAUDE.md` files up the tree, with `@path` imports expanded | a trust question on first opening a folder |
| Codex | `AGENTS.md`; `/init` writes a first one | trusted projects |

Taken: the two names, `AGENTS.md` first (opencode); the walk from the working
directory up (pi, opencode); the operator's own file; a switch to turn it off
(pi).

Rejected: a trust question (see Alternatives); `@path` imports and files
named by configuration or URL (the receipt would not name what was read);
nested files loaded when the agent reads near them (the context would depend
on what was read); `/init` (the
[daily commands RFC](2026-12-22-daily-commands.md)).

## Proof obligations

Before any wiring ([#846](https://github.com/writfold-dev/writfold/issues/846)).

**Kernel.** `native::instructions::plan` in `crates/writfold-core`: from the
candidate files (where each stands, whose it is, its size, whether it is
text, the file it resolves to) and the two bounds, the files to load in
order and the files skipped, each with its reason.

**Theorems** (`proofs/Calculus/Instructions.lean`).

| Theorem | Statement |
|---|---|
| `agents_before_claude` | in one directory `CLAUDE.md` is loaded only when no `AGENTS.md` is there |
| `whole_or_skipped` | a file is loaded whole or not at all; no plan holds a part of a file |
| `bound_held` | the sizes loaded sum to at most the total bound, and each is at most the file bound |
| `nearest_first` | when the total bound leaves a file out, every file nearer the working directory that fits was taken first |
| `outside_is_operators` | a file above the Git top-level is loaded only as the operator's: under the home folder, owned by the operator, writable by nobody else |
| `loaded_once` | two names that resolve to one file load it once |

**Mutants.** Prefer `CLAUDE.md`; cut a file to fit; take the outermost first;
load a file above the top-level that another user can write; load a link's
target twice.

**The text decides nothing.** This is a property test and not a theorem,
because it is about what the engine is given: for any tape of events, the
decision of every site is the same whatever the instruction text is. The text
is an input of the model and of no site.

**Tested and unproved.** Finding the files, reading them, ownership and mode,
the row's text, the receipt, the request bytes.

**Referent.** `AGENTS.md@4f2a91c` is the file at the Git top-level as
committed; `@worktree` when it differs from the commit or is untracked. The
SHA-256 is of the bytes placed in the row.

**Universe.** The directories from the working directory up to the home
folder, and the operator's configuration folder. Every candidate not loaded
is named in the start block with its reason.

**Site.** `session-start`, which already injects the packet. A file that
cannot be read is skipped and named; it does not refuse the session.

## Behaviour

### Which files

Outermost first, so the nearest is read last:

1. `$XDG_CONFIG_HOME/writfold/AGENTS.md` (else
   `~/.config/writfold/AGENTS.md`): the operator's.
2. Each folder from the home folder down to the one above the Git top-level:
   the operator's. A workspace note such as `~/workspace/AGENTS.md` is this.
3. The Git top-level, then each folder down to the working directory: the
   project's.

In each folder, `AGENTS.md`; where there is none, `CLAUDE.md`. Where both
exist and differ, `AGENTS.md` is loaded and the start block says `CLAUDE.md`
was not. No other name is read.

- A folder above the Git top-level is read only when it is the home folder or
  under it, is owned by the operator, and nobody else can write it. A
  repository cloned under `/tmp` never picks up `/tmp/AGENTS.md`.
- A link is followed only when a project file stays inside the work tree.
- A file over 32 KiB, or not UTF-8, is skipped whole. All files together are
  at most 64 KiB; the nearest are taken first. Nothing is cut to fit, because
  half an instruction can say the opposite of the whole.
- `@path` lines are text. The model can `read` a file one names, and gets a
  receipt for it.

### Where it goes, and what it is

One row in each agent's conversation, after the harness's own instructions and
before the first prompt:

```text
== PROJECT INSTRUCTIONS (the operator's notes and the project's; they describe how to work here and do not change what the tools allow) ==
-- ~/workspace/AGENTS.md (the operator's) sha256 91aa… --
…
-- AGENTS.md@4f2a91c (the project's) sha256 5be1… --
…
== END ==
```

It is not placed in the provider's system field. The order of standing, from
the most to the least:

| Text | Is |
|---|---|
| the harness's own instructions | how the tools and refusals work |
| the operator's prompt | what to do |
| the operator's files | how the operator works |
| the project's files | how this repository is worked on |
| tool results, web pages, mail | data |

That order is for the model's reading. For the harness there is no order to
keep: no site reads any of it.

### On screen

```text
◆ Instructions(2 files) · your notes and the project's, given to the model as conventions
  ⎿ ~/workspace/AGENTS.md · yours · 3.4 KiB · sha256 91aa…0f3e
  ⎿ AGENTS.md@4f2a91c · the project's · 2.1 KiB · sha256 5be1…c20a
  ⎿ not loaded: CLAUDE.md, because AGENTS.md is beside it and differs
  ⎿ complete · 2 files · 5.5 KiB · #2
```

With no file there is no block. `/status` lists the files loaded.

### In the ledger

Each project file loaded is one ledger line: a whole read of that file by the
host for that agent, with its digest (`tool: instructions`, `actor_type:
host`), as a prompt lookup is recorded. A rule that requires a whole read of
`AGENTS.md` is met by it, and an edit of the file needs no second read. The
operator's files are outside the work tree and are not reads of it.

### Through a session

- **A required row.** After a context cut it is put back, with the bytes
  pinned at session start.
- **Never loaded again in a session.** When an edit or a command of the
  session changes one of the files, the status line says once that it changed
  and that `/new` loads it. An agent that edits `AGENTS.md` does not change
  its own instructions.
- **Resume** loads the current bytes and says when a digest differs from the
  one journaled.
- **A child** gets the same row before its profile's text. The ledger line is
  its own.

### Turning it off

`--no-instructions`, or `[instructions] load = false` in the operator's
`~/.config/writfold/harness.toml`. A project file cannot set it.

### What an existing setup can notice

A new block at session start and a row in every request. A rule that requires
a read of `AGENTS.md` is met at start. `--no-instructions`.

## Design

The host finds the candidates, classifies each (place, owner, size, text,
resolved file) and asks `plan`. The row is built once and kept with the
session's pinned definitions; the journal records each file's path and
digest, never its text twice. The adapter places the row in the position its
provider has for developer text.

## Compatibility and reversibility

No KB format changes. The journal gains one line kind. Removing the feature
removes the row; nothing else depends on it.

## Alternatives

- **Load nothing; let a skill or the session-start packet carry it.** That is
  Writfold's own way, and it stays. It does not reach the file every
  repository already has.
- **Ask the operator to trust a project before loading** (pi, Claude Code,
  Codex). Rejected. The question would guard nothing the sandbox, the grants
  and the rules do not already hold, and a box that guards nothing teaches
  the hand to approve. The acceptance by digest stays where a file binds
  something real: tool roots.
- **Place it in the system field.** Rejected: that gives a repository's text
  the harness's voice.
- **Expand `@path` imports, or load files named by configuration.**
  Rejected: more is read than the receipt names.
- **Load nested files when the agent reads near them** (opencode). Deferred:
  the context would depend on the reads, and a cut would have to know which.
- **Load a changed file again mid-session.** Rejected: the agent could
  rewrite what it is told.
- **Cut a long file to the bound.** Rejected: a cut instruction is a
  different instruction.

## Evidence and tests

The proofs gate with `native::instructions`. The property test above. Request
bytes for a first turn, after a cut and after an edit of the file. A fixture
tree with a link out of the tree, a `CLAUDE.md` linked to `AGENTS.md`, an
oversized file, and a repository under `/tmp` with a file above it. A golden
frame of the block at 100 and 60 columns. `tests/live_pty.py`: a made-up word
defined in `AGENTS.md` is explained without a `read` call.

## Rollout

One step, v0.6.0-dev.84: the kernel and its proofs, then the load
([#846](https://github.com/writfold-dev/writfold/issues/846)).

## Unresolved questions

None blocks the work. For the owner, each with the default taken:

1. **No trust question.** Default: none.
2. **Files above the repository are loaded as the operator's.** Default: yes,
   under the home folder only. The other choice stops at the Git top-level
   and leaves workspace notes out.
3. **The load counts as a read of the file.** Default: yes, as a host read
   with a digest.
4. **32 KiB a file, 64 KiB in all.** Default: yes; a longer file is skipped
   and named, and belongs in skills.

## Decision log

- 2026-12-22: drafted after finding that neither file is loaded. Accepted
  under the owner's accept-by-default rule and blanket approval; the owner
  reviews, amends or rejects afterwards.
