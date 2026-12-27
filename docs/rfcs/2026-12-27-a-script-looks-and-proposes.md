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
many calls. The design in one sentence: **a script may look as often as
it likes and performs nothing; every change, command or message it asks
for is kept as a plan, and the plan is put to the judge and to the
person whole, as an exact list, before the first of them happens.**

What follows from that one rule:

1. **The person approves an exact list, not a bound and not a program.**
   A script that branches on answers has no list of effects before it
   runs. It has one after it ran, if running it did nothing. So the
   whole script is its own dry run.
2. **Nothing is held open.** The guest has ended before anyone is asked.
   A question waits as any question does.
3. **A stop or a crash before the question changed nothing**
   (`looks_change_nothing`). No resume by replay is needed, so no law
   rests on the guest being deterministic.
4. **The guest is trusted as the model is: not at all.** It is an author
   of calls. What it hands over is judged as if the model had sent it.
5. **No kernel and no new operation.** `compose` is a function from a
   term to a term over the [harness calculus](2026-12-26-harness-calculus.md);
   the one driver runs it ([Compose.lean](2026-12-27-a-script-looks-and-proposes/Compose.lean),
   checked, with six planted mistakes).

The guest recommended is a subset of Python on an embeddable interpreter
in a worker process with nothing granted. The place proposed is after
dev.93.3 and only if the count says so; the counter itself is small and
could go out with any release of dev.92.

## Motivation

The accepted RFC answers "not now" and gives three properties to any
term: a bound shown beforehand, a tree of its own, what a command did.
It leaves open what a guest would look like, and it names the one thing
only a guest adds: a term as data, which the host can read before
anything happens.

Three wishes were stated for this study:

- No language of our own. Two were built here and removed
  ([#54](https://github.com/writfold-dev/writfold/issues/54)).
- A person is walked through what a script will do before it does it,
  and what it does is taken whole or not at all, where that is possible.
- The core is closed once it is proved. A script adds no operation and
  no authority.

The published designs elsewhere run the script's effects as it goes. A
no in the middle leaves what was done, and the person sees calls, not a
plan. This design is built to avoid both.

## Behaviour

### The call

```json
{"script": "...", "looks": 40, "why": "rename parse_header to read_header"}
```

`looks` is the most operations the script may ask for while it runs
(default 40, at most 200). `why` is the line a person reads.

Inside a script the tools are functions with the arguments of their
definitions:

| Kind | Functions | Inside a script |
|---|---|---|
| A look | `read`, `search`, `skill`, the reading verbs of `kb` | asked for at once, judged as the same call by the model, answered as data |
| An effect | `edit` in every form, the writes of `kb`, `report`, `run`, `mail`, `publish` | **not performed**. The call is kept, in order, and the script gets a marker, `planned #3` |
| Not offered | `web`, `spawn`, `ask`, `commit`, `merge`, `worktree`, `task`, `compose` | an error that names the line |

A script that uses a marker as a value (branches on it, prints it) ends
with an error a model can repair:

```text
line 9: the answer of `run` is not known inside a script; it is planned as #3
next: end the script there, and decide on the result in your next response
```

A look that the judge would ask a person about is refused inside a
script, as any refusal is, and the script reads the refusal as a value.

### An example

```python
found = search(pattern="parse_header(", paths=["crates/"])
places = 0
for path in sorted({hit.path for hit in found}):
    lines = [l for l in read(path).split("\n") if "parse_header(" in l]
    edit(path, edits=[{"before": l, "after": l.replace("parse_header(", "read_header(")}
                      for l in lines])
    places += len(lines)
run("cargo check -p writfold-core")
return f"{places} places"
```

Fifteen looks, and a plan of two entries: one change of fourteen files,
one command. As calls this is two responses of reads, then one `edit`
with every changed line written out by the model, then a command.

### What a person sees

Before the script runs, nothing exact is known and nothing is asked: it
can only look, within what its agent may read, at most `looks` times.
When it has ended, the plan is an exact list. If every entry would pass
without a question in the present mode, the mode answers and no box
opens. Else there is one box:

```text
┌ compose · rename parse_header to read_header ───────────────────────────┐
│ It looked: 1 search, 14 files read under crates/. Nothing has changed.  │
│ It asks for exactly this, in this order:                                │
│  1  change 14 files, 23 places; decided together, before the first write│
│       crates/writfold-core/src/native/batch.rs    3 places              │
│       crates/writfold-core/src/native/splice.rs   1 place               │
│       ... 12 more                                                       │
│  2  run  cargo check -p writfold-core       in the sandbox, no network  │
│ Can be taken back: 1, by /undo.  Cannot: what the command in 2 writes.  │
│ Nothing is sent.                                                        │
│ y  yes, all of it      d  the diff      n  no, nothing                  │
└─────────────────────────────────────────────────────────────────────────┘
```

- There is no "yes to part of it" and no question in the middle. An
  entry that the judge refuses when its turn comes ends the plan there.
- The program is not shown for approval; `d` shows the diff, and the
  script is in the transcript for whoever wants it.
- A message to the outside is listed with its text and its address,
  under "cannot be taken back".
- In the transcript: `◆ Compose(15 looks → 2 planned)`, then the rows
  the same calls would have had.

**What is honest to say about "before".** Three things could be offered:
an upper bound from a static pass over the script, a bound the model
declares, or a dry run. A static pass over a script that builds paths
from answers gives "any file", which tells a person nothing. A declared
bound is the accepted RFC's `Within`, and stays the way for a child and
a step of a plan. For a script, the dry run is exact and costs nothing
extra, because the script cannot do anything but look.

### Taken whole, as far as the stores allow

No second mechanism. [One change over three stores](2026-12-26-one-change-three-stores.md)
gives all of it:

- **Files.** Neighbouring `edit` entries of a plan are one `change`: one
  decision before the first write. The preimage of a file the script
  read is the digest the host took at that look, so a file that moved
  since refuses the whole change and names the file. If the host is cut
  off between two files, that RFC's report applies ("hold the new text:
  ...; as before: ..."), and `/undo` takes back what was written. This
  is not a transaction over files, and no text says so.
- **Records.** Neighbouring writes of records are one change of records.
- **Commands, messages, a publish.** Not taken back. They run in the
  script's order. The plan stops at the first entry that is refused or
  fails, and the rest is named as not run. A script that wants a command
  only after a change puts it after the change.
- **A command whose writes should be taken back** is not a matter for
  `compose`: it is `run` with a tree of its own, or a child.

What a script cannot do, said plainly: branch on the answer of an
effect, and read what it has planned to write. A chain of "run, read the
failure, edit, run again" goes through the model, where that judgement
belongs.

### What the model is told

```text
compose: 15 looks, a plan of 2, taken
  1  changed 14 files, 23 places           (digests as `edit` prints them)
  2  ran cargo check -p writfold-core: exit 0
  result: 23 places
what the script read is not in your view: read a file before you replace it whole
```

| It ended | The result says |
|---|---|
| an error in the script | the line and the error; "N looks; nothing was changed" |
| stopped, or out of looks, steps or memory | "stopped after 9 of at most 40 looks; nothing was changed; no plan" |
| the person said no | the plan as a list; "not taken; nothing was changed" |
| halfway through the plan | each entry: done with its result, failed with why, or "not run" |
| the host stopped | the next start says "a script was cut off while it looked: nothing was changed", or the open change's own report |

A file a plan changed gets the view the same `edit` would give. A look
inside a script gives the model no view and no witness: it did not see
the bytes. The journal has every look as a line with its digest, so the
record of what was read is whole, which it is not for `python3 -c`.

## How it stays a derived form

- **The judge sees every operation as a call.** A look enters the driver
  under the agent's own scope. The plan's entries enter it one by one
  after the question, each judged in the world it runs in. There is no
  path from the guest to a performer.
- **The question is an operation.** Its line in the journal says who
  answered, the mode or the person. A refused question is no yes.
- **Fuel.** `looks` bounds the operations asked for while the script
  runs; a plan holds at most what one response may hold (32 calls from
  dev.92.1). The guest's steps and memory are bounded by the worker.
  The first two are `costs_sound`; the third is the worker's and tested.
- **Journal and replay.** The journal holds the script, each look, the
  plan, the answer, each entry's line. A replay reads the journal and
  never starts a guest.
- **A stop** reaches a script between two looks, and ends the worker.
  Nothing was performed. One script for each agent at a time; its looks
  are lines of its agent like any other, beside the other agents.
- **The guest's box.** A worker process confined as a command with
  nothing granted, with one pipe to the driver. A guest that breaks out
  of its interpreter holds that pipe and nothing else: it can ask for
  looks, which are judged, and hand over a plan, which is judged and
  shown. That is what the model can do without it.

## Which guest

| | A Python subset, embedded | Starlark | A term as JSON (`let`, `if`, `for-each`) | Nothing |
|---|---|---|---|---|
| Written right by a model with no teaching | best: it is the language models write most | close, but `while`, `try`, classes and several string forms are missing, and each miss costs the round the tool exists to save | worst: a form nobody was trained on, and conditions need an expression language, which is a language of our own by another door | n/a |
| Interpreter to audit | large and young; one escape is on record | large, old, specified | a few hundred lines of ours | none |
| Determinism | by test | by specification | by construction | n/a |
| After a crash | run again: nothing was done | the same | the same | n/a |
| What can be proved | nothing of the interpreter; all of this RFC's laws | the same | the interpreter too | the calculus as it is |

**Recommended: the Python subset**, on the interpreter the parked
[script runtime RFC](2026-12-18-script-runtime.md) chose, in a worker.
The reason is this design: no law here rests on the interpreter, so the
column that decides is the first. Starlark is the fallback, and takes
over if the trial below finds no clear gap in scripts that run at the
first attempt, or if the determinism test fails. The data form is
refused as an input and kept as the output: a plan is a list of ordinary
calls. "Nothing" stays the default until the count.

What was said of the interpreters is from the parked RFC of 18 December
and was not read again for this draft.

Determinism is still wanted, for one check: run the script again on the
journal's looks and compare the plan (`shown_determines`). A difference
is reported as a fault of the guest. It is a test, not a premise.

## Proof obligations

No kernel. In [Compose.lean](2026-12-27-a-script-looks-and-proposes/Compose.lean),
on `Term.lean` of the calculus, checked by `sh check.sh lean`:

| Law | Statement | Planted mistake |
|---|---|---|
| `record_runs` | a run of an elaborated script is looks, then the rest; a relation every look keeps holds up to the hand-over | an effect performed inside |
| `compose_runs` | looks; then nothing if nothing was kept; else one question, and after a yes that ran exactly the plan in order; after anything else nothing | taken without a yes; a refused question read as yes |
| `looks_change_nothing` | a cell no look writes or marks is, at the hand-over, as it was | a look that writes |
| `compose_adds_no_authority` | every line that ran passed the scope and the judge: `sound`, because a script is a term | |
| `toy_plan` | the plan is every effect asked for, in the script's order | the plan forgets an effect; the plan in another order |

Used as they stand: `plan_exact`, `sound`, `costs_sound`, `change_cas`
and the laws of `change`; `within_beside` and `sound_beside` for looks
beside other agents.

**Proved** here is the shape of the journal for any script and any
model of the world. **Only argued**: that the Rust elaboration is
`record`; that folding neighbouring edits into one change keeps the
order; that the worker confines the guest; that a guest is
deterministic; that models write such scripts well. The first two want a
conformance test against the Lean file's ground cases; the rest are the
trial's.

## When it is worth it

The rule of the accepted RFC stands: two weeks of real use after the
three properties and the larger surface shipped, dependent chains at a
fifth of input tokens, and two named tasks. This design sharpens it,
because it does not serve every chain:

- The counter ([#1746](https://github.com/writfold-dev/writfold/issues/1746))
  reports each dependent chain's **shape** from the tool names alone:
  looks only; looks and then effects; or an effect followed by more
  calls. Only the first two are served.
- **Un-park when the first two shapes alone reach the fifth.**

The counter is a fold over journal lines: tool names and token counts,
no content, no kernel. No number can be given today. The scripted
sessions here are tests of the engine, and no session of real work was
read for this study.

## Where it belongs

Proposed; the release plan is not changed by this RFC.

| Step | What | Size | When |
|---|---|---|---|
| 0 | The counter with the shape row; a trial of the two guests on the two named tasks, with stub functions, counting scripts that run at the first attempt | S | the counter with any release of dev.92; it needs nothing |
| 1 | A script that only looks and returns a value. An effect inside is an error | M | after dev.93.3, if un-parked |
| 2 | The plan: `edit` entries as one change, the question, the result | M | after step 1 |
| 3 | Commands, records and messages in a plan | S | after step 2 |
| - | Effects inside a script in a tree of its own | | not planned; a second count |

Before step 1: the event loop (dev.91.7.6); `edit` over several files
and 32 calls in a response (dev.92.1); what a command changed
(dev.92.1), because that is the cheaper remedy and must be in the count;
one `change` and the bound shown (dev.93.3). So **not in dev.92**, and in
dev.93 only as its last releases. No proof run is needed for it.

**What would make this a no:** the two shapes stay under a fifth; no two
tasks can be named; fewer than nine in ten trial scripts run at the
first attempt; the trial costs more tokens or more time than the calls
it replaces, as the edit pilot of November did; a look's answer cannot
be given as data without a second form of every tool's result; the
worker cannot be confined on a platform the harness ships for.

## Alternatives

- **Effects as the script goes, under an approved bound.** The accepted
  RFC's sketch. The person approves "changes under `src/gen/`, at most
  40", which is less than a list; a stop in the middle leaves a prefix;
  a resume needs a deterministic guest. Kept for a child, where it is
  the only thing possible.
- **A dry run up to the first effect, then ask at each effect.** A
  question in the middle holds the guest open across a person's absence.
- **A command prints a plan and the host takes it.** The door the
  accepted RFC refused: a command runs the project's code, so authority
  would pass to whoever wrote the repository. A guest has no file and
  no import; the plan's author is the model's script.
- **The model prints a plan with `run` and sends it again as calls.**
  Possible today. Every byte of the plan passes through the model twice.

## Compatibility and reversibility

A new tool, behind a setting, off by default. Removing it removes the
tool; no file format changes. A journal with a script's lines reads as
calls to a reader that does not know the tool.

## Unresolved questions

1. **Is `record` extracted and proved, or tested against the Lean
   file?** Default: tested. Proved would make it a rider of dev.93.3,
   called by nothing.
2. **A look's answer as data.** `search` gives hits and `read` gives
   text; the reading verbs of `kb` print text today. Default: only tools
   with a data form are offered inside a script.
3. **A script's own edits are invisible to its later looks.** Default:
   so, and said in the tool's description. An overlay would be a second
   store.
4. **A plan that puts a command between two edits is two changes.**
   Default: so, shown as two entries, each whole.

## Decision log

- 2026-12-27: drafted as one round of design on a parked subject, on the
  owner's doubt about a language of our own and their idea of a plan
  shown beforehand and taken whole. The guest stays parked; this draft
  says what it would be and where.
