---
rfc: "2026-12-27-followed-flows"
title: "Flows that were followed: skill, gate and flow, and three calculi with one bridge"
status: accepted
implementation: partial
authors: [Fable]
created: 2026-12-27
updated: 2026-12-31
issue: "https://github.com/writfold-dev/writfold/issues/1880"
milestone: "Harness: backlog"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Flows that were followed

The direction is the owner's; the design has had one study with an
outside model as its creative partner, one round on the question of one
calculus, and a closing round on the loop with the knowledge base and
the three remaining laws. Nothing is built; step 0 measures before
anything is wired.

## Summary

Whether an agent's result is right cannot be settled by asking another
model. Whether the agent **went the way that was described** can: it is a
property of the recorded trace, and a program decides it. This RFC makes
that the promise: **no change gets through unless the flow was
followed.** It does not promise that the result is good.

1. **Three declared things.** A *skill* is a text to load, and names the
   gates that belong to it. A *gate* is a program that says yes or no,
   with a receipt. A *flow* says which steps come in which order, and
   what each step needs: skills, gates, records, other flows.
2. **A person writes them all.** Writfold brings a starter set of files
   and hard-codes none of them. Growing the knowledge base and looking
   back on a run are flows like any other. The reflection step that is
   built in today becomes one of the examples: if it cannot be written
   as a flow, flows are not expressive enough.
3. **Where a run stands is derived**, from receipts, records and the
   session's ledger, against the bytes that are there now. No cursor is
   stored and the model's word moves nothing. A step whose subject has
   changed is owed again.
4. **Everything is decided in Core.** Hooks of another host and
   Writfold's own harness carry out the same decisions.
5. **Three calculi and one bridge**, not one large one: what is known
   (ontology), what was done and is owed (flows), what may happen now
   (runtime), and theorems about where they meet.

## Motivation

An agent sometimes loads the skill and the guidelines a task needs, and
sometimes misses them. Rules in prose are advice. [Flows](2026-12-19-flows.md)
gave a file whose rows compile to guard rules; that holds an edit back
until a skill is loaded. What is missing:

- **Which flow is this?** Nothing recognises it. A row speaks when an
  effect comes, which is late, and never for a task that only reads.
- **Used, not only loaded.** That a search ran is recorded. Whether it
  found anything, and whether that was read, is not asked.
- **Resuming.** The state is given at a session's start and can be lost
  later without anyone seeing it.
- **Many notions for one idea**: guard rules, policy files, plan
  templates, triggers in a skill's description.

## Behaviour

### What a person writes

In the words of the [vocabulary language](2026-12-26-a-surface-for-the-vocabulary.md):
a flow reads as a lifecycle whose subject is a run. The names are
examples.

```text
flow task "One task, from the question to the pull request" {
  on "/task"
  starts entered
  entered   -> known       needs flow research
  known     -> changed     needs flow change
  changed   -> delivered   needs flow deliver
  delivered -> done        needs flow learn
  final done
}

flow change "A change to a service" {
  on "/change"
  on words "change" | "fix"
  on read, write "services/**"

  starts entered
  entered    -> framed      needs skill change by host
  framed     -> researched  needs search in repos internal
                            needs similar | none similar | none found
  researched -> edited
  edited     -> verified    needs gate unit, gate lint
                            needs covered each guideline for each touched file
  final verified
  through researched: entered -> edited

  before write "services/**": at researched, live each guideline for the file
  before "git commit", "git push": at verified
}

flow learn "What stays from this task" {
  starts entered
  entered -> grown      needs skill grow-kb, gate findings-have-sources
  grown   -> reflected  needs skill reflect, gate reflection-written
  final reflected
}
```

A flow inside a flow is unfolded; no flow contains itself.

### Which flow it is

A prompt cannot be proved to be understood, so the guarantee never
rests on that. Every way in only **adds** obligations, so a wrong one
wastes tokens and lets nothing through.

| Way in | What it gives |
|---|---|
| **Named**: `/change` | the whole guarantee, from the prompt on |
| **Matched**: declared words, compared by the host without a model, and shown | the same from the moment it is shown; one word leaves it. In the harness the words become the flow's name while they are typed, before Enter |
| **Effect**: a first read or write under a path | the net below: the refusal names the flow |
| **State**: a session that starts where a run is open | the run's state |

When none applies the host says so: `flow: none`. The model may enter a
flow and may not leave one; leaving is the person's.

### What is seen

```text
task  ✓ research  ▸ change 2/4: tests  ○ deliver  ○ learn
```

A step that is owed again loses its mark. A refusal names what is
missing and a next step that is itself allowed. At the end there is an
account of about ten lines: the steps, what the agent stated (similar
places, "none found"), what was waived and by whom, what was not
checked.

### Three levels, and an honest limit

- **It happened**: loaded, searched, ran. Certain.
- **It was used**: a stated reference counts only if the place exists,
  was among the search's hits and was read in this run. This turns an
  omission into a false statement with an author, on record. It does not
  show that the place is relevant.
- **It was understood**: not checkable. A rule that a program can test
  belongs in a gate, and the account lists what no gate answers.

### What the host does by itself

Loads the skill of a step, gives the guidelines for the touched files,
runs a gate when a step ends or before a guarded act (not after every
edit), tracks where the run stands, refuses. Research, writing, and
saying which places are similar stay with the agent.

### The loop with the knowledge base

A flow reads from the knowledge base and leaves findings, reflections,
proposals and receipts in it, in Git, where the next run starts. Today
`research.backfilled` and `run.reflected` are built-in run-record checks
spliced through `plans/required.toml`. Under this design they become
starter files a person can change or delete (`flow learn` above, with
its two skills and two gates). Both steps keep an explicit empty exit so
a run that uncovered nothing new never has to invent a record:
`findings-have-sources` takes either tracked claims whose cited sources
exist at their present bytes and were read in this run, or `no findings`
on the run; `reflection-written` takes a reflection on the run with
either a cited proposal or `no proposal`.

Four standings across the flow ↔ KB boundary keep the loop from
self-justifying, bypassing its own gates or undoing earlier steps:

| What is written | Provenance and pin | Meets `learn`'s window check? | Meets a flow's settled requirement? | Changes the active flow? |
|---|---|---|---|---|
| A passing note (ledger, scratch, hook draft) | local, untracked | no (`local_note_meets_nothing`) | no | no |
| A model finding or claim (`record`, `propose`, or `proposals accept` by another model session) | `author: model`, pinned to cited subject bytes | yes, while cited bytes match (`claim_meets_learn_not_settled`) | **never** — neither in this run nor in a later one (`loop_proves_no_claim`) | no |
| A reflection's proposed change to a flow, skill or gate | `author: model`, in `proposals/` | yes (for `reflect`) | no | **never** until an operator accepts it (`proposal_changes_no_flow`) |
| A gate-verified or operator-settled record | `gate` receipt or `author: operator` (or kept), pinned to cited bytes | yes | **yes, while the cited bytes have not moved** (`moved_subject_stales_settled`) | yes, when an operator edits or accepts `.writfold/` |

Three consequences hold the boundary together:

1. **Cross-run curation does not launder a claim.** Under
   [who said it](2026-12-26-who-said-it.md) and
   [many writers, one knowledge base](2026-12-26-many-writers-one-kb.md),
   a second model session that curates the queue (`proposals accept`)
   replays `record` with *that* model's author (`author: model`). The
   claim becomes a tracked KB file that `find` and `context` show with
   its author and citation, and its provenance stays `model`: a flow
   requirement that asks for settled knowledge still declines it until a
   gate checks it against the cited bytes or an operator vouches for it.
   Across any number of model runs and code edits with neither a gate
   pass nor an operator act, settled knowledge never grows
   (`loop_proves_no_claim`).
2. **No flow or gate bypass.** A reflection proposes a change to a flow,
   skill or gate; it does not edit `.writfold/`. Editing `.writfold/`
   inside a session moves the policy pin (`pin_moved_denies`) and
   refuses rather than admits, while a queued proposal leaves the active
   flow's obligations untouched (`proposal_changes_no_flow`). When a
   person later accepts a change to a flow or guideline, its bytes move:
   any open step that reads it becomes owed again at the new bytes, and
   earlier receipts stay untouched history.
3. **No self-undo or livelock.** In `task` (`research -> change ->
   deliver -> learn`), `learn` runs after `change` and `deliver` stand.
   Because `learn` writes only run entries (`runs/`, outside every
   gate's subject) and claims or proposals (disjoint from code trees and
   pinned `.writfold/` definitions), none of `learn`'s writes moves the
   subject of an earlier step (`stratified_no_deadlock`). If `learn`
   wrote into a code gate's scope or rewrote a live guideline directly,
   finishing `learn` would move `change`'s subject and reopen `verified`
   (`unstratified_learn_undoes_verified`). The lint checks both
   premises: `owes` has no cycle, and no later step writes a subject an
   earlier step reads.

### Under hooks of another host

The same flows and the same decisions, with less reach:

| | Hooks | Writfold's harness |
|---|---|---|
| Refuse an edit by the edit tool | yes | yes |
| A write by a shell command | found afterwards | reported with the call; the sandbox can hold it |
| Load a step's skill | short texts only | yes |
| Hold back an answer that only reads | no | to be decided |
| The flow's name before Enter | no: a line after the send | yes |

## The calculus

    a ::= skill s | gate g(u) | record q
    F ::= 1 | a | F then G | F and G | F or G
        | each x in U: F(x) | when c: F | at most n times until c: F
        | child(scope) F | before E: F

**Meaning.** Over the world as it is now and the trace so far, a flow
stands as `yes`, `no` or `unknown`, with whether a waiver was used, and
with the steps that are possible next. An effect in `E` passes only if
every flow it is guarded by stands at `yes`. `unknown` never passes.

**"Then" is two things.** *Causal*: `G` worked on what `F` produced, so
when `F` is done again, `G` is owed again (research, then change).
*Independent*: each keeps its own evidence, so only the stale one is
owed again (tests, lint). The person writes the first as a step and the
second as a list in one step.

**Two readings of `record q`.** A step of a flow that relies on project
knowledge asks for a *settled* record (`gate` or `operator`, fresh at
its cited bytes); `learn`'s own exit step asks only that *this run*
recorded its sourced claims or `none`.

**Two readings of "done".** A guarded write needs what is *live* in the
agent's context now. A commit needs what *stands*: recorded, and its
subject unchanged. So a compaction before a commit does not make the
agent load everything again.

| Law | Status |
|---|---|
| An effect passes exactly when all it owes holds | proved in Core (`admit_pass_iff`) |
| More flows, or entering one, never let more through | proved in Core (`more_never_admits`, `flow_adds_no_pass`) |
| What is stale does not count | proved in Core (`stale_load_never_meets`) |
| No deadlock: if steps owe only earlier steps and no later step writes an earlier step's subject, an allowed plan reaches the effect and keeps earlier steps standing | drafted, `no_deadlock`, `stratified_no_deadlock` |
| A cut of the conversation never changes the verdict on a durable act; a change of its subject does | drafted, `cut_never_turns_durable`, `moved_turns_durable` |
| A pass on a waiver names what was waived | drafted, `waiver_names_what_it_passes` |
| The next step that is named is allowed and leads nearer | drafted, `next_allowed_and_nearer` |
| Evidence of two children on disjoint files survives their merge; a gate spanning both is owed again | drafted, `disjoint_children_survive_merge`, `spanning_gate_owed_after_merge` |
| The loop makes none of its own claims true, stales settled findings when their subject moves, and changes no flow by a proposal | drafted, `loop_proves_no_claim`, `moved_subject_stales_settled`, `proposal_changes_no_flow` |

The drafts are in [FollowedFlow.lean](2026-12-27-followed-flows/FollowedFlow.lean)
with twelve planted mistakes in [mutants.py](2026-12-27-followed-flows/mutants.py)
(core Lean 4.35, no `sorry`, `sh check.sh lean`), on a trace-and-KB
model; the term evaluator and its link theorems belong to step 5
([#1887](https://github.com/writfold-dev/writfold/issues/1887)).

**What it cannot say, on purpose.** "The same test failed before the fix
and passes after": two past worlds; a gate that compares two trees.
"Until it is 15% faster": a gate measures, the flow repeats within a
bound. "The reviewer has not seen the author's notes": a child whose
scope cannot read them.

## One calculus or three

| | Question | Today |
|---|---|---|
| Ontology | What is known, and does it fit? | [rules over records](2026-12-26-rules-over-records.md) |
| Flows | What was done, and what is owed? | this RFC |
| Runtime | What may happen now? | [the harness calculus](2026-12-26-harness-calculus.md) |

One calculus would state everything in one judgement. The three differ
in kind, though: formulas over a fixed state, evidence over a trace, and
steps of several workers at once. Merged, each change would reopen every
proof, and the knowledge base could no longer be judged without the
runtime. **Three, sharing the words for verdicts, with one bridge.**

The bridge owes:

1. **A rule is read where it is used.** A verdict that rests on a rule
   over records names the records it read; while they are unchanged the
   verdict is the same.
2. **Checked, then changed.** If anything a verdict read has changed
   before the act starts, the verdict is void and is made again.
3. **A child only narrows.** A flow followed by a child counts for its
   parent if the child's scope was within the parent's, and what it
   touched has not changed since; evidence of two children on disjoint
   files survives their merge, while any gate whose subject spans both
   is owed again on the merged tree (`disjoint_children_survive_merge`,
   `spanning_gate_owed_after_merge`); a waiver stays visible.
4. **No claim proves itself.** What a run writes into the knowledge base
   with a model's author — directly, into the proposals queue, or by
   another model session replaying a proposal — meets no requirement of
   a flow that asks for a settled record, in that run or any later one,
   and changes no active flow (`loop_proves_no_claim`,
   `proposal_changes_no_flow`). A finding counts as settled only with a
   gate pass or an operator witness on its cited bytes, and ceases to
   count as soon as those bytes move (`moved_subject_stales_settled`).

**What to build on.** DCR graphs (Hildebrandt and Mukkamala, 2010): a
later event can make a finished step pending again; there by events,
here by bytes. Build systems (Mokhov, Mitchell and Peyton Jones, 2018):
up to date is derived from recorded hashes; there with trusted tasks,
here with an actor nobody trusts. Logics of authorisation (Abadi and
others, 1993): "A says"; there nothing is ever withdrawn. These were
named by the outside model and have not been read again.

## What goes

Hand-written guard rules (they remain as what a flow compiles to),
policy files, plan templates (they become flows), triggers in a skill's
description, and the built-in `research.backfilled` and `run.reflected`
step requirements (they become starter flows and gates). A goal stays in
the harness: it holds a session to an end, and a flow says the way.

## Rollout

Before anything: **measure** ([#1882](https://github.com/writfold-dev/writfold/issues/1882))
whether an agent changes an edit after it was made to load a guideline.
If it nearly always sends the same edit again, the order of steps buys
little, and only the stated references and the account are worth
building.

| Step | Issue | What | Size | Proof run | Under hooks |
|---|---|---|---|---|---|
| 0 | [#1882](https://github.com/writfold-dev/writfold/issues/1882) | Measure whether an agent changes a refused edit after loading a guideline | S | no | |
| 1 | [#1883](https://github.com/writfold-dev/writfold/issues/1883) | Ways in, `flow: none`, the pipeline and the account | M | no | yes |
| 2 | [#1884](https://github.com/writfold-dev/writfold/issues/1884) | Stated references to similar places, checked (recipe first, then Core check) | S, then L | no, then yes | yes |
| 3 | [#1885](https://github.com/writfold-dev/writfold/issues/1885) | Guidelines with `applies_to`, live for each file | M | no | yes |
| 4 | [#1886](https://github.com/writfold-dev/writfold/issues/1886) | Flows in flows, host steps, the lint against deadlock and subject undo | M | no | in part |
| 5 | [#1887](https://github.com/writfold-dev/writfold/issues/1887) | The calculus of flows and the bridge in `proofs/` | L | **yes** | |
| 6 | [#1888](https://github.com/writfold-dev/writfold/issues/1888) | Growing the KB and reflection as ordinary flows; built-in `run.reflected` / `research.backfilled` retired (`writfold kb init --example learn`, `record.settled:<id>`, `propose flow`) — built | M | no | yes |
| — | [#1889](https://github.com/writfold-dev/writfold/issues/1889) | Sealed gates an agent cannot edit, with a measured mutant-catch rate (experiment first) | M | experiment: no | in part |

Steps 0, 1, the first slice of 2, 3, 4 and 6 compile to or compose what
Core has and need no proof run of their own; step 5 (with the Core
kernel of step 2's full check) rides a scheduled proof cut after the
ontology rules and runtime calculus land. No release is promised here.

## Compatibility and reversibility

A `writfold-flow/1` file is rewritten once by `kb migrate`. A flow —
`learn` included — can be changed or taken away by a person at any time;
its records stay.

## Alternatives

- **A model that sorts prompts into flows**: a guess nobody can check,
  in the place where the guarantee starts.
- **A stored cursor**: wrong as soon as somebody edits a file by hand.
- **One calculus**: see above.
- **Several agents build and others compare**: strong, and more tokens
  than most people have.

## Unresolved questions

1. **The three laws that were to be stated, the loop's first.** Decided:
   stated and checked in `FollowedFlow.lean`, with twelve planted
   mistakes in `mutants.py`.
2. **Is `record q`, a requirement on records, enough for "findings are
   recorded with a source"?** Decided: it checks the record side (that
   `@run` recorded a reflection and either a claim with a citation field
   or `no findings` / `no proposal`, while keeping claims distinct from
   settled records). It does not check that the cited bytes exist in the
   code tree and were read in this run: Law Q reads the KB view, not the
   code tree or the session ledger, so that check stays a gate
   (`findings-have-sources`).
3. **Hosts that load a skill by themselves: does that stay a judge beside
   the runtime, or does it become a step of it?** Default: a judge
   beside the runtime; a host's load is reported into the trace like any
   other witness, so the three calculi stay apart.
4. **Does the first version write `.vocab` files, or print them from
   TOML?** Default: follows the vocabulary rollout (`dev.91.7.7` prints
   `.vocab` from TOML; `dev.92.2` reads `.vocab` after `kb migrate`,
   with no second notation in between).
5. **How often may gates run by themselves before people switch them
   off?** Default: when a step ends and before a guarded act, never
   after every edit.

## Decision log

- 2026-12-27: the owner's direction: guarantee the way and not the
  result; an explicit trigger is fine; everything a flow contains is
  defined by its user; execution feeds the knowledge base; all of it in
  Core, for every host.
- 2026-12-27: a study of two rounds with Gemini Carbon, which went first
  with a design of its own. Taken from it: a position that is derived,
  `through`, the tests of a stated reference, that a step which stands
  is still compared with the present bytes. Dropped after its traces:
  the run as the only window for evidence, long host steps under hooks.
- 2026-12-27: one round on "one calculus or three". It argued for three
  and a bridge (its own confidence: 0.88), and gave the three things
  that belong elsewhere. Its references to files and papers were not all
  checked. The law on the loop was not in its answer and is ours to
  state. Two models that agree prove nothing.
- 2026-12-27: closed the law on the loop with the knowledge base and the
  two remaining trace laws in `FollowedFlow.lean`, with twelve planted
  mistakes in `mutants.py`. Ruled: a model's finding — written directly,
  queued in `proposals/`, or replayed by another model session — keeps
  `author: model`, meets `learn`'s own window check while its cited
  bytes match, and never meets a flow's settled requirement or alters an
  active flow (`loop_proves_no_claim`, `proposal_changes_no_flow`); a
  settled finding goes stale when its cited bytes move
  (`moved_subject_stales_settled`); `learn` runs as an ordinary flow
  without undoing `verified` because run entries and claims are disjoint
  from code gates and pinned `.writfold/` files
  (`stratified_no_deadlock` against `unstratified_learn_undoes_verified`).
  Also proved: `next_allowed_and_nearer` and
  `disjoint_children_survive_merge` (with
  `spanning_gate_owed_after_merge`), and settled question 2 (`record q`
  checks the record side; verifying cited code bytes and session reads
  stays a gate).
- 2026-12-27: accepted under the owner's standing policy (the owner
  accepts RFCs by default and reviews afterwards), for [#1880](https://github.com/writfold-dev/writfold/issues/1880).
- 2026-12-31: implemented step 6 ([#1888](https://github.com/writfold-dev/writfold/issues/1888)):
  retired built-in `run.reflected` and `research.backfilled` step
  requirements (refused with guidance pointing to `--example learn`,
  leaving `window.cited` as the generic step-window check); added the
  editable starter `learn` flow (`writfold kb init --example learn`:
  `learn.toml`, `grow-kb` and `reflect` skills, `findings-have-sources`
  and `reflection-written` mechanical gates); stamped `author` on
  witnessed KB writes and added `record.settled:<id>` enforcing
  `loop_proves_no_claim` and `moved_subject_stales_settled` (only
  operator-settled/kept records or fresh passing mechanical gate receipts
  at matching cited bytes meet it); and added `writfold kb propose flow`
  so reflections propose flow changes through `proposals/` without
  altering `.writfold/flows/` until an operator accepts them.
