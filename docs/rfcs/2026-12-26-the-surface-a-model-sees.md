---
rfc: "2026-12-26-the-surface-a-model-sees"
title: "The surface a model sees: known names over four acts, one table of definitions, and a gate that refuses a tool without a line in it"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-26
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/1742"
milestone: "v0.6.0-dev.91.9"
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-26-harness-calculus"
---

# RFC: The surface a model sees

## Summary

The [harness calculus](2026-12-26-harness-calculus.md) has four acts on
two sorts of thing (cells are looked at and changed; workers are started
and told) and seven performers that do them. A model is the user of that
instruction set, and a model is not a compiler: it calls well what it has
seen before. So the model does not see the calculus's words.

1. **The model sees tools with names it knows** (`read`, `edit`, `run`),
   and each tool is a definition: a pure function from its arguments to
   the operation it asks for. For nearly every tool that is one
   operation.
2. **One table of definitions.** Each line: a tool, a form of its
   arguments, the operation it asks for and on which cells. The table
   is printed and held against a golden file, as the authority table is.
   Its diff is the review of a change to the surface.
3. **A gate refuses a tool without a line.** For a tool of one operation
   the line is computed from the same function that makes the operation,
   so the tool cannot leave it. The few tools that ask for more declare a
   bound, and an operation outside it is a fault as it runs. That is how
   "every tool is surface" is kept true, not only said.
4. **Addresses, not verbs.** What can be read grows by addresses of
   `read` (`git:REV:PATH`, `kb:ID`, `task:N` beside today's `agent:N`),
   not by tools.
5. **Per provider**, the same table is rendered in the words and the edit
   format a model was trained on, behind the seam of
   [#1424](https://github.com/writfold-dev/writfold/issues/1424), and
   only where a count shows a need.

Sixteen tools become seventeen (`task` arrives with dev.92; `adopt`
becomes a form of `merge`), and five gaps of today's surface close
without a new name.

## Motivation

- A tool the model has not seen costs tokens and errors. This project
  measured it once with a language of its own
  ([terms before a guest](2026-12-26-terms-before-a-guest.md)), and
  [#1424](https://github.com/writfold-dev/writfold/issues/1424) cites
  the same from others: the same model's results move by more than ten
  points between harnesses, and a model called a tool that did not exist 69
  times where the tool it expected was missing.
- So a tool named `change` with a union of three stores in its schema
  would be the calculus leaking into the surface. It would be correct and
  worse.
- The opposite fault is today's: the surface grew by one tool per need,
  and nothing says what a tool may do except its code. Sixteen tools
  declare their effects each in its own `effects()`; a seventeenth could
  declare less than it does, and only its claims at run time would say
  so.
- Field use shows where the surface is too narrow, not too wide: models
  read with `sed` and write with `cat >` because `read` and `edit` did
  not reach what they needed
  ([#1584](https://github.com/writfold-dev/writfold/issues/1584),
  [session friction](2026-12-24-session-friction.md)).

## Behaviour

### What a model sees

| Tool | Today | With the three RFCs | Operations |
|---|---|---|---|
| `read` | a file, `agent:N` | and `git:REV:PATH`, `kb:ID`, `task:N` | `look` |
| `search` | text or paths in the tree | unchanged | `look` |
| `web` | a page | unchanged | `tell` the outside an address, with an answer; in open one more for each redirect to another origin, five at most; with a store attached, a `change` of records to file the page |
| `skill` | a declared skill | unchanged | `look` |
| `edit` | replace, several in one file, create | and write whole, delete, move, several files, undo | `change` of files |
| `commit` | named paths, a new branch | unchanged | `look` at what the paths hold, then `change` of a ref |
| `worktree` | make | and remove | `change` of refs and a tree |
| `merge` | `adopt` only | forward, merge, from a child, from a command's own tree | `change` of a ref or of files |
| `run` | a command | and what changed while it ran; `tree: own`; in the background | `exec`; with `outside`, a process without a box |
| `task` | | wait, stop ([#989](https://github.com/writfold-dev/writfold/issues/989)) | `wait`, `stop` |
| `kb` | 18 reading verbs | and the writes of [#1713](https://github.com/writfold-dev/writfold/issues/1713) | `look`; `change` of records; `judge` |
| `deliver` | check a candidate that exists | unchanged. Preparing one is the `kb` tool's, with [#1713](https://github.com/writfold-dev/writfold/issues/1713): without it a model cannot make a candidate | `judge` |
| `publish` | a route | unchanged | `emit`: `tell` the outside |
| `report` | a record here | unchanged | `change` of a record |
| `spawn` | a child | shows its bound | `spawn`; with a tree of its own, a `change` first |
| `mail` | to a child or parent | unchanged | `tell` |
| `ask` | the person | unchanged | `ask` |

### Addresses of `read`

```json
{"path": "git:HEAD~1:src/lib.rs", "range": "L10-L40"}
{"path": "git:main:docs/"}
{"path": "kb:D-2026-12-24-one-authority"}
{"path": "task:3"}
```

- `git:REV:PATH` is the blob at that path in that revision, read by the
  host's one Git start with hooks and filters inert. A path that ends in
  `/` lists the folder. It is judged as a read of the work tree. Its
  bytes witness that revision's file, and give **no view** of the file in
  the tree: an `edit` after it is as an edit after no read.
- `kb:ID` is the record, as `kb context ID` gives it.
- `task:N` is a task's output so far, as #989 has it.
- An address the host does not know is refused with the list of those it
  knows.

Not added: `read` of several paths in one call. A response already
carries up to eight calls, so a list would save bytes of framing and no
request. `edit` takes several files because that is one decision; `read`
does not need to.

### Refusals a model can repair

Unchanged in principle, stated once for every definition: a refusal names
the tool and the form, not the operation; says in one line what did not
hold; and ends with `next:` and one thing to do. The words `look`,
`change`, `emit` never appear in what a model reads.

### What a person sees

- `/tools` lists each tool with the operations of its line: "`edit`:
  changes files it names; never runs a program; never leaves the
  machine". These lines are printed from the table, not written by hand.
- A question in the box names the tool and what the operation would do,
  as today.
- The guide gains one page: the table, and the comparison with the
  published tools of other harnesses from the calculus RFC.

### Per provider

The rule of #1424 is kept: every provider's entry holds today's words until
a count shows why it should not. What this RFC adds is that a second
format is safe by construction:

- A patch format (`*** Update File`, `*** Delete File`, `*** Move to`) is
  a second way of reading arguments into the same `change`. It is a line
  of the table; the kernel is not touched, and `sound` holds of whatever
  it asks for: it adds no law.
- A provider whose models were trained on a whole-file write gets `write`
  as its documented first form of `edit`; the preimage rule is the same.
- Names stay ours. A provider's model that calls `bash` or `apply_patch`
  out of habit is answered with the tool's real name in the refusal, and
  the count says how often.

## Proof obligations

### Kernel

None new for deciding. `crates/writfold-harness/src/tool.rs` changes
shape: a tool is

```text
next(call, state, shown so far) -> one operation | done(result)
```

pure and total, with no IO. `state` is what the engine holds and
journals (views, what a child changed, kept preimages). It replaces
`effects()` and `run()`. For a tool of one operation the judge reads the
operation itself; there is no second declaration that could say less.

### Theorems

| Law | Where | Statement | Planted mistake |
|---|---|---|---|
| `drives_iff_runs` | [Term.lean](2026-12-26-harness-calculus/Term.lean), checked | the machine that asks a tool's `next` does exactly a run of the term `next` unfolds to | what was shown is not fed to the tool |
| `one_op_bound` | Term.lean, checked | a tool that asks for one operation and is done with what it is shown stays within any bound that holds that operation | |
| `tool_bound` | Term.lean, checked | a tool of several operations stays within what each of its requests is within; a term over several tools is `bind` of their unfoldings, and `within_bind` and `runs_bind` say the rest | |
| `outside_bound_is_fault` | `proofs/Calculus/Turn.lean`, to write | for a tool of more than one operation: one outside its declared bound is refused and ends the call with a fault; it is never performed | performed and reported afterwards |
| `conservative` | `proofs/Calculus/Term.lean`, to write | the laws of the core are stated over operations only; adding a tool changes no judgement of a term that does not use it | |

`conservative` is short, and it is the statement the owner asked for: a
tool is a definition, and a definition cannot break a law.

### Gate

`xtask quality` refuses:

1. a tool the model can be offered that has no line in the table;
2. a line whose form no scripted session exercises;
3. a tool module that names file, process or network IO;
4. a tool of more than one operation that declares no bound;
5. a difference between the printed table and
   `tests/golden/definitions.txt`.

### Tested and unproved

That a tool's `next` does what its name says. For safety it need not be
trusted: whatever it asks for is judged. It is tested by a property test
that feeds each tool arbitrary arguments and holds the operation it asks
for against its line, and by the scripted session of each form.

## Design

- `apps/writfold-agent/src/definitions/`: the table, its printer and the
  golden test, shaped as `authority_table` is.
- `apps/writfold-agent/src/provider/tools.rs`: definitions are rendered
  from the table's lines and the provider's words, so that a form cannot
  be offered that has no line.
- `read`'s addresses are resolved in one function that returns a store
  and a cell; the performer of `look` for that store reads it.

## Measurements

No request was sent to a provider for this RFC. Two things were counted.

**The definitions.** The text of today's sixteen definitions (names,
descriptions, argument descriptions) is about 12 000 bytes, counted from
the string literals of `apps/writfold-agent/src/provider/tools*`; about
3 000 tokens in every request, in the cached prefix. Budget: with every
form of the three RFCs, at most 16 000 bytes, held by a test.

**Requests for six small tasks**, counted from the definitions, to become
scripted sessions with the change that offers each form. A response
carries up to eight calls.

| Task | Today | With the forms |
|---|---|---|
| Delete a file | 1 call: `run` with `write`, a sandbox start, no record of the bytes | 1 call: `edit`, a record |
| Move a file | the same | 1 call: `edit` |
| Rewrite a small file whole | `run` with a here-document, or one `edit` with the whole text as `before` | 1 call: `edit` with `write` |
| Rename a function used in 5 files | 2 responses: 5 reads, then 5 edits; 5 decisions | 2 responses: 5 reads, then 1 edit; 1 decision |
| See a file as it was at the last commit | 1 call: `run` with `git show`; a derived value | 1 call: `read`; a witness of that revision |
| Edit a file a command just generated | 3 calls: `run`, `read`, `edit` | 2 calls: `run`, `edit` |

The gain is not requests. It is that five of six leave a record with
digests where today a shell command leaves none.

**Later, with the owner's consent**, on live sessions: for each model
and form, calls made, calls refused and why; calls to tools that are not
offered; and whether the patch format fails less for the models trained
on it. `writfold count` already has the rows for the first two.

## Performance

Rendering definitions from the table happens once per session. A tool's
operation is built from a call's arguments, as `effects()` is today: no IO. The
definitions grow by at most a third, in the cached prefix.

## Compatibility and reversibility

`adopt` is accepted for one release after `merge` ships. A recorded
session replays: tools are found by name, and a form is found by its
arguments. Nothing else changes for a model that uses today's forms.

## Alternatives

- **Show the calculus's own words** (`look`, `change`, `tell`). Correct and unfamiliar. Rejected on the
  evidence above.
- **Four tools, as pi has.** Then everything else is a shell command,
  and the knowledge is lost that this project exists to keep.
- **A tool per verb, as the larger harnesses have.** Sixty names with no
  table; each new one argued alone.
- **Adopt another harness's names** (`Bash`, `Read`, `apply_patch`).
  Considered for the patch format only, where a model's training is
  format, not name. A count decides.

## Evidence and tests

- `drives_iff_runs`, `one_op_bound` and `tool_bound` check. There is one notion of a tool, `next`; the first draft's second one (a surface of named terms) is gone.
- Accepted when the table is printed and held; when a tool planted
  without a line fails `xtask quality`; when a tool of two operations
  planted to ask for one outside its bound is refused as it runs with a
  fault; and when
  each form has its scripted session.

## Rollout

1. The table and its gate, over today's sixteen tools. No behaviour
   changes; lines are written from each tool's `effects()`
   ([#1742](https://github.com/writfold-dev/writfold/issues/1742)).
2. `read`'s addresses
   ([#1743](https://github.com/writfold-dev/writfold/issues/1743)).
3. Each new form with the change that builds it (the other two RFCs).
4. Per provider, with the second provider and #1424.

## Unresolved questions

For the owner; a default is taken for each.

1. **The model never sees the kernel's words.** Default: so.
2. **`adopt` becomes `merge`.** Default: yes. The other choice keeps the
   name a model has used here.
3. **A file read at a revision gives no view of the file in the tree.**
   Default: so, even where the bytes are equal; the looser choice saves a
   read and makes "what did the agent see" depend on a comparison.
4. **16 000 bytes for all definitions.** Default: so, a soft budget.

## Decision log

- 2026-12-26: drafted beside the harness calculus. A draft until the
  owner accepts it with the other studies of the day.
- 2026-12-27: revised after two reviews. A tool is a pure function to
  the operation it asks for, so for a tool of one operation the table's
  line cannot say less than the tool does. `deliver` checks a candidate
  and prepares none; preparing is #1713's. `web` is a `tell` to the
  outside with an answer.
- 2026-12-27, later: one notion of a tool. `web` and `commit` are tools
  of more than one operation, found in the code by the outside reviewer;
  their lines say so.
- 2026-12-27: accepted at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards).
  Reason: one table of definitions and a gate over it (#1742); no kernel
  changes. First release: v0.6.0-dev.91.9; the order is in
  `docs/writfold/release-plan.md`.
