---
rfc: "2026-12-26-a-run-without-a-plan"
title: "A run without a plan: one requirement word, `plan.set`, and the stated relation of rules, plans, profiles and goals"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: https://github.com/writfold-dev/writfold/issues/1721
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A run without a plan

From an outside read of the architecture, tested against v0.6.0-dev.91.7.1.
The read said three things about how work is bound: that four engines of
obligation overlap, that a run without a plan passes the plan's
requirements, and that a skill loaded at the first write comes too late. The
second is true and small. The first is mostly a matter of saying what is
already so. The third is an opinion about models with a cheap measurement.

## Summary

One requirement word is added: **`plan.set`**, with `plan.set:<template>`.
It is unmet with no current run, unmet for a run without a plan, unknown
when the plan does not read. A rule or a flow row puts it where the project
wants a plan to be owed: on the first write, on the first read of source, at
the stop.

Nothing else is added. No site at intake, no fifth engine and no merge of
the four that exist. This RFC also writes down, once, how those four relate,
so that the next design does not have to guess.

## Motivation

A project with a plan template and this rule:

```toml
event = "stop"
require = ["run.current", "step.met", "plan.fresh"]
action = "block"
```

A scripted session creates a file, sets no plan and ends: `status: done`,
exit 0. `step.met` is "the plan's current step owes nothing", and a run
without a plan has no step
(`crates/writfold-core/src/guard/require.rs:28`). The
[hooks guide](../guide/hooks.md) says so and advises `run.current` or
`gates.met` beside it; a run without a plan does owe every gate of its
repository. What a project cannot say is that the plan itself is owed. Its
required start steps, its unskippable research step and its `reflect` step
exist only after `plan set`, so the one policy that makes them binding is
missing.

**What the read got wrong.** A goal was not invented to close this hole: a
goal holds a session over turns, a stop rule ends one. And nothing needs to
be unified to close it.

## The four, and how they relate

| | What it is | Does it oblige? | How a rule reads it |
|---|---|---|---|
| A guard rule; a flow row (which compiles to one and adds no word, `flow_adds_no_pass`) | a requirement on an effect or on the end of a turn, at a site | **yes, and it is the only thing that does** | — |
| A plan | the record of the steps a run walks, and which gates each owes | no: "Writfold records; the agent walks" | `step.met`, `step.settled`, `plan.fresh`, `gates.met`, and now `plan.set` |
| An agent profile | the definition of a child: its skills, tools and plans | no | `invocation.prepared:<profile>` |
| A goal | the operator's stated end, held by the harness over turns | in the harness only: it continues a session, it refuses no effect | it reads Core's gates and plan; no rule reads it |

One model of obligation, three sources of facts. A child without a profile
is bound to no step, and
[the plan on a screen](2026-12-26-the-plan-on-a-screen.md) says why a record
of that would cost more than it tells; a project that wants every child
bound writes `kinds = ["spawn"]` with `invocation.prepared:<profile>`. That
stays as it is.

## Proof obligations

- **Kernel:** `writfold_core::guard::require::plan_set(read: Looked,
  planned: bool, named: bool) -> Fact`. `Looked::No` gives `Unmet`,
  `Looked::Failed` gives `Unknown`, `Looked::Read` gives `Met` only when
  `planned && named`. `named` is true when the word names no template, else
  when a root splice of the run is of that template.
- **Theorems.** They are checked: the draft
  [`PlanSet.lean`](2026-12-26-a-run-without-a-plan/PlanSet.lean) beside
  this file holds `planSet`, with `step_fact` restated as it is, and proves
  each of these with Lean 4.35, core only (`sh check.sh lean`; no `sorry`,
  and no axiom beyond `propext` and `Quot.sound`). When the kernel lands
  they join the guard's requirement laws with the link theorem
  `plan_set_implements`.
  - `plan_set_met_iff`: met exactly for a plan that read, exists and is of
    the template asked for.
  - `no_plan_never_set`, `no_run_never_set`.
  - `unread_plan_never_set`: unknown exactly when the plan did not read;
    `unread_never_admits`.
  - `step_met_without_plan`: the fact this RFC starts from, stated.
  - `planned_step_met`: where `plan.set` is met, `step.met` is met only
    when the plan has no current step or the step owes nothing. Beside
    `plan.set`, a step is never met for want of a plan.
  - `pair_needs_a_plan`: a rule that requires both never passes a run
    without a plan.
  - `planned_iff`, `named_iff`: the two facts as folds of the run's plan
    records. A template spliced under a step does not make the plan its
    own.
  - `plan_set_monotone`, `named_monotone`, `planned_any_order`,
    `named_is_planned`, and `met_stays_met`: records are create-only, so a
    met answer stays met while the plan reads, in whatever order two
    clones' records are read.
- **Mutants** ([`mutants.py`](2026-12-26-a-run-without-a-plan/mutants.py)):
  nine planted mistakes, each refused by Lean at the laws it names and at a
  ground case: a run without a plan is set; the template is ignored; an
  unread plan is set; an unread plan is quietly unmet; no run is set; an
  unknown admits; only an unbroken row of splices is a plan; a splice under
  a step names the plan; a `done` record is a plan.
- **Model:** none changes. `spec/RunGraph` already holds that splices are
  create-only and that the fold is independent of order; `plan_set_monotone`
  is its consequence, stated in Lean.
- **Tested and unproved:** the word's parser and `kb lint`'s rows, the
  listing of the plan folder, the text of the refusal.
- **Referent:** the plan of the run that is current for this session and
  work tree, chosen by the resolver `run.current` uses.
- **Universe:** the run's `plan/` folder; a file there that does not read
  makes the fact unknown.
- **Site:** `pre-tool-use` and `stop`, on both hosts. Unknown takes the
  rule's action, as every unknown does.

Tracked as [#1722](https://github.com/writfold-dev/writfold/issues/1722),
placed at the curation.

## Behaviour

```toml
# .writfold/flows/change.toml
[[before]]
id = "planned"
kinds = ["write"]
paths = ["src/**"]
require = ["run.current", "plan.set"]
say = "A change to source is made under a plan."

[[before]]
id = "plan-with-skill"
commands = ["writfold kb plan set", "writfold kb plan use"]
require = ["saw:skill:design"]
say = "A plan is chosen with the design guideline read."

[[stop]]
id = "settle"
require = ["run.current", "plan.set", "step.settled"]
kinds = ["write"]
say = "A turn that wrote does not end without a plan and its step settled."
```

```text
✗ refused at pre-tool by rule change.planned
  owes  a plan for this run (plan.set)
  next: writfold kb plan set <template>      templates: change, hotfix
```

The generated text of the flow is in the start packet, so the model reads
"a change to source is made under a plan" before it reads the task's files.
That is the intake: it says, it does not refuse. A prompt cannot be refused
for want of a plan, since the plan is chosen after the task is read.

**The skill that comes too late.** With these rows the order is: the first
write is refused for want of a plan; `plan set` is refused once while the
harness loads `design` (`native::policy::prerequisite`,
`SatisfyThenRefuse`); the plan is set; the write is made. The skill is in
the conversation before any file is changed. A project that wants it before
any source is read puts `plan.set` on `kinds = ["read"]` with its paths.
Both are rows, not code.

Whether a model that has already settled on an edit changes it after such a
load is not known. The read says "almost never"; nothing was measured. The
measurement is small and is its own issue: over a session's journal, for
each skill the host loaded before a refused write, is the next write to that
path byte-equal to the refused one? A scripted journal can only test the
counter; the answer needs journals of real sessions, read where they lie,
giving counts only.

## Core, the harness and Claude Code's hooks

| | Native harness | Core under Claude Code's hooks |
|---|---|---|
| `plan.set` judged | by the guard site, in process | by `writfold kb hook pre-tool-use` and `stop`: the same kernel |
| The first write without a plan | refused, `next:` names the templates | the same refusal, as the hook's deny |
| The skill owed at `plan set` | the host loads it and refuses once | the refusal names the load; the model makes it. Weaker: one more step the model must take, and said so in the guide |
| The start packet's sentence | injected at session start | injected by the `SessionStart` hook |
| A stop without a plan | the turn is continued, up to the rule's `limit` | the `Stop` hook blocks, up to the same `limit` |

1. The fact is Core's and holds with no harness; `writfold-core`.
2. Nothing here is known only to a harness.
3. A hook knows as much as the harness; only the host's own load of a
   skill is missing there.
4. Where a plan is owed is a project's rule: `kb init --example strict`
   gains the three rows above.
5. Another harness that used Core tomorrow would get all of it.

## Cost on the hot paths

A rule that judges every write, or every read, is on the hottest path there
is. Today a requirement such as `step.met` makes the hook open the index.

- `plan.set` is answered from one listing of `runs/<run>/plan/`, without
  the index.
- Once met it is remembered for the session in the hook's local state
  (`plan_set_monotone` is what makes that sound).
- Budget: a `pre-tool-use` call whose only requirement is `plan.set` stays
  under 10 ms on a KB of 20,000 records, met or unmet (measured on
  v0.6.0-dev.91.7.1: a call with no rule is under 10 ms).
- Better than now: the same two steps would serve `run.current` beside it,
  so the commonest pair of words needs no index at all.

## Compatibility and reversibility

A KB without the word reads as before. `step.met` keeps its meaning. A
project that adds the rule is told at once, by the refusal, what to do; no
record changes and nothing migrates.

## Alternatives

- **Make `step.met` unmet without a plan.** It would turn every project
  that has no plans into one that owes them, and the word would stop
  meaning what it says.
- **A site at intake that refuses the prompt.** There is nothing to judge
  yet; a session that only answers a question owes no plan.
- **One engine for rules, plans, profiles and goals.** They are not four of
  one kind. A merge would move the harness's goal into Core, where a hook
  cannot hold it, or Core's plan into the harness, where Claude Code would
  lose it.
- **Bind every child to a step.** Declined for now, as the plan screen's
  RFC explains.

## Evidence and tests

The scripted run above with the rule: refused, plan set, settled. The
two-host fixture for the same rows. `kb lint` for the word and for a
template it names that does not exist.

## Rollout

1. The kernel and its laws: #1722, placed at the curation.
2. The word in rules, flows, lint, `guard status`, `kb policy`, the
   refusal, the start packet, the example and the guide's table. No proof
   run.
3. The measurement of the late skill, when journals of real sessions can
   be counted.

## Unresolved questions

1. **Owner:** should `kb init --example strict` ask for a plan on every
   write, or only under the paths a project names? Default: only where
   `paths` say.

## Decision log

- 2026-12-26: The laws are checked by Lean beside this file, with nine
  mutants.
- 2026-12-26: Drafted. Ruling so far: `plan.set` is Core's, with its law;
  placed at the curation.
- 2026-12-26: No release is promised for the kernel: all studies come back
  first, and one curation places it.
- 2026-12-26: Accepted by the owner. The kernel's draft is checked by Lean and
  read a second time before it is built.
