---
rfc: "2026-12-22-child-models"
title: "A model and an effort for each child: who may name one, and the operator's list"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-22
updated: 2026-12-23
issue: "https://github.com/writfold-dev/writfold/issues/977"
milestone: "v0.6.0-dev.91"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A model and an effort for each child

## Summary

Today one model choice serves the main agent and every child. A child that
lists files runs on the session's largest model. This RFC lets a `spawn` call
and an agent profile name a model and an effort for a child. The operator's
own file holds the list of models a child may run on. A name outside that list
is never used. The decision is one total function in Core,
`native::model::choose`, with its laws proved before any wiring.

It also settles what `/model` does while a turn runs.

## Motivation

From a drive of v0.6.0-dev.86 with a real model: three read-only children
that listed files and counted strings each ran on the session's largest
model. The model had no way to ask for a smaller one. A profile's `model` key
is parsed (`crates/writfold-kb/src/agents/manifest.rs`) and nothing reads it.

The owner asked for model choice "as a modern harness has it": switch the
session's model, and let the model give each subagent its own model and
effort. Issues: [#973](https://github.com/writfold-dev/writfold/issues/973)
to [#976](https://github.com/writfold-dev/writfold/issues/976), tracker
[#977](https://github.com/writfold-dev/writfold/issues/977).

One rule is already decided and stays: a repository does not choose what the
operator is billed for (`docs/guide/harness.md`, "The model").

## Behaviour

### Who may name a child's model

Three sources, most specific first:

1. the `spawn` call (`model`, `effort`);
2. the child's profile (`model`, and a new `effort` key);
3. the session: what `/model`, `--model-id`, the operator's `[model]` table
   or the default gives the main agent.

### The operator's list

A name from source 1 or 2 is used only if the operator allows it for
children. The allowed set is the session's own model plus the names under
`[model] children` in the operator's own file:

```toml
# ~/.config/writfold/harness.toml (the operator's; never the project's)
[model]
children = [
  { id = "gpt-small", efforts = ["low", "medium"], note = "fast, for searches" },
  { id = "gpt-main" },
]
```

- `efforts` is optional. Without it the model's own set applies. With it, a
  child may use only those. This is the cap on effort: there is no separate
  `max_effort` key.
- `note` is optional, one line, shown to the model at session start.
- A project's `.writfold/harness.toml` may hold `[model] children` too. It can
  only remove names: the effective set is the meet of the two, as
  `approval::effective` does for standings. A project file that names a model
  the operator's list lacks adds nothing and the start says so in one row.
- With no `children` key anywhere, the set is the session's model alone, so
  nothing changes for an operator who has not opted in.

### Outside the list

- A `spawn` call's own `model` outside the set is refused before the child
  starts. The refusal carries the allowed names and efforts and costs no
  request. The parent can choose again.
- A profile's `model` outside the set is not a refusal. The child runs on the
  session's model and the spawn's result line says so:
  `profile asked for X, which you do not allow for children; running on Y`.
  A repository's profile would otherwise be unusable until every operator
  edited a file.
- An effort the model does not take, or one the list does not allow, follows
  the same split: refused from a `spawn` call, replaced by the session's
  effort (and said) from a profile.

### Children of children

A grandchild's allowed set is its parent's allowed set. It never grows on
the way down, as grants do not (`native::grants::child`).

### A second provider

A model is named `provider/id`. A bare `id` means the session's provider.
The list uses the same form. (Amended 23 December 2026 by
[models from several providers](2026-12-23-models-from-several-providers.md):
the form was `provider:id`, never built. That RFC also decides a child on
another provider than its parent: the provider must be allowed for the
project, by the operator's yes.)

### `/model` while a turn runs

A choice made during a turn applies to the next request of the main agent in
that turn, as a queued message does. The journal has the `model` event before
that request's `usage` line. Running children keep the model they started
with; a child started after the choice inherits it if it names none. The
confirmation line says which of the two happened:
`model B · effort low · from the next request` or, when no further request
is made, nothing more.

A name outside the plan's loaded list and an effort outside the model's set
are answered at once with the list and are not set, unless the operator
repeats the command with `--force`.

## Proof obligations

One kernel, `native::model::choose` in `crates/writfold-core`, extracted and
linked as the other `native::` kernels are:

```text
choose(spawn, profile, session, allowed) -> Use(choice, source) | Refused(names)
```

Names are interned as numbers, as words are in `native::approval`. Theorems
in `proofs/Calculus/Model.lean`, each with a mutant and a claims row:

- `never_outside_allowed`: the model of a `Use` is the session's or is in
  `allowed`.
- `effort_within`: the effort of a `Use` is in the allowed efforts of its
  model, or is the session's.
- `project_never_widens`: for every project list, the effective set is a
  subset of the operator's set (stated over the meet function).
- `spawn_over_profile_over_session`: the most specific allowed source wins,
  and `source` names it.
- `inherit_when_unnamed`: with no name in the spawn or the profile, the
  result is the session's choice exactly.
- `spawn_outside_refused`: a spawn name outside the set is `Refused`, never
  replaced.
- `profile_outside_falls_back`: a profile name outside the set gives the
  session's choice with source `session`, never `Refused`.
- `child_never_widens`: the set passed to a grandchild is a subset of its
  parent's.
- `refusal_names_the_set`: a `Refused` carries exactly the allowed names.

Mutants: a profile name that widens; a spawn name replaced in silence; the
profile winning over the spawn; a project list that adds; a refusal with an
empty list.

No protocol model: the choice is made once, at `subagent-start`, and is a
pure function of journaled inputs.

Tested and not proved: reading the two files, asking the provider for the
plan's list, and the mid-turn order of the `model` event.

## Design

- `crates/writfold-core/src/native/model.rs`: the kernel.
- `crates/writfold-harness/src/event.rs`, `engine/session.rs`,
  `engine/spawn_args.rs`: the spawn event carries the choice and its source.
- `apps/writfold-agent/src/provider/tools/fleet.rs`: `spawn` gains `model`
  and `effort`.
- `crates/writfold-kb/src/agents/manifest.rs`: the profile's `effort` key.
- `docs/guide/harness.md`, "The model": the sentence about a project's file
  is restated to cover profiles: a profile asks, the operator's list decides.

## Compatibility and reversibility

Sessions whose journal has no choice on a spawn read as "the session's
model" and say so. No reader for an older profile shape is kept. Removing the
`children` key returns to one model for all.

## Alternatives

- **A profile's model always wins.** Rejected: a cloned repository would
  choose what the operator pays for.
- **Refuse a profile whose model is not allowed.** Rejected as the default:
  it breaks every shared profile for every operator who has no list. An
  operator who wants the strict rule can set `[model] strict = true`; the
  kernel takes it as a flag and `profile_outside_falls_back` is stated for
  the flag being off.
- **A separate `max_effort`.** Rejected: the per-model `efforts` list says
  the same with one key.

## Evidence and tests

A scripted session spawns with an allowed model, a disallowed one, a profile
naming each, and a wrong effort. A recorded provider checks that the child's
request names the chosen model and the parent's does not change. A resume
replays the choice.

## Rollout

1. [#974](https://github.com/writfold-dev/writfold/issues/974): the kernel
   and its proofs.
2. [#973](https://github.com/writfold-dev/writfold/issues/973): `/model`
   during a turn, and names and efforts checked. Does not wait for 1.
3. [#975](https://github.com/writfold-dev/writfold/issues/975): `spawn` and
   the profile. Needs 1.
4. [#976](https://github.com/writfold-dev/writfold/issues/976): journaled
   and shown. Needs 3.

## Unresolved questions

None blocks. Defaults set here, for the owner to change afterwards:

- A profile's model outside the list falls back and says so (strict is opt-in).
- No `children` key means children run on the session's model, as today.

## Decision log

- 2026-12-22: drafted from #974 and a drive of v0.6.0-dev.86. Accepted under
  the owner's accept-by-default rule and blanket approval; the owner reviews,
  amends or rejects afterwards.
- 2026-12-23: amended by
  [models from several providers](2026-12-23-models-from-several-providers.md):
  a model is `provider/id`; a child may run on another provider when the
  operator has allowed that provider for the project (`native::provider::goes`,
  beside `choose`, which is unchanged).
