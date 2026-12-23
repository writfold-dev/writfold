---
rfc: "2026-12-22-approvals-by-reach"
title: "Approvals by reach: a session answer for folders and hosts, and a box that says why it asks"
status: accepted
implementation: partial
authors: [Fable]
created: 2026-12-22
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/937"
milestone: "v0.6.0-dev.89"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Approvals by reach

## Summary

A session approval covers a command by its first words today, and only when
the command is one plain argv. Models rarely write such commands, so "yes,
for the session" almost never applies to the next call. This RFC adds a
second kind of session approval that is scoped by what the call reaches, not
by its words: named folders shown read-only, and later named network hosts.
It also says what the box tells the operator about why it asks.

It amends the [operator decisions RFC](2026-12-18-operator-decisions.md),
"Permission requests".

## Motivation

Measured in a drive of v0.6.0-dev.86 on a real project (three sessions, a
real model, the operator's file unchanged): 44 answers from the operator.

| Cause | Asks |
|---|---|
| The same two read-only toolchain folders under home | 16 |
| Network, each time a different one-line script | 10 |
| Confirm mode, for commands that cannot write ([#971](https://github.com/writfold-dev/writfold/issues/971)) | 8 |
| `outside` | 4 |
| Publishing, twice for one commit ([#969](https://github.com/writfold-dev/writfold/issues/969)) | 2 |
| The `ask` tool | 3 |
| Keys meant for the prompt ([#970](https://github.com/writfold-dev/writfold/issues/970)) | 1 |

About 6 of the 44 were worth asking: the `outside` runs, a folder that holds
a sign-in, and the text of an issue. A session answer for the folders was
never offered, because each command set a variable or chained with `;`.

A folder shown read-only is the same thing whatever the command's words are.
The words do not need to match for the approval to mean what it says.

## Behaviour

Not open: a rule's deny always wins. `outside` is asked every time.
Publishing is asked as it is today. Nothing here gives a child more than its
parent. No credential becomes readable by a contained command.

### A session approval for read-only folders (first slice)

- The box for a call that asks for folders gains an answer: **Yes, and show
  these folders read-only for this session**. It lists the exact paths.
- It is offered whatever the shape of the command: plain argv, a pipe, a
  list, a leading assignment, a heredoc. The approval is about the bind, not
  the words.
- A later call is covered when every folder it asks for is one that was
  approved, or lies under one, and it asks them read-only. It is then not
  asked for its folders. Anything else it asks for (the network, `outside`,
  a write folder) is still judged on its own.
- A folder is never offered for the session when the host takes it to hold
  a sign-in: a fixed list in the guide (`~/.ssh`, `~/.config/gh`, `~/.aws`,
  `~/.gnupg` and the like), plus a new key in the operator's file,
  `[run] signin = ["~/.config/tool"]`, which adds to it. Such a folder is
  asked once, each time.
- A folder with `"write"` is never covered for the session.
- The approval lives in the session's journal. A resume keeps it and says so
  in one start row. It is not written to any file. An approval by a
  command's words still ends at a resume (`ResumeHoldsNothing`, which is
  about those only). Keeping a folder for good
  is the tool-roots answer of
  [#956](https://github.com/writfold-dev/writfold/issues/956).
- `/status` lists the session's approvals, and `/forget N` drops one.

### A session approval for hosts (second slice)

- The box for a network call gains: **Yes, and allow the network to these
  hosts for this session**, when the host can name the hosts.
- The host can name them only when it enforces them. The sandbox's network
  namespace is given one way out: a proxy the host runs, which passes
  `CONNECT` to the approved names and refuses the rest. Without the proxy
  the answer is not offered. An approval the host cannot keep is not sold.
- A call's hosts are not read from its words. The first call runs behind the
  proxy with an empty list; a refused name comes back to the box as "wants
  `api.github.com`". The operator approves names, never a guess.
- Covered: a later contained call with `"network": true`, whatever its
  words, behind the proxy with the approved names.

### Commands the operator declares

The operator's own file may list argv prefixes that pass without a question
when contained: `[run] pass = [["gh", "issue", "list"], ["git", "fetch"]]`.
One plain argv only. A project file cannot add to it.

### A compound command

A list of plain argvs joined by `&&` is covered by a words approval when
each part is covered. A pipe, a heredoc, a substitution or `;` is not: its
body is the program. The `run` tool's own description says that a plain argv
is what is remembered.

### A forge sign-in

Not decided here. The direction is a host tool for the forge, as the commit
and push tools are for Git, so that no token is inside the sandbox. It needs
its own RFC and stays on #937.

### What the box says

Every permission box says, in fixed rows:

- **why it asks**: the rung (network, folders, outside, publishing, a
  change), one row per rung when a call asks for several (#969);
- **why no session answer is offered**, when it is not: "this command is
  read by a shell, so its words cannot be remembered", or "this folder may
  hold a sign-in";
- **what a session answer would cover**, when one is offered: the exact
  folders or hosts.

The look is [#966](https://github.com/writfold-dev/writfold/issues/966)'s
"Wider than this call" checkboxes. The facts come from here.

## Proof obligations

`native::approval` in `crates/writfold-core` gains a second cover beside
`covers` (words). Paths and hosts are interned; "lies under" is a prefix of
path components.

```text
covers_folders(granted: &[Path], asked: &[Asked]) -> bool
covers_hosts(granted: &[Host], asked: &[Host]) -> bool
```

Theorems in `proofs/Calculus/Approval.lean`, each with a mutant and a claims
row:

- `folders_cover_subset`: covered only if every asked folder is under a
  granted one.
- `folders_cover_read_only`: a call that asks to write any folder is never
  covered.
- `secret_never_covered`: a folder marked secret is never in a session grant
  and never covered.
- `hosts_cover_subset`: covered only if every asked host is a granted host,
  by equality. No wildcard.
- `reach_cover_is_partial`: a cover for one rung clears that rung only; the
  call's other rungs keep their own decision. This is the law #969 needs.
- `outside_never_covered` and `deny_never_lifted`: restated over the new
  covers.
- `declared_prefix_plain_only`: a declared prefix never passes a command
  that is not one plain argv.
- `child_cover_narrows`: a child is covered by its parent's session
  approvals only for what its own grants allow.

`native::run::admit` takes its `approved` argument per rung, so that a
folders approval cannot stand for the network. The existing `admit` theorems
are restated over the split argument.

Mutants: a sibling folder covered by a prefix of characters, not components;
a write folder covered; a secret folder covered; a host matched by suffix; a
folders cover clearing the network rung.

The proxy is tested, not proved: a recorded command reaches an approved
name, is refused another, and cannot reach an address directly.

## Design

- `crates/writfold-core/src/native/approval.rs`, `native/run.rs`: the covers
  and the per-rung `approved`.
- `crates/writfold-harness/src/standings.rs` (`reach_of`,
  `above_standing`), `engine/agents.rs` (`cleared`): a call has a set of
  rungs, not one reach.
- `crates/writfold-harness/src/detail.rs`,
  `crates/writfold-harness-view/src/decide.rs`: the rows.
- `apps/writfold-agent/src/tools/run/`: the binds for covered folders; later
  the proxy.

## Compatibility and reversibility

A session with no such approval behaves as today. The answers are new rows
in the box. Nothing is stored outside the journal.

## Alternatives

- **Match commands more loosely** (a prefix inside a compound). Rejected:
  the words of a shell program do not say what runs.
- **Remember for the project in a file.** Left to #956's tool roots, which
  already has an acceptance step by the operator.
- **A host list without enforcement.** Rejected: the box would promise what
  the host does not hold.

## Evidence and tests

The drive above is the baseline. The acceptance of the first slice repeats
its second task (a small change with tests and lints): the two toolchain
folders are asked at most once each.

## Rollout

1. Laws: the folder and host covers, and `admit` per rung. With #969.
2. The session answer for read-only folders, and the box's rows. dev.89.
3. Hosts behind a proxy; declared commands; `&&` lists. dev.97.
4. A forge sign-in: its own RFC.

## Unresolved questions

None blocks. Defaults set here:

- The sign-in folder list is fixed in the host and the operator may add to
  it, not remove from it.
- Hosts are matched by equality; no wildcard until use asks for one.

## Decision log

- 2026-12-22: drafted from #937 and its measurement. Accepted under the
  owner's accept-by-default rule and blanket approval; the owner reviews,
  amends or rejects afterwards.
