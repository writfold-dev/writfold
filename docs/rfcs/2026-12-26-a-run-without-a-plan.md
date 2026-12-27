---
rfc: "2026-12-26-a-run-without-a-plan"
title: "A run without a plan: one requirement word, `plan.set:<template>`, and the stated relation of rules, plans, profiles and goals"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-27
issue: https://github.com/writfold-dev/writfold/issues/1721
milestone: "v0.6.0-dev.92.1"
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

One requirement word is added: **`plan.set:<template>`**, which may name
several templates (`plan.set:change,hotfix`). It is met when the run holds
the steps of one of them, as a plan folder of the project had it: by where the
template's bytes came from and by the digest of the snapshot the run keeps,
never by the template's name alone. It is unmet with no current run and for
a run that holds none of them, and unknown when a record of the run's plan
does not read. A rule or a flow row puts it where the project wants a plan
to be owed: on the first write, on the first read of source, at the stop.

There is no plain `plan.set`. Nothing in a run tells a plan from the steps a
skill brings or from the steps every plan starts and ends with, other than
the project naming it; so the word names it.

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
| A plan | the record of the steps a run walks, and which gates each owes | no: "Writfold records; the agent walks" | `step.met`, `step.settled`, `plan.fresh`, `gates.met`, and now `plan.set:<template>` |
| An agent profile | the definition of a child: its skills, tools and plans | no | `invocation.prepared:<profile>` |
| A goal | the operator's stated end, held by the harness over turns | in the harness only: it continues a session, it refuses no effect | it reads Core's gates and plan; no rule reads it |

One model of obligation, three sources of facts. A child without a profile
is bound to no step, and
[the plan on a screen](2026-12-26-the-plan-on-a-screen.md) says why a record
of that would cost more than it tells; a project that wants every child
bound writes `kinds = ["spawn"]` with `invocation.prepared:<profile>`. That
stays as it is.

## Proof obligations

- **Kernel:** in `crates/writfold-core/src/guard/require.rs`, pure and
  extractable. The fold is Core's; `writfold-kb` reads the files and hands
  it what it read.

  ```rust
  pub enum Origin { Project, Given }          // a template of a plan folder of the project | any other bytes
  /// One splice of the run, as it was read: at the root or under a step.
  pub struct Spliced {
      pub template: u32,    // the template's name, as a number: one number a name
      pub origin: Origin,
      pub required: bool,   // the run recorded the template as a required one when it was spliced
      pub reads: bool,      // the record read, and the digest it ends with holds
      pub snapshot: bool,   // the snapshot it names was read and hashes to the digest it names
  }
  pub fn holds(want: &[u32], s: &Spliced) -> Fact
  pub fn plan_set(read: Looked, want: &[u32], splices: &[Spliced]) -> Fact
  ```

  This is the kernel of the draft, field for field: the rule's list of
  templates and each splice's template are the kernel's, and so is the
  question whether a splice's template is one the rule names. The caller
  numbers the names, one number a name, the same for the rule's list and
  for the records; that numbering is the part that is tested and not
  proved.

  `holds` is `Unknown` for a record that did not read; `Met` for a
  template the rule names, from the project, that is not a required one
  and whose snapshot is the bytes it names; `Unknown` for such a record
  whose snapshot did not read or is other bytes; `Unmet` otherwise.
  `plan_set` is `Unmet` with no current run, `Unknown` when the plan
  folder could not be listed, and otherwise `Met` when one splice is, else
  `Unknown` when one is, else `Unmet`.

  *Where a template comes from.* `Project` is a template of a plan folder
  of the project: the KB root's, or the one of the repository the run is
  about. Both count for a rule of that repository; a name that both
  define is refused by the verbs, as now, so a name has one source, and
  the record says which. `Given` is everything else: bytes handed to the
  verb, and a skill's own plan spliced when the skill loads. A skill's
  plan never names a template of a rule, whatever it is called.

  *`required` is the run's.* It is what the run recorded: whether the
  template was a required one by the run's pin of the project's required
  file that was in force when the template was spliced. The project's file
  as it reads now is not asked, and neither is a later pin, so a change of
  that file or a repin neither sets nor unsets the word for a splice that
  exists (`met_stays_met` is about the run's records, and they are all it
  needs). `kb lint` reads the file as it is now, for the rule.

  The first draft judged a plan by `planned && named`, with `named` true
  for a root splice of the template's name. A second reading found that a
  name is no evidence of where a template's bytes came from, that the plain
  word was met by any root splice whatever made it, that an order of two
  verbs could leave the named word unmeetable, and that a listing of file
  names cannot say whether a record reads. That kernel and its laws are
  withdrawn.

- **What makes it reachable.** A witness may be at the root or under a
  step, written by `plan set` or by `plan use`. So from a run without a
  plan `plan set <template>` meets it; from a run that has a plan, whatever
  made its root (another template, a skill's own plan spliced on load,
  bytes handed in), `plan use <template>` meets it while the run has a
  current step. No order of the two verbs, of a skill's load and of the
  required templates leaves it unmeetable. A run whose plan is complete
  takes no more steps and `plan use` is refused there; a new run is the
  way, as for any other work, and the refusal names it: `kb checkpoint
  --new-run`.

- **Theorems.** They are checked, with Lean 4.35 inside the proof project:
  the draft [`PlanSet.lean`](2026-12-26-a-run-without-a-plan/PlanSet.lean)
  imports the project's theorems over the Aeneas translation of `guard`
  and states what the word says beside `step.met` over the extracted
  `guard::require::step_fact` (`sh check.sh lean`; no `sorry`; no axiom
  beyond Lean's standard three). The fold is defined in the draft as the
  kernel will be written; its link theorem `plan_set_implements` can only
  be written with the Rust.
  - `plan_set_met_iff`: met exactly when the folder was listed and some
    splice is a witness: its record read, its template is one the rule
    names, from the project, not a required one, and its snapshot is the
    bytes it names.
  - `plan_set_unknown_iff`: unknown exactly when the folder could not be
    listed, or there is no witness and some record is a doubt.
  - `unmet_was_read_whole`: an unmet answer means every record of the run
    read and none is a witness. Coverage comes from what was read.
  - `given_never_names`, `required_never_names`, `other_bytes_never_name`,
    `nothing_asked_never_set`, `no_splice_never_set`, `no_run_never_set`,
    `unlisted_is_unknown`.
  - `plan_set_any_order`: the order in which two clones' records are read
    does not matter.
  - `met_stays_met`: what was met for a run stays met for that run,
    whatever is added. `more_asked_keeps_met`.
  - `step_met_without_plan`: the fact this RFC starts from, of the
    extracted `step_fact`.
  - `set_is_planned` and `planned_step_met`: beside a met `plan.set`, the
    extracted `step_fact` is met only when the plan has no current step or
    the step owes nothing. A step is never met for want of a plan. The
    law gives both words one look. In a run they take two: `plan.set`
    needs the plan folder listed, `step.met` needs the plan read whole. So
    with one record that does not read beside a witness, `plan.set` is met
    and `step.met` is unknown; the law says what `step.met` means where
    both read, not that the two agree.
- **What the laws lean on,** so that a later verb knows what it breaks:
  Core's verbs create plan records and snapshots and never change or remove
  one (`met_stays_met`); a revision is a permutation of open steps and
  drops none (`reroute::admit`); and the plan folder is written by Core's
  verbs only. The last is not Core's to hold: the harness holds it (no
  tool writes the KB), and under hooks a project's rule must.
- **Mutants** ([`mutants.py`](2026-12-26-a-run-without-a-plan/mutants.py)):
  fourteen planted mistakes, each refused by Lean at the laws it names and
  at a ground case: bytes handed in under a wanted name are the plan; a
  required template names it; any template of the project names it; the
  snapshot is not read; a snapshot of other bytes is quietly unmet; a
  record that did not read is quietly unmet, or is a witness; one doubt
  hides a witness; a doubt is dropped; every splice must be a witness; no
  run is set; an unlisted folder is set, or quietly unmet; `step.met` is
  told of a plan only when every record read.
- **Model:** none changes. `spec/RunGraph` already holds that splices are
  create-only and that the fold is independent of order.
- **Tested and unproved:** the word's parser and `kb lint`'s rows, the
  reading of the plan folder, of each record and of each snapshot, the
  numbering of template names (one number a name, the same for the rule
  and for the records), the text of the refusal.
- **Referent:** the plan of the run that is current for this session and
  work tree, chosen by the resolver `run.current` uses. Nothing is
  remembered from one look to the next, so an answer is never about
  another run than the one looked at.
- **Universe:** every splice record in the run's `plan/` folder and the
  snapshot each names. A record or a snapshot that does not read is counted
  and is a doubt.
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
require = ["run.current", "plan.set:change,hotfix"]
say = "A change to source is made under the change plan or the hotfix plan."

[[before]]
id = "plan-with-skill"
commands = ["writfold kb plan set", "writfold kb plan use"]
require = ["saw:skill:design"]
say = "A plan is chosen with the design guideline read."

[[stop]]
id = "settle"
require = ["run.current", "plan.set:change,hotfix", "step.settled"]
kinds = ["write"]
say = "A turn that wrote does not end without a plan and its step settled."
```

```text
✗ refused at pre-tool by rule change.planned
  owes  the plan change or hotfix for this run (plan.set:change,hotfix)
  next: writfold kb plan set change
```

The step named is the one that meets it from where the run stands: `plan
set` for a run without a plan, `plan use` for a run that has one and a
current step, and `kb checkpoint --new-run` for a run whose plan is
complete, where `plan use` is refused. `kb lint`
refuses the word without a template, a template the project does not have,
and a template the required file names (it comes with every plan, so it
would name none).

The generated text of the flow is in the start packet, so the model reads
"a change to source is made under the change plan or the hotfix plan"
before it reads the task's files.
That is the intake: it says, it does not refuse. A prompt cannot be refused
for want of a plan, since the plan is chosen after the task is read.

**The skill that comes too late.** With these rows the order is: the first
write is refused for want of a plan; `plan set` is refused once while the
harness loads `design` (`native::policy::prerequisite`,
`SatisfyThenRefuse`); the plan is set; the write is made. The skill is in
the conversation before any file is changed. If `design` brings a plan of
its own, its load splices that first and the run then has a plan; the
refusal of the write names `plan use change`, and the write is made after
it. A project that wants it before
any source is read puts the word on `kinds = ["read"]` with its paths.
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
| The first write without the plan | refused, `next:` names the verb and the template | the same refusal, as the hook's deny |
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
is.

- The fact is taken from the run's plan fold, which `step.met`,
  `step.settled` and `plan.fresh` already load: beside one of them the word
  reads no file more than is read now, except the snapshot of each splice
  that names a wanted template (one small file each, hashed once). What
  was required when a template was spliced is in the run's pins, which
  that fold reads already.
- A rule whose only plan word is `plan.set` makes that fold once: it reads
  the splice records of `runs/<run>/plan/` and those snapshots, and not the
  index.
- Nothing is remembered between calls. The first draft kept a met answer
  for the session; a kept answer is not looked at again and can be about
  another run, and `met_stays_met` is a law about a look, not about a
  memory.
- Budget: a `pre-tool-use` call that requires `plan.set` is no slower than
  the same call requiring `step.met` on the same run, within 2%, on a KB of
  20,000 records and a plan of 40 steps. That baseline is to be measured on
  the fixture when the word is built; a call with no rule was measured
  under 10 ms on v0.6.0-dev.91.7.1.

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

- **A plain `plan.set`** (the first draft). It was met by whatever made a
  root: a skill's own plan, the required templates, bytes handed in. Any
  rule that tells them apart needs the project to name its plans, and then
  the word can.
- **Only a root counts** (the first draft). A run whose root was made by
  something else could then never meet the named word.
- **Compare with the project's template as it is now.** A template edited
  while a run is under way would unset the run's plan. A run keeps the
  bytes it was set on; `plan.fresh` is the word for what moved since.

## Evidence and tests

The scripted run above with the rule: refused, plan set, settled. The same
after a skill's own plan made the root: refused, `plan use`, settled. A
template handed in under a wanted name: still refused. The two-host fixture
for the same rows. `kb lint` for the word without a template, for a
template that does not exist and for a required one. A run whose plan is
complete and holds no template the rule names: refused, and the next step
named is `kb checkpoint --new-run`, not `plan use`. A skill's own plan
under a name the rule asks for: still refused. A template that the
required file names only after the run spliced it: still met for that
run.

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
2. **Owner:** the word's name. `plan.has:<template>` would say what is
   checked more plainly, now that a template spliced by `plan use` counts.
   Default: keep `plan.set`, the name the accepted text has.

## Decision log

- 2026-12-26: Drafted. Ruling so far: `plan.set` is Core's, with its law;
  placed at the curation.
- 2026-12-26: The first draft's laws were checked by Lean beside this
  file, standing alone, with nine mutants.
- 2026-12-26: No release is promised for the kernel: all studies come back
  first, and one curation places it.
- 2026-12-26: Accepted by the owner. The kernel's draft is checked by Lean and
  read a second time before it is built.
- 2026-12-26: **The accepted text was changed after the second reading.**
  The reading found that the checked kernel judged a plan by its template's
  name, that the plain word was met by any root splice, that an order of
  two verbs could leave the named word unmeetable, that a listing of names
  was taken for coverage, and that the remembered answer was covered by no
  law. Changed: the fact goes by origin and by the snapshot's digest; a
  witness may be under a step; the answer is three-valued over what was
  read; nothing is remembered; the laws beside `step.met` are stated over
  the extracted kernel and no longer over a copy. Withdrawn: the plain
  word, `planned && named`, and the laws that named them.
- 2026-12-26: The reworked laws are checked by Lean inside the proof
  project, with fourteen mutants.
- 2026-12-27: placed at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards). The
  kernel (#1722) is a rider of the second proof run; the wiring follows it
  and needs none. First release: v0.6.0-dev.92.1; the order is in
  `docs/writfold/release-plan.md`.
- 2026-12-27: A second look found no fault that holds a merge, and six
  things to say more exactly; the text was changed for them. The Rust
  block and the draft are one kernel now: the rule's list of templates and
  each splice's template are in it, where the block had a single `wanted`
  bit. A skill's own plan is `Given`. `required` is what the run
  recorded when the template was spliced, not the project's file as it
  reads now. Both plan folders of a
  project count. The refusal for a run whose plan is complete names `kb
  checkpoint --new-run`. And `planned_step_met` says that the two words
  take different looks. Checked again: 18 theorems, fourteen mutants.
