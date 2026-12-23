---
rfc: "2026-12-23-first-start-in-a-project"
title: "The first start in a project: one question for the tools it needs, and a home in the KB"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-23
updated: 2026-12-23
issue: "https://github.com/writfold-dev/writfold/issues/1062"
milestone: "v0.6.0-dev.91"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The first start in a project

Accepted under the owner's standing approval. It adds to the tool roots of
the [operator decisions RFC](2026-12-18-operator-decisions.md) and to the
box of [#956](https://github.com/writfold-dev/writfold/issues/956).

## Summary

On a first start in a compiled project the agent can read, search and
delegate, and cannot build or test: the toolchain is under the home folder,
which the sandbox hides. The box of #956 shows one folder for one program
when a command fails. That is right for a stray program and not enough for
a toolchain. This RFC decides:

1. **One question at the first start**, asked by the host, that names the
   programs the project needs and every exact folder they need.
2. **The yes is the operator's and is kept**; a project's file takes no
   part.
3. **No kernel changes.** Each folder is offered and bound by
   `native::tool_root`, as today.
4. **A second question, apart:** when no asset names the repository, the
   host offers to record it, so that a brief there is about the project.

What a build needs in each layout is measured first
([#1061](https://github.com/writfold-dev/writfold/issues/1061)); the list
the question shows comes from that table and not from a guess.

## Motivation

From field experience running agent flows on a Rust project, on
v0.6.0-dev.87: every part of a session worked but the build. `cargo`,
`rustc`, `rg`, `gh` and the `writfold` CLI were not on the sandbox's path,
so nothing could be compiled, tested or linted. The model ranked it first
of what blocks real work.

Since then #956 asks about a program's folder, and #981 keeps an answer
for read-only folders for a session. Read against the code at
`origin/join/89` (`apps/writfold-agent/src/roots/offer.rs`), five things
remain:

| Seen in the code | What it does to a person |
|---|---|
| `folders` collects the parents on a program's chain of links, nothing else | A compiler at `PREFIX/bin` that loads from `PREFIX/lib` is found and cannot start. A program that starts and fails is not "not found", so no box follows |
| A box is raised by the call that met the missing program | The questions come one at a time, in the middle of work |
| Each distinct folder is its own question | With a tool manager that keeps each package in a store folder named by a hash, three programs are three folders and three boxes |
| The kept yes names the exact folder | After the tool manager updates, the folder has a new name, and it starts again |
| A folder with a credential file is never offered | `~/.cargo` holds one, so the registry beside it stays hidden and a build cannot read what was already fetched |

What a person does on a first start today: wait for a failure, answer a
box, find the program cannot load its libraries, write `[run] tools` and
`[run] env` by hand in their own harness file, and repeat after an update.

## Behaviour

### One question at the first start

Before the first prompt of the first session in a project, the host looks
at the project's own files to see what it is:

| Found | Programs looked for |
|---|---|
| `Cargo.toml`, `rust-toolchain.toml` | cargo, rustc, rustfmt, clippy-driver; rustup when it is the launcher |
| `package.json` | node, and npm, pnpm or yarn by the lock file |
| `pyproject.toml`, `requirements.txt`, `.venv/` | python3, and uv or pip |
| always | rg, gh, writfold |

Each is found on the operator's own `PATH` and looked at, never run. For
each the host collects every folder on its chain of links, and its install
libraries: when the program is `PREFIX/bin/NAME` and `PREFIX/lib` exists,
`PREFIX/bin` and `PREFIX/lib`, never `PREFIX`. A `lib` that is a link, or
beside a `bin` of the home folder itself, is not one of them. The caches and
variables come from the measured table.

One box then names each program and where it is, and lists every exact
folder that would be shown read-only, each once. It starts on No.

- **Yes** shows those folders in this project until they are removed. The
  answer is kept in `~/.config/writfold/added-tool-roots`.
- **No** shows nothing. A command that then fails says what #956 says.
- A folder that may not be shown is listed as left out, with the reason
  and what will not work without it.
- With no operator, with `--once` or in a script, nothing is asked and
  nothing is written.

### It lasts

At a later start nothing is asked while every program resolves to folders
already answered. When one resolves to a folder never answered, the start
asks about the new folders only, in one box. So an update of the tool
manager costs one answer, at a start, and never an interruption.

### A library that is not shown

A program that starts and cannot load a library from a folder the sandbox
hides says so and names the folder. Today that case has no message of its
own.

### The repository's home in the KB

`kb resume` knows the project from the current run. `kb brief` asks which
asset's locator is this repository, finds none, and answers for the whole
KB. The start packet tells the model the command that would record one,
and nothing acts on it.

At a start where the KB is known, the current run names one project and no
asset names the repository, the host asks once whether to record it, and
shows the exact record. Yes writes it through the verb
`writfold kb record asset` runs. No is kept in the operator's state and is
not asked again. It is a box of its own, after the tools
([#1063](https://github.com/writfold-dev/writfold/issues/1063)).

## Proof obligations

No kernel is added or changed.

- **Offered and bound:** `native::tool_root::offers` and `binds` over
  `fit` and `hear`, per exact folder. The laws hold as they are:
  `bound_needs_yes`, `refused_never_bound`, `unfit_never_bound`,
  `unfit_never_offered`, `asked_once`, `no_operator_never_offers`.
- **One answer for several folders** is what `answer` already does for a
  link and its target. The box names every folder, so the yes is a yes for
  each exact folder.
- **The `lib` beside a `bin`** is one more folder through the same kernels.
  One that holds a sign-in is unfit like any other, and `PREFIX` itself is
  never a candidate.
- **Asked again after an update** is `asked_once` read the right way: the
  new folder has no answer yet.
- **Tested and unproved:** finding the project's kind, resolving a
  program, the prefix rule, the kept file, the box.
- **Would need a law first:** showing a package store as one folder. A
  store is past the 50,000 entries within which a root is checked for
  credential files, so it would change what `fit` is told. It is not
  decided here; #1061 says whether it is needed.
- The home in the KB decides nothing in Core: the record is written by an
  existing verb.

## What is not known yet

Measured by #1061 before #1062 fixes its list: what `cargo build`,
`cargo test`, `npm test` and `pytest` need inside the sandbox on the usual
install layouts. Two questions wait for that table:

1. Where a build's cache is written when the home folder is hidden: a
   registry shown read-only with the build offline, or a writable place of
   the project's own.
2. Whether a package store must be shown as one folder (above).

## Alternatives

| Choice | Why not |
|---|---|
| Show the operator's whole `PATH` | It shows folders nobody looked at, some with sign-ins |
| Let the project's file say which folders | A repository would choose what of the home folder is seen. The operator's yes only |
| Keep asking when a command fails | Correct one at a time, and it is the morning described above |
| Run the build outside the sandbox | `outside` always asks, and should |
| Create the KB record without asking | Nothing is written to a KB unasked |

## Rollout

In v0.6.0-dev.91: #1061 (the measurement), then #1062 (the question). In
v0.6.0-dev.92: #1063 (the home in the KB). #987 then runs a whole cycle on
a compiled project.

## Unresolved questions

The two of "What is not known yet". Each is settled by a decision-log line
when #1061's table is in.

## Decision log

- 2026-12-23: accepted under the owner's standing approval. One question
  at the first start, by the host, for exact folders; the operator's yes,
  kept; no kernel change; the measurement first. The repository's home in
  the KB is offered in a box of its own.
- 2026-12-23: the box shows `PREFIX/bin` and `PREFIX/lib`, never `PREFIX`.
  A prefix can hold much that no program loads from, and two named folders
  are all a program needs to start
  ([#1100](https://github.com/writfold-dev/writfold/pull/1100)).
