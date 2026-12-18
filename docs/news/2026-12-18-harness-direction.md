# The harness: where a guard becomes enforcement

*18 December 2026*

Writfold Core keeps a project's memory, plans, gates and receipts in Git,
and plugs into Claude Code through hooks. Every refusal those hooks print
carries the same honest words: *a guard, not enforcement*. Core can only
judge the calls another harness chooses to show it.

Writfold is now also building its own harness, and this week its direction
was settled around the one thing only an owned harness can do: **every
effect an agent asks for goes through one path, which Writfold's policy
judges before it runs and records before the model sees the result.**

## What was decided

- **A small vocabulary.** A call, a site, a decision, an outcome with its
  receipt, a hook. Six tools: `read`, `search`, `edit`, `run`, `kb`, `skill`.
  `kb` is the Core verb an agent already knows, run in process.
- **Seventeen sites**, from session start to session end, where Writfold is
  asked. The list is closed. A site that does not answer in time counts as
  a refusal, never as a pass.
- **Requirements are data.** The rule, delivery-mode, skill and plan files
  Core already reads say what must happen before an edit, at delivery and
  at the end of a turn. The harness evaluates the same files. Where the
  harness can do a missing step itself, such as loading a skill or reading
  a guideline, it does, and the agent retries with that in hand.
- **A proved core first.** The function that decides what a turn may do
  next is to be proved in Lean before it is wired: nothing runs without a
  pass, nothing unrecorded reaches the model, no turn ends settled without
  the stop check.
- **Core stands alone.** Core is everything Writfold was and never depends
  on the harness, so it keeps working inside Claude Code.

The design is in two RFCs: [direction](../rfcs/2026-12-18-harness-direction.md)
and [machinery](../rfcs/2026-12-18-harness-machinery.md).

## What runs today

- **Core**, as before: the `writfold kb` verbs, `watch`, gates, receipts,
  delivery modes and the Claude Code hooks. Pre-release.
- **A read-only console** (`writfold-agent`) that shows a run's handover
  packet, plan and gates. It runs no model and no tools.
- **A scaffold of the harness with mocks.** The engine, the site catalogue,
  the presentation model and an inline terminal build and pass their tests.
  `writfold-agent --demo` plays one canned session through them: a scripted
  model, canned tools and a table standing in for Writfold's policy. It
  reads no project and calls no provider. It shows the machinery, not a
  capability.

## What is planned, not built

Everything else. In order: a
[mediated turn](https://github.com/writfold-dev/writfold/milestone/82) with
Core's real policy at the sites and the turn kernel proved; then
[real work](https://github.com/writfold-dev/writfold/milestone/83) (a model
provider, edits, contained commands, delivery); then
[flows](https://github.com/writfold-dev/writfold/milestone/85) for a
project's own way of working; then
[subagents and mail](https://github.com/writfold-dev/writfold/milestone/84).
Code Mode stays parked. There is no harness release, no installer for it
and no date.

The trust model is unchanged: this is built to stop mistakes and shortcuts
by a cooperating agent, not a determined adversary.
