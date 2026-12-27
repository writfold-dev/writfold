---
rfc: "2026-12-27-a-script-looks-and-proposes"
title: "A script looks and proposes: what `compose` would be, if the count ever asks for it"
status: draft
implementation: not-started
authors: [Fable]
created: 2026-12-27
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/459"
milestone: "Harness: backlog"
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-26-terms-before-a-guest"
  - "https://github.com/writfold-dev/writfold/issues/1746"
---

# RFC: A script looks and proposes

## Summary

[Terms before a guest](2026-12-26-terms-before-a-guest.md) parked the
scripting tool `compose` and named the count that would reopen it. This
is a study of what it should be on that day. Nothing is built by it and
the guest stays parked.

`compose` is a tool by which a model sends a short script in place of
many calls. The design in one sentence: **a script only looks. The edits
it asks for are not made: they are kept as one proposed change, and
taking that change is an ordinary second call, judged and shown as any
change of several files is.**

What follows from that one rule:

1. **The person sees an exact diff before anything happens**, not a
   bound and not a program. A script that branches on answers has no
   list of effects before it runs. It has one after it ran, if running
   it did nothing. So the whole script is its own dry run.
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

The guest: a known language, never ours. Starlark first; a Python
subset takes its place only if a trial shows that models write it right
clearly more often. The place proposed: the counter with any release of
dev.92, the tool after dev.93.3 and only if the count asks for it.

## Motivation

The accepted RFC answers "not now" and gives three properties to any
term: a bound shown beforehand, a tree of its own, what a command did.
It leaves open what a guest would look like. Three wishes were stated
for this study:

- No language of our own. Two were built here and removed
  ([#54](https://github.com/writfold-dev/writfold/issues/54)).
- A person is walked through what a script will do before it does it,
  and what it does is taken whole or not at all, where that is possible.
- The core is closed once it is proved. A script adds no operation and
  no authority.

The published designs elsewhere run a script's effects as it goes: a no
in the middle leaves what was done, and the person sees calls, not a plan.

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

**What is honest to say about "before".** Three things could be
offered: an upper bound from a static pass over the script, a bound the
model declares, or a dry run. A static pass over a script that builds
paths from answers gives "any file". A declared bound is the accepted
RFC's `Within` and stays the way for a child and a step of a plan. For
a script that cannot do anything but look, the dry run is the whole run
and its list is exact.

### Taken whole, as far as the store allows

No second mechanism:

- **Taking is one `change`**, as [one change over three stores](2026-12-26-one-change-three-stores.md)
  has it for several files and as the accepted RFC has it for a
  command's own tree: its cells are exactly the proposal's files, and
  the preimage of each is its digest when the proposal was made, read
  by the script or not. The files the script read and did not change
  are compared too. One that moved refuses the whole and names it; the
  script costs nothing to run again.
- **Cut off between two files**: that RFC's report ("hold the new text:
  ...; as before: ..."), and `/undo` takes back what was written. This
  is not a transaction over files, and no text says so.
- **Everything else is the model's next call**: a command after the
  change, a message, a record. The model has seen the proposal by then.

What a script cannot do, said plainly: run anything; send anything;
write a record; branch on what an edit did; edit one file in two passes;
see its own edits in a later look. A chain of "run, read the failure,
edit, run again" goes through the model.

## How it stays a derived form

- **A script is a tool of several operations**, as the
  [surface RFC](2026-12-26-the-surface-a-model-sees.md) defines one:
  `next(call, state, shown so far)` gives one operation or the result.
  Its declared bound is "looks, at most N". The judge sees each look as
  a call, under the agent's own scope.
- **Fuel.** `looks` bounds operations (`costs_sound`); bytes answered,
  steps and memory are the guest's bounds and are tested.
- **Journal and replay.** The journal holds the script, each look with
  its digest, the proposal's digests. A replay reads it and starts no
  guest. The record of what was read is whole, which it is not for
  `python3 -c`.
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

**Recommended: Starlark**, and the Python subset in its place only if,
in step 0 below, it runs right at the first attempt at least ten points
more often. The first draft recommended the other way round. The review
changed it: a tool that is a function of what it was shown needs the
guest to repeat itself, and that is Starlark's specification and the
other's promise. The data form is refused as an input and kept as the
output: a proposal is an `edit` of several files. What is said of the
interpreters comes from the parked [script runtime RFC](2026-12-18-script-runtime.md)
and was not read again.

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
output tokens of a mechanical diff. So the rule of the accepted RFC is
kept and made narrower:

- The counter ([#1746](https://github.com/writfold-dev/writfold/issues/1746))
  counts a dependent chain for this purpose only if every call in it is
  a look, but for a last `edit`. It reads the tool's name, and for `kb`
  its verb; no content.
- It counts the tokens a chain added, not the cached prefix that every
  request carries again, and keeps the parked RFC's filter: a result
  more than ten times the bytes the next request quotes.
- **Un-park when such chains reach a fifth** over two weeks of real use
  after the three properties and the larger surface shipped, and two
  tasks are named.

No number can be given today: the counter is not built, the scripted
sessions here are tests of the engine, and no session of real work was
read for this study.

## Where it belongs

Proposed; the release plan is not changed by this RFC.

| Step | What | Size | When |
|---|---|---|---|
| 0 | The counter as above; a trial of the two guests on the two named tasks with stub functions | S | the counter with any release of dev.92: it needs nothing |
| 1 | A script that only looks and returns a value; an `edit` inside is an error | M | after dev.93.3, if un-parked |
| 2 | The proposal, and `merge` from it | M | after step 1 |

**Not in dev.92.** It stands on dev.92.1 (`edit` over several files, 32
calls, what a command changed, which is the cheaper remedy and must be
in the count) and on dev.93.3 (one `change`, and the driver that runs a
tool of several operations).

**The core.** The first draft said that no proof run is needed. That is
withdrawn. The design asks nothing of the core for itself, but it uses
two things that are the core's: a tool of several operations, and the
taking of a kept list of files. Both are planned for other reasons. The
count's two weeks begin after dev.93.3, the last proof run in the plan.
So anything a script needs from the core must be there already, and if
a need of its own appears, the answer is no and not a fourth run.

**What would make this a no:** such chains stay under a fifth; no two
tasks can be named; fewer than nine in ten trial scripts run at the
first attempt; the trial costs more tokens or time than the calls it
replaces, as the edit pilot of November did; the guest cannot be run as
a function without process or file access, or fails a bound above; a
kernel of its own is needed.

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
- **A command prints a plan and the host takes it.** The door the
  accepted RFC refused: authority would pass to whoever wrote the
  repository.
- **`read` of several paths.** The surface RFC's to decide; with it and
  32 calls, less is left for a script.

## Unresolved questions

1. **Where the guest runs.** As a function inside the harness, run again
   on what was shown so far at each step and ended if it does not
   repeat itself; or in a worker that the driver steps. Default: the
   function. The parked RFC held that the interpreter is not the wall;
   with nothing but looks behind it, the wall has less to hold.
2. **Is comparing the files a script only read too strict?** Default:
   compare.
3. **A script's own edits are invisible to its later looks.** Default:
   so; an overlay would be a second store.
4. **Taking in the same call**, where the mode asks nothing. Default:
   no: the second call is short, and the model sees the proposal first.
5. **The refusal count.** A script that repeats a refused look counts as
   repeats do. Default: so, as for calls.

## Decision log

- 2026-12-27: drafted as one round of design on a parked subject, on
  the owner's doubt about a language of our own and their idea of a
  plan shown beforehand and taken whole.
- 2026-12-27: one round of second opinion (Gemini Carbon, reading tools
  only); no second round. Each point was tested against the files it
  named or by a run.
  **Taken:** a refused entry did not end the plan in the Lean file, and
  a planted mistake (a look's answer not given to the script) survived
  it, confirmed by a run: the file is rewritten around `Kept`, and the
  plan of several entries is gone. `skill` splices a plan and is no
  look. The approved list was not exact after a wait: the proposal now
  holds bytes with a digest for every file, and files only read are
  compared. Commands, messages and records are left out. The example
  was wrong three times (`search` takes `pattern` or `paths`; `read`
  numbers lines and cuts; no `return` at the top) and is repaired. The
  counter reads `kb`'s verb, counts added tokens and keeps the filter.
  "No proof run" is withdrawn. The guest's bounds are listed, and the
  recommendation turned to Starlark.
  **Refused:** `None` in place of a marker (`if edit(...)` would then
  take the false branch in silence); a preimage for every file a
  planned command depends on (not knowable; commands are out instead);
  that a marker leaks its number (it is the script's own count); that a
  dropped premise is no planted mistake (it is this repository's
  convention); the ledger's size and the goal's witness as faults of a
  script (the same calls do the same).
  **Open:** questions 1, 2 and 5 above, and whether a tool of several
  operations can ask in the middle without a change to the core. Two
  models that agree prove nothing: what was checked by a run is the
  Lean file and its six mistakes; the rest is argued.
