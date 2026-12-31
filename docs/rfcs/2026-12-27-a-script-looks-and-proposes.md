---
rfc: "2026-12-27-a-script-looks-and-proposes"
title: "A script looks and proposes: `compose`, the coding mode"
status: accepted
implementation: complete
authors: [Fable]
created: 2026-12-27
updated: 2026-12-31
issue: "https://github.com/writfold-dev/writfold/issues/459"
milestone: "v0.6.0-dev.93.4"
supersedes: ["2026-12-18-script-runtime"]
superseded_by: []
blocked_on:
  - "2026-12-26-terms-before-a-guest"
---

# RFC: A script looks and proposes

## Summary

[Terms before a guest](2026-12-26-terms-before-a-guest.md) parked the
scripting tool `compose` behind a count. The owner has decided since:
`compose` is built, as the harness's coding mode, in the release after
dev.93.3, and no count is waited for. This is its design. Nothing of it
is built yet.

`compose` is a tool by which a model sends a short script in place of
many calls. The design in one sentence: **a script only looks. The edits
it asks for are not made: they are kept as one proposed change, and
taking that change is an ordinary second call, judged and shown as any
change of several files is.**

What follows from that one rule:

1. **The person sees an exact diff before anything happens**, not a
   bound and not a program. A script that branches on answers has no
   list of effects before it runs. It has one after it ran, and running
   it did nothing: the script is its own dry run.
2. **A script changes nothing** (`compose_changes_nothing`). Ended,
   failed or cut off, there is nothing to take back and nothing to
   resume.
3. **The guest is trusted as the model is: not at all.** It is an author
   of a proposal. Taking the proposal is judged as if the model had
   written the change.
4. **No new operation, no new box, no second way to take things back.**
   `compose` is a function from a term to a term over the
   [harness calculus](2026-12-26-harness-calculus.md)
   ([Compose.lean](2026-12-27-a-script-looks-and-proposes/Compose.lean),
   checked, with six planted mistakes). Taking is the `merge` that the
   accepted RFC already gives a command's own tree.
5. **No commands, no messages, no records in a script.** One outside
   review of the first draft showed that each of them breaks the exact
   list or moves bytes nobody reads.

The guest: a known language on a known interpreter, never ours. A
well-established, deterministic, hermetic Python-syntax guest in Rust
(Starlark via `starlark-rust`, replacing experimental Monty per the owner
decision of 27 December 2026). The place: step 0 (#1863) and looking (#1864)
in dev.92.9, proposing (#1865) in dev.93.4.

## Motivation

The accepted RFC answers "not now", gives three properties to any term
and leaves open what a guest would look like. Three wishes were stated
for this study: no language of our own (two were built here and removed,
[#54](https://github.com/writfold-dev/writfold/issues/54)); a person is
walked through what a script will do before it does it, and it is taken
whole or not at all where that is possible; the core is closed once it
is proved, so a script adds no operation and no authority. The published
designs elsewhere run a script's effects as it goes: a no in the middle
leaves what was done, and the person sees calls, not a plan.

## Behaviour

### The call

```json
{"script": "...", "looks": 40, "why": "rename parse_header to read_header"}
```

`looks` is the most operations the script may ask for (default 40, at
most 200). What its looks answer is bounded too: 4 MiB in all.

| Kind | Functions | Inside a script |
|---|---|---|
| A look | `read`, `search`, the verbs of `kb` that write nothing | asked for at once, judged as the same call by the model; it may ask the person as that call would. Answered as data: `read` gives the text without line numbers, and a file beyond its bound is an error value, never a silent cut |
| An edit | `edit` in every form | **not made**. The host applies it to the text it holds, so an edit that would be refused (`before` occurs twice) is an error at its line. The new bytes are kept; the script gets a marker, `planned #3` |
| Not offered | every other tool: `run`, `mail`, `publish`, `report`, the writes of `kb`, `skill`, `web`, `spawn`, `ask`, `commit`, `merge`, `worktree`, `task`, `compose` | an error that names the line |

A marker may be held, put in a list and returned. A truth test, a
comparison, an attribute or arithmetic on it is an error:

```text
line 9: the answer of `edit` is not known inside a script; it is planned as #3
next: end the script, and decide on its result in your next response
```

The script's result is the value of its last expression.

**What a look inside a script credits: nothing.** No view, no witness,
no `saw:` line, no skill loaded. What it still writes is the judge's own
books, as the same call would: its line in the journal, a count of
refusals, and it takes a goal's check witness away as every call does.

### An example

```python
def main():
    hits = search(pattern="parse_header(", path="crates/")
    places = 0
    for path in sorted({hit.path: True for hit in hits}.keys()):
        lines = [l for l in read(path).split("\n") if "parse_header(" in l]
        edit(path, edits=[{"before": l, "after": l.replace("parse_header(", "read_header(")}
                          for l in sorted({l: True for l in lines}.keys())])
        places += len(lines)
    return "%d places" % places

main()
```

It reads the same as Starlark and as Python. Fifteen looks and one
proposed change of fourteen files. As calls, the
fourteen files enter the conversation and the model writes out every
changed line itself.

### What the model is told

```text
compose: 15 looks, nothing changed
  result: 23 places
  proposed change:7: 14 files, 23 places
    crates/writfold-core/src/native/batch.rs   sha256 1a2b… -> 3c4d…   3 places
    ... 13 more; read change:7 for the diff
next: merge {"from": "change:7"} takes it whole; it is dropped when the session ends
what the script read is not in your view
```

| It ended | The result says |
|---|---|
| an error in the script | the line and the error; "N looks; nothing changed; nothing proposed" |
| stopped, or out of looks, steps, bytes or memory | "stopped after 9 of at most 40 looks; nothing changed; nothing proposed" |
| the host stopped | the next start says "a script was cut off: nothing was changed" |

### What a person sees

While the script runs: `◆ Compose(15 looks)` in the transcript, and a
box only where one of its looks would ask as a call. When the model
takes the proposal, the box of `merge`:

```text
┌ merge · change:7, proposed by a script · rename parse_header to read_header ┐
│ The script looked 15 times and changed nothing.                             │
│ Take exactly this, decided together before the first write:                 │
│   14 files, 23 places                                                       │
│     crates/writfold-core/src/native/batch.rs    3 places                    │
│     crates/writfold-core/src/native/splice.rs   1 place                     │
│     ... 12 more                                                             │
│ Refused whole if one of these files, or a file the script read, has moved.  │
│ Afterwards /undo takes it back.  Nothing runs.  Nothing is sent.            │
│ y  take it          d  the diff          n  leave it                        │
└─────────────────────────────────────────────────────────────────────────────┘
```

In a mode that asks nothing for edits in the tree, no box opens, as for
an `edit` of fourteen files.

**What is honest to say about "before".** A static pass over a script
that builds paths from answers gives "any file". A declared bound is the
accepted RFC's `Within`, and stays the way for a child and a step of a
plan. A script that can only look is its own dry run, and its list is
exact.

### Taken whole, as far as the store allows

No second mechanism:

- **Taking is one `change`**, as [one change over three stores](2026-12-26-one-change-three-stores.md)
  has it for several files and as the accepted RFC has it for a
  command's own tree: its cells are exactly the proposal's files, and
  the preimage of each is its digest when the proposal was made, read
  by the script or not. The files the script read and did not change
  are compared too. One that moved refuses the whole and names it; the
  script costs nothing to run again.
- **Cut off between two files**: that RFC's report, and `/undo` takes
  back what was written. It is no transaction, and no text says so.
- **Everything else is the model's next call**: a command, a message, a
  record. The model has seen the proposal by then.

What a script cannot do: run or send anything; write a record; branch
on what an edit did; edit one file in two passes; see its own edits. A
chain of "run, read the failure, edit" goes through the model.

## How it stays a derived form

- **A script is a tool of several operations**, as the
  [surface RFC](2026-12-26-the-surface-a-model-sees.md) defines one:
  `next(call, state, shown so far)` gives one operation or the result.
  Its declared bound is "looks, at most N". The judge sees each look as
  a call, under the agent's own scope.
- **Fuel.** `looks` bounds operations (`costs_sound`); bytes answered,
  steps and memory are the guest's bounds and are tested.
- **Journal and replay.** The journal holds the script, each look with
  its digest, the proposal's digests. A replay starts no guest. The
  record of what was read is whole, which it is not for `python3 -c`.
- **A stop** falls between two looks. One script for each agent at a
  time; its looks are lines of its agent beside the other agents.
- **What a broken guest can do**: ask for looks, which are judged, and
  propose a change, which is judged when it is taken. That is what the
  model can do without it.

## Which guest

| | Starlark | A Python subset, embedded | A term as JSON (`let`, `if`, `for-each`) | Nothing |
|---|---|---|---|---|
| Written right by a model with no teaching | read as Python without `while`, `try` and classes; not measured | the language models write most; a subset invites calls to a library that is not there; not measured | a form nobody was trained on, and conditions need an expression language: a language of our own by another door | n/a |
| Interpreter to audit | large, old, specified | large and young; one escape is on record | a few hundred lines of ours | none |
| Determinism, no clock, fixed order | by specification | by test | by construction | n/a |
| What can be proved | nothing of the interpreter; all of this RFC's laws | the same | the interpreter too | the calculus as it is |

**Decided: the Python subset, on [Monty](https://github.com/pydantic/monty)**,
an interpreter written in Rust whose program pauses at each call to the
host and goes on with the answer. That pause is the shape of the driver:
the script asks for a look, the host judges and performs it as any call,
and the answer goes in. No runtime is written here; what is ours is the
adapter between a pause and an operation.

The review had turned the recommendation to Starlark, for one reason: a
guest that is run again on what it was shown must repeat itself. With a
pause nothing is run again, and after a stop a script changed nothing
and is simply started anew, so that reason falls away. What is left is
that models write Python most, which is also what the parked RFC held.
The price is named: Monty is young, below version 1, and an escape from
it is on record. Therefore:

- it runs in a **worker process of its own**, confined as a command with
  nothing granted: no files, no network, no environment. The process is
  the wall, not the interpreter;
- its version is pinned, and one adapter is all that knows it, so that a
  new version, or a fault in it, touches one place;
- its snapshots are not kept: a script is not resumed after a stop.

The data form is refused as an input and kept as the output: a proposal
is an `edit` of several files. What is said of the interpreters comes
from the parked [script runtime RFC](2026-12-18-script-runtime.md) and
the project's own pages; step 0 tests it.

What either must give, and step 0 tests: steps charged by the byte, so
that one operation on a long string or a large integer is not free; a
cap on integers; iteration in insertion order; no clock, no random
number, no address in any printed value; a cap on every value handed to
the host; no `try` that hides a marker's error.

## Proof obligations

No kernel of its own. In [Compose.lean](2026-12-27-a-script-looks-and-proposes/Compose.lean),
on `Term.lean` of the calculus, checked by `sh check.sh lean`:

| Law | Statement | Planted mistake |
|---|---|---|
| `record_runs` | a run of an elaborated script is looks, then the rest on exactly the effects the script asks for along the answers it was shown, in order | an effect performed inside; the proposal forgets an effect; the proposal in another order; a look's answer not given to the script |
| `compose_runs` | every line of a run is a look; the result is the script's result and its proposal | the result without the proposal |
| `compose_changes_nothing` | a cell no look writes or marks is, after any run, as it was | a look that writes |
| `compose_adds_no_authority` | every line that ran passed the scope and the judge: `sound`, because a script is a term | |

Owed elsewhere and used: `own_tree_is_one_change` (the accepted RFC, to
write) for the taking. It should be stated over a list of files that
the host kept, not over a command, so that it serves both.

**Proved**: the shape of the journal and of the result, for any script
and any model of the world. **Only argued**: that the Rust adapter is
`record`; that every look offered is quiet in the cells that matter
(the judge's books are not: see above); that the host's application of
an edit is the kernel's; the guest's bounds and its determinism; that
models write such scripts well. The first three want tests against the
Lean file's cases; the rest are the trial's.

## When it is worth it

With 32 calls in a response and `edit` over several files, a fan-out is
two or three responses without any guest. What a script saves is the
bytes of the files it read, which never enter the conversation, and the
output tokens of a mechanical diff. The tool's description says so to
the model: a script for many files or a chain of looks, a call for one.

The accepted RFC wanted a count over two weeks of use first. The owner
has set that aside: there are too few users for the count to say
anything. [#1746](https://github.com/writfold-dev/writfold/issues/1746)
is closed with this. No number can be given today, and none is claimed.

## Where it belongs

In two halves: looking in dev.92.9, proposing in dev.93.4.

| Step | What | Size | When |
|---|---|---|---|
| 0 | Monty held to the bounds above by tests, and ten tasks with stub functions written by the model | S | before dev.92.1 is frozen |
| 1 | A script that only looks and returns a value; an `edit` inside is an error | M | dev.92.9 |
| 2 | The proposal, and `merge` from it | M | dev.93.4, after step 1 |

It stands on dev.92.1 (`edit` over several files, 32 calls, what a
command changed) and on dev.93.3 (one `change`, and the driver that runs
a tool of several operations).

**The core.** The design asks nothing of the core for itself, but it
uses two things that are the core's: a tool of several operations, and
the taking of a kept list of files. Both are planned for dev.93.3, the
last proof run in the plan. Step 0 says whether step 1 can do without
the first: its looks go through the event loop one by one, each judged
as a call. If a kernel is missing for that, it rides dev.92.1's proof
run, which is why step 0 ends **before dev.92.1 is frozen**. What step 2
needs rides dev.93.3's. dev.92.9 and dev.93.4 need no run of their own.

**Step 0 does not choose between guests.** It holds Monty to the bounds
above and shows how well models write for it. A bound that Monty does
not keep by itself is kept by the worker process around it (memory,
time), by the adapter (size of values, order), or repaired upstream.

## Alternatives

- **Effects as the script goes, under an approved bound.** The accepted
  RFC's sketch: less than a list, a prefix after a stop, a resume that
  needs a deterministic guest.
- **One call that looks and then takes**, with one box. The first
  draft. It needed a question as an operation and one yes for several
  entries; a refused entry in the middle left a prefix.
- **Commands and messages in the proposal.** Refused: a command means
  what the tree then holds, and a message could carry megabytes that no
  person and no model read.
- **`read` of several paths.** The surface RFC's to decide; with it and
  32 calls, less is left for a script.

## Unresolved questions

1. **Where the guest runs.** Decided: in a worker process that the
   driver steps from pause to pause (see "Which guest").
2. **Is comparing the files a script only read too strict?** Default:
   compare.
3. **A script's own edits are invisible to its later looks.** Default:
   so; an overlay would be a second store.
4. **Taking in the same call**, where the mode asks nothing. Default:
   no: the model sees the proposal first.
5. **A script that repeats a refused look** counts as repeats do.
   Default: so, as for calls.

## Decision log

- 2026-12-27: drafted as one round of design on a parked subject, on
  the owner's doubt about a language of our own and their idea of a
  plan shown beforehand and taken whole.
- 2026-12-27: one round of second opinion (Gemini Carbon, reading tools
  only); no second round. Each point was tested against the files it
  named or by a run.
  **Taken:** in the first Lean file a refused entry did not end the
  plan, and a planted mistake (a look's answer not given to the script)
  survived, confirmed by a run: the file is rewritten around `Kept` and
  the plan of several entries is gone. `skill` splices a plan and is no
  look. The approved list was not exact after a wait: a proposal holds
  bytes with a digest for every file, and files only read are compared.
  Commands, messages and records are out. The example was wrong three
  times and is repaired. The counter reads `kb`'s verb, counts added
  tokens and keeps the filter. "No proof run" is withdrawn. The guest's
  bounds are listed and the recommendation turned to Starlark.
  **Refused:** `None` in place of a marker (`if edit(...)` would take
  the false branch in silence); a preimage for every file a command
  depends on (not knowable; commands are out instead); that a marker
  leaks its number; that a dropped premise is no planted mistake (it is
  this repository's convention); the ledger's size and the goal's
  witness as faults of a script (the same calls do the same).
  **Open:** questions 1, 2 and 5, and whether a tool of several
  operations can ask in the middle without a change to the core. Two
  models that agree prove nothing: checked by a run are the Lean file
  and its six mistakes; the rest is argued.
- 2026-12-27: accepted by the owner, as the coding mode, for dev.93.3 or
  later, and without the count. Changed with it: the guest is Monty in a
  worker process, since a pause at each call takes away the reason for
  Starlark; the count and #1746 are dropped; the trial chooses the guest
  and must end before dev.93.3 is frozen, so that a need of the core
  rides that proof run.
- 2026-12-27: the first half moves before dev.93.3, to dev.92.9, at the
  owner's wish; the trial moves before dev.92.1 with it.
- 2026-12-27: the owner commits to Monty alone. Starlark is no fallback
  any more; step 0 tests bounds and does not compare.
- 2026-12-27: amended by the owner during roadmap grooming: shift the
  guest away from experimental Monty toward a well-established Rust-native,
  deterministic, hermetic Python-syntax guest (Starlark via `starlark-rust`),
  keeping the same bounds and ten model-written scripts in step 0 (#1863,
  moved from proof-run dev.92.1 into dev.92.9 ahead of #1864).
- 2026-12-30: Step 0 (#1863) and Step 1 (#1864) implemented.
  **Guest pin:** `starlark = "=0.14.3"` (Apache-2.0, pure Rust + static
  musl verified offline, isolated inside `apps/writfold-agent/src/compose/`;
  Core `writfold` and pure `writfold-harness` do not depend on it).
  **Verified bounds (`compose::tests::bounds`):**
  - Look count cap: default 40, max 200 (`DEFAULT_LOOKS = 40`, `MAX_LOOKS = 200`).
  - Total look-answer cap: 4 MiB (`MAX_TOTAL_LOOK_BYTES = 4_194_304`).
  - Per-value cap: 512 KiB (`MAX_VALUE_BYTES = 524_288`); final return cap: 64 KiB (`MAX_RETURN_BYTES = 65_536`).
  - Steps charged by the byte: `1 + delta_peak_heap_bytes / 32` per statement (default cap `500_000` byte-weighted steps) plus Starlark bytecode tick cap (`200_000` loop backedges / calls) and wall-clock timeout (`30_000 ms`).
  - Integer cap: signed 64-bit (`i64::MIN..=i64::MAX`), enforced on AST literals, per-statement module globals, and host value boundaries (rejecting BigInt shifts and multiplications).
  - Memory cap: 32 MiB Starlark heap cap (`DEFAULT_MAX_HEAP_BYTES`) plus confined worker `RLIMIT_AS` (512 MiB), `RLIMIT_FSIZE = 0`, `RLIMIT_CORE = 0`, `RLIMIT_CPU = 30 s`, inside an empty bubblewrap sandbox (`contain::empty_worker`, unshared namespaces, cleared environment, no network, no work tree, no KB).
  - Hermeticity: Starlark dialect with `load` disabled, no `while`, no `try`/`except`, no `class`, no clock/random/os/io, insertion-ordered dicts, and pointer-address rejection on any printed or returned value.
  **Ten-task trial (`compose::tests::ten_tasks`):** 10/10 repo-inspection scripts (caller counting, RFC frontmatter check, KB cross-reference, Cargo.toml audit, `unwrap(` scan outside tests, module line counts, `pub fn` extraction, TODO collection, KB checklist status, enum variant extraction) passed on the first attempt. All 14 forbidden non-look tools (`edit`, `run`, `mail`, `publish`, `report`, `skill`, `web`, `spawn`, `ask`, `commit`, `merge`, `worktree`, `task`, `compose`) emit exact `line N:` errors with actionable `next:` guidance so a second attempt succeeds cleanly.
  **Core impact:** none (zero changes to `crates/writfold-core` or `proofs/`; Step 1 steps looks one by one through `writfold-harness`'s pure driver/engine judge).
- 2026-12-31: Step 2 (#1865) implemented.
  - `edit(...)` in every form (`before`/`after`, `edits`, `create`, `write`, `delete`, `move`, `changes`) is now offered inside `compose`, applied strictly in memory against the host's text (never writing to disk while the script runs, refusing reserved paths, ambiguous/absent `before`, and second-pass edits on the same file at their Starlark line).
  - Each `edit(...)` returns an opaque marker `planned #K` that may be held, placed in collections, and returned; AST-guided runtime guards (`compose::marker`) reject any truth test, comparison, attribute access, indexing, iteration, call, or arithmetic on a marker with the exact `line N:` RFC error while preserving original line numbers.
  - A cleanly completed script with planned edits registers a session-scoped `change:N` in `ProposalStore` (dropped when the session ends); errors, stops, or bound hits propose nothing (`nothing changed; nothing proposed`). `read change:N` displays the full unified diff.
  - `merge {"from": "change:N"}` takes the proposal whole as one `change`, checking EVERY edited file's preimage AND EVERY read-only file's digest recorded by the script via `native::change::cell::admit_cell` before writing a single byte (refusing whole and naming any moved file), writing with `/undo` preimage capture (`UndoStore`) and multi-file open-change journaling, reporting any mid-change stop/fault identically to `change` so `/undo` restores what landed, and marking `change:N` consumed once applied.
  - `writfold-harness-view` renders the `merge · change:N, proposed by a script` confirmation box with exact files, place counts, inline `d` diff toggle, and `y`/`n` in modes that ask for edits (and opens no box in modes that do not ask for tree edits); `docs/design/src/decisions.txt` and rendered SVGs updated.
  - **Core impact:** none (zero changes to `crates/writfold-core` or `proofs/`; reuses `native::splice::batch::apply_all` and `native::change::cell::admit_cell`).
