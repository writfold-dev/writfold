---
rfc: "2026-12-26-terms-before-a-guest"
title: "Terms before a guest: a bound shown beforehand, a tree of its own, and what a command did; scripts stay parked"
status: draft
implementation: not-started
authors: [Fable]
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/1746"
milestone: null
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-26-harness-calculus"
  - "owner: accepted together with the other studies of 26 December 2026, then placed in milestones"
---

# RFC: Terms before a guest

## Summary

A proposal read for the [harness calculus](2026-12-26-harness-calculus.md)
ends with a scripting guest, `compose`: a small interpreter with no
authority of its own, in which a model writes loops over the kernel's
operations, and which is said to make the kernel complete.

**The verdict is: not now, and never as a primitive.** The reasons, and
what is built instead:

1. **It is not what makes the kernel complete.** A term of the calculus is
   already any finite composition. A model already writes loops: as
   several calls in one response, and as shell and Python in `run`. A
   guest adds no operation. In the calculus it is `exec` with an empty box
   whose only way out is the driver.
2. **What it would add is three properties, and none of them is the
   guest's.** That a person sees beforehand what a composition may do;
   that a composition's changes are taken whole or not at all; that what
   it read and changed is known. Each is a property of *any* term: a batch
   of calls, a child, a step of a plan, a command. They are designed here,
   for the calculus, without a guest.
3. **The measured loss in field use is knowledge, not turns.** Models
   compose in `run`. What is lost is which file changed from what to what.
   Giving that back is cheaper than any interpreter and is the first step.
4. **The evidence that would justify a guest does not exist yet**, and the
   one comparable experiment of this project went the other way. A counter
   in `writfold count` is specified; the parked
   [script runtime RFC](2026-12-18-script-runtime.md) keeps its rule for
   un-parking, sharpened.
5. **No language of our own**, now or then.

The calculus stands without this RFC's last section.

## Motivation: the claims, tested

| Claim | Verdict | Why |
|---|---|---|
| Without a guest the model is the loop, and a traversal takes 15 to 30 turns | not measured, and doubtful | One response carries up to 8 calls (`MAX_CALLS`, `crates/writfold-core/src/native/batch.rs:29`). Fifteen reads are two responses. A chain where each call depends on the last answer is the only case that costs a turn each, and nobody has counted those |
| So the model drops into `python3 -c` and the ledger goes blind | true | Seen: 103 of 127 commands of one session read files; 13 wrote them ([#1584](https://github.com/writfold-dev/writfold/issues/1584)). The remedy proposed for it is not the only one |
| Computational completeness in one turn, bounded by fuel | true and beside the point | `run` has it today. Fuel bounds steps of the guest; it bounds no effect, which is what a harness must bound, and the calculus bounds those for any term (`costs_sound`) |
| Every nested call is judged, with no new trust assumption | partly | The first half is `runs_bind` and holds of any caller. The second is false: the guest's confinement is new (the interpreter recommended for it had an escape found within two days of inviting attack, as its authors wrote), so is its determinism if a script is ever resumed by replay, and so is a worker process |
| It gives a typed lambda calculus with effect handlers | false | See the calculus RFC: one handler, an untyped client, first-order operations |
| Every later verb is ten lines of user space | partly | True of a definition in the surface, which needs no guest. A model writing ten lines per use is not a verb; a stored script is a tool, and has to be a reviewed definition anyway |

## What this project already tried

Two languages were built here for agents to write, and both were removed
on 21 November 2026 ([#54](https://github.com/writfold-dev/writfold/issues/54)).
The [mission](../writfold/mission.md) records the result: seven pilots
"found no measurable benefit over ordinary tools with good notes".

The edit pilot is the closest relative of `compose`: a recipe language
for edits, with a preview and an apply. On six tasks both arms were exact.
The arm with the language spent about an eighth more tokens, a quarter
more tool calls and half as much time again. Two causes, and both would
recur:

- **A language the model has never seen is paid for in every session**:
  thousands of tokens of its description, and errors no training
  prepared.
- **A round that the ordinary tool did not need**: write the recipe,
  preview, apply. The ordinary tool already had the safety property the
  language was built for.

What that language might have won (long kept text, counted near
duplicates, a move, exact bytes) was not in the tasks. So the lesson is
not that such a thing can never pay. It is that it did not pay where it
was tried, and that the next attempt owes a named task and a count first.

A known language removes the first cause and not the second.

## What others ship

Read from published documentation on 26 December 2026.

- Claude Code's Code Mode (experimental, off by default): JavaScript that
  calls tools. In the modes that ask, each call is checked under its
  tool's name; in the automatic mode a classifier reviews the code, not
  each call, and does not see values computed as it runs. The person sees
  the calls, not the code. A no at a prompt in the middle stops the code,
  and what finished stays. The code runs outside the sandbox. It stops
  after ten minutes. A session made with it resumes only with it.
- opencode has an `execute` tool that runs JavaScript to combine tools.

So it can be built, and the two hard questions of this RFC (a no in the
middle; what a person sees) have published answers that are the weak
ones: partial effects stay, and the person does not read the program.

## Behaviour: three properties of any term

### A bound shown beforehand

Every call a model makes declares what it may ask for; the judge decides
on that today. For a term of several operations the same is shown once:

- A term whose calls depend on no answer has an **exact list**
  (`plan_exact`): "delete these 4 files", "run these 3 commands".
- A term whose later calls depend on earlier answers has only a **bound**
  (`within_sound`): "reads under `src/`, changes under `src/gen/`, at
  most 40 operations, no command, nothing sent".
- A person who is asked approves the list or the bound once. While the
  judge passes the whole bound, nothing in the term is refused or asked
  again (`within_never_refused`). An operation outside it is refused and
  the term ends; it does not ask in the middle.
- The bound is the scope the driver runs the term in. A child's narrowed
  authority is the same thing (`scope_narrows`), and so is a plan step's.

In one sentence, for the guide: **nothing happens that was not shown or
bounded**.

Where it is used without any guest: `edit` with several files (an exact
list), a child (`spawn` shows the bound it runs under), a step of a plan
that names its tools.

### A tree of its own

A term that only changes files decides every preimage before its first
write ([one change over three stores](2026-12-26-one-change-three-stores.md)).
A term that runs a command cannot: the command's writes are not known
beforehand (`opaque_is_no_change`). For it, "all or nothing" needs its
writes to land somewhere else first.

- `spawn` with `"tree": "own"` is that today, for a child: a worktree,
  one diff, `adopt` whole or not.
- For a command, `run` gains `"tree": "own"`: the command runs with a
  copy-on-write layer over the work tree as its box. What it wrote is a
  list of files with digests. Taking it is one `change` whose preimages
  are the files as they stood when the command began; dropping it deletes
  the layer. It is measured before it is promised
  ([#1740](https://github.com/writfold-dev/writfold/issues/1740)):
  the cost of a layer against the two tree walks a command costs today.
- What cannot be taken back is never inside: an `emit` in such a term is
  returned as data ("would send this, there") and offered to the person
  after the tree was taken. A write to the memory is collected the same
  way and made when the tree is taken, because the records store has its
  own lock and no layer.

So the mixture the owner described falls out of the store, not of a mode:
a term that only looks needs neither bound nor tree beyond what its calls
need today; one that changes files gets the decision before the first
write; one that runs a command and wants all or nothing gets a tree.

### What a command did

The cheapest remedy for the loss seen in the field. A contained command's
result gains what the host observed, exactly, from the inventory it
already takes:

```text
exit 0
changed: 3 files (observed by the host)
  src/gen/a.rs   sha256 1a2b… -> 3c4d…
  src/gen/b.rs   absent -> 7a8b…
  notes.txt      sha256 9c0d… -> absent
```

- A file the command wrote and the model is shown (a digest and, if it
  asks, a diff) gives the agent a **view** of it, as a write of its own
  does. The next `edit` needs no read first.
- It is a fact the host observed, not the command's word, so it may
  renew a view. It is still no witness of what the bytes say: the model
  did not read them (`run_never_credits` stays).
- **What a command read is not given back.** It cannot be observed
  without tracing every open, which costs more than it is worth and is
  not reliable. A command that only reads leaves the model with its
  output, which is a derived value. This is said in the result, once:
  "what it read is not recorded".

## Proof obligations

No kernel for a guest. For the three properties:

| Law | Where | Statement | Planted mistake |
|---|---|---|---|
| `within_sound`, `within_never_refused`, `plan_exact`, `scope_narrows` | [Term.lean](2026-12-26-harness-calculus/Term.lean), checked | as above | the bound forgets the continuation; the scope is ignored |
| `own_tree_is_one_change` | `proofs/Calculus/Change.lean` | taking a tree of its own is a change whose preimages are the base; a file that moved since refuses the whole | taking over a file that moved |
| `emit_never_inside` | `proofs/Calculus/Term.lean` | a term run in a tree of its own performs no `emit`; each is in its result | an emit performed inside |
| `observed_renews_view` | `proofs/Calculus/Splice.lean`, with #1584's views | a file the host observed as written by the agent's own command, and showed, has a current view; one written by another has a lost one | any change renews a view |
| `observed_never_witnesses` | `proofs/Calculus/Run.lean` | an observed change meets no `saw:` requirement | |

`spec/HarnessFleet.tla` already models a child's tree and its adoption.
A command's tree is the same model with one writer.

Tested and unproved: the layer itself (that the command sees the tree
and writes only the layer), the inventory, the digests.

## If a guest is ever built

Stated so that it is judged before it is wanted.

### What would un-park it

`writfold count` gains a counter
([#1746](https://github.com/writfold-dev/writfold/issues/1746)).
It reads journals and nothing else:

- **Dependent chains**: runs of three or more calls by one agent in
  successive responses with no text to the person between them, where
  each response holds one call. Reported: how many, their length, the
  input tokens of the responses inside them.
- **Compositions in `run`**: commands that start an interpreter or a
  loop over files (`python3 -c`, `for … in`, `xargs`, `find -exec`), and
  how many of them wrote files.
- **Batches**: the distribution of calls per response.

A guest is un-parked when, over two weeks of real use **after** the
three properties above and the larger surface have shipped, dependent
chains still account for a fifth of input tokens, and two tasks are named
that neither a list in one call, nor one query, nor a command with its
changes given back can do. Then the parked RFC's trial applies.

The scripted sessions in this repository are tests of the engine, not
work, and counting them would say nothing. This is why there is no number
here.

### Which guest

The parked RFC's choice stands: a Python subset on an embeddable
interpreter, in a disposable worker process confined as a command with
nothing granted. Judged by: how well models write it (a known language,
the lesson above); a step count that bounds it; memory bounded; no clock,
no randomness, no files; a small supply chain; and that the process, not
the interpreter, is the wall. Not Starlark first: it is deterministic and
models write it worse. Not a language of our own.

### The hard parts

| Question | Answer |
|---|---|
| A permission question in the middle | **Designed away.** A script runs under a bound approved beforehand; an operation outside it is refused and the script ends. A question in the middle would need the guest held open across a person's absence |
| A stop and a resume without doing an effect twice | **Solved in the calculus, with a premise.** `resume_runs`: replay the journal's answers into the same script; no operation is performed twice. The premise is that the guest is deterministic. Without it: a stopped script is not resumed; its journal says what it did |
| What the person sees and approves | The bound, and for a term with an exact list, the list. Not the program: a person who must read code to approve it will not. This is why the bound must be enforced by the driver, not read off the code |
| Errors a model can repair | A refusal is a value the script reads (`refused_says_no`), with the same text as a refused call. An error of the guest itself names a line. **Unsolved**: whether models repair a failed script better than a failed call; nothing here measures it |
| A result too large | The script's value is cut as any result is, with its gap. What it read inside is not what the model saw: a derived value witnesses nothing |
| A rule that must see each call | It does. Each operation enters the driver as a call (`runs_bind`). The cost is one decision per operation, which bounds how many a script may make |
| Two scripts at once | **Unsolved**, and not needed: one script per agent at a time |

### A door that is not built

One could instead let a command in the sandbox call the driver through a
socket, so that any Python is a guest. Rejected: the command is the
project's code, not the model's. A test that the model runs could then
ask for operations in the model's name. Authority would pass to whoever
wrote the repository.

## Performance

| Path | Today | With this |
|---|---|---|
| A contained command | a sandbox start, two tree walks | the same, plus a digest of each file found changed (bounded: beyond 64 files or 16 MiB the rest are named without digests, and said so) |
| A command in a tree of its own | does not exist | to be measured against the two walks; not shipped if it is slower for a tree of 20 000 files |
| An edit after a command wrote the file | a read, then the edit | the edit |
| A term under an approved bound | one question per operation that asks | one question |

## Compatibility and reversibility

A command's result gains lines; nothing is removed. The parked RFC stays
parked and gains a note pointing here. Reverting removes the lines.

## Alternatives

- **Build the guest now, read-only.** It would be used, as anything
  offered is. It would also be a second way to read files that leaves the
  model with derived values where `read` leaves witnesses, and it
  repeats the experiment of November without the count that experiment
  lacked.
- **Calls that take a list** (`read` of several paths, `edit` of several
  files, `search` with several patterns). Taken, in the surface RFC. It
  is the applicative half of a guest with no interpreter.
- **One good query** (`kb find --each`, `search` with a filter). Exists.
- **Leave it to `run`.** That is today; the third property is what makes
  it honest.

## Evidence and tests

- The laws of the bound check (`sh check.sh lean` in the folder of the
  calculus).
- Accepted, for the part that is built, when a scripted session runs a
  command that writes two files and then edits one without a read; when a
  file another program wrote in between is refused with a lost view; and
  when the counter prints its three rows for a journal with a planted
  chain.

## Rollout

1. What a command changed, with digests and views
   ([#1740](https://github.com/writfold-dev/writfold/issues/1740)).
   It changes what admits an edit, so it rides a proof run, behind
   [#1584](https://github.com/writfold-dev/writfold/issues/1584).
2. The counter ([#1746](https://github.com/writfold-dev/writfold/issues/1746)).
   No kernel.
3. The bound, shown for a child and for a step of a plan
   ([#1747](https://github.com/writfold-dev/writfold/issues/1747)).
4. A tree of its own for a command, after its measurement.

## Unresolved questions

For the owner; a default is taken for each.

1. **The guest stays parked.** Default: yes, until the counter says
   otherwise.
2. **A command's observed writes renew the agent's view.** Default: yes,
   for a file it is shown. The stricter choice keeps every such file
   unseen until read.
3. **A tree of its own for a command** is offered only if its measurement
   holds. Default: so; else a child with its own tree remains the way.
4. **A term's bound is enforced and its program is not shown** for
   approval. Default: so.

## Decision log

- 2026-12-26: drafted beside the harness calculus, on the owner's doubt
  about a guest and three ideas of theirs (a plan beforehand, a
  transaction, the mixture), which are taken as properties of any term.
  A draft until the owner accepts it with the other studies of the day.
