---
rfc: "2026-12-16-native-agent"
title: "Writfold in the terminal, Writfold Core on its own"
status: accepted
implementation: in-progress
authors: [Astra]
created: 2026-12-16
updated: 2026-12-18
issue: "https://github.com/writfold-dev/writfold/issues/450"
milestone: "Harness 1: a mediated turn"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Writfold in the terminal, Writfold Core on its own

**Amended 18 December 2026** by the [harness direction](2026-12-18-harness-direction.md)
and [machinery](2026-12-18-harness-machinery.md) RFCs. This text stands as
the record of the 16 December decision. Changed since: the rollout order (a
mediated turn with Core's policy at every site comes first; provider
qualification and journal storage follow), the packages (two harness crates
sit between Core and the application), and the terminal (an inline viewport;
the configurable footer and extension slots wait, #480). Where the texts
disagree on order or scope, the later RFCs decide.

## Proof obligations

No new verdict in the packaging or layout. Check the dependency graph, built
artifacts, installation and terminal with tests. The following decisions have
separate obligations **before** the user can act on them:

- [Which calls and results a turn can claim](2026-12-16-witnessed-turn.md),
  including the policy sites and the bytes passed to a provider.
- [Which change was made and which check ran](2026-12-16-candidate-effects.md).
- [Who may continue, publish or reply](2026-12-16-session-authority.md).

For each, add the documented laws in `proofs/Calculus`, extract the pure
`crates/writfold-core` operations with Charon/Aeneas, prove totality and
link theorems and calibrate both law and implementation mutants. Register
links, sorts, words and lifecycles in `laws/laws.toml`, regenerate the pages
and add [claims rows](../guide/assurance.md#claims-register) in the same
change. Pass the proof gate (drift, build, axiom audit and mutants) before
wiring. Preserve the pinned Tauten profile and baseline. Model each real
crash protocol, exercise corresponding failures in Rust and run the normal
quality, unit and release checks. These are requirements, not results.

## Decision and authority

**Writfold is the interactive coding agent.** Writfold Core is the part a
team can install alone to keep the same project knowledge, plans, checks and
receipts in Git. A user may work in Claude Code today, switch to Writfold for
a change, then inspect the run on a machine with just Core and Git. That
last machine must not need the chat, a provider, an account or a service.

Scope clarification recorded in the [mission](../writfold/mission.md) (Interface,
run graph and agent manifests), [v1 scope](../writfold/kb-v1-design.md)
and [engineering rules](../../AGENTS.md), for #450 to record explicitly:

> Writfold Core records and judges. It does not schedule, contact a model
> or require a companion. The sibling interactive application may run a
> model, tools and bounded tasks in the foreground. It uses Core for all
> shared decisions. Its private recovery journal is not project memory.
> Optional paired local sessions communicate directly, never through a
> required server. Core and the Claude Code plugin work without the agent.

An RFC alone cannot waive a standing rule. Keep Core's four continuity
questions and [stable acceptance](https://github.com/writfold-dev/writfold/issues/48).
Keep model judgement outside policy ([#266](https://github.com/writfold-dev/writfold/issues/266)).
No Splicery or Weft, no Plyrune adoption, compatibility requirement or
runtime dependency. [#106](https://github.com/writfold-dev/writfold/issues/106)
and [#122](https://github.com/writfold-dev/writfold/issues/122) concern a
separate optional external report, not this edit tool.

Sequencing amendment: [#442](https://github.com/writfold-dev/writfold/issues/442)
and [PR #448](https://github.com/writfold-dev/writfold/pull/448) put the
existing hosts first. Keep that order for deciding a **portable assertion
review interface**. Run their Claude Code and Codex controls before
standardising one. Do not make that experiment a prerequisite to testing
native tool fidelity. A host adapter can attest to package submission but
[cannot observe its worker's calls](../guide/claude-code-adapter.md#what-the-adapter-attests-and-what-it-does-not-see).
That gap exists even if both reviews give the right answer.

## Where the current design stops

| Existing assurance | Missing link for a coding agent | First control |
|---|---|---|
| [Tool grants and invocation binding](../guide/agents.md) (the execution view that showed it was removed on 18 December 2026, #492) | A declared name is neither an implementation pin nor a witnessed call. The current calls root is unread. | Run the same declared tool against two revisions. Substitute a different adapter under the same name. |
| [Checkpoint budgeting](2026-12-14-whole-checkpoint.md) | A proved cut once received only twelve lines. The warning on line thirteen never reached it. A correct packet can be cut again by the provider adapter. | Plant the last warning beyond both boundaries; inspect the final request. |
| [Run selection](2026-12-14-run-bound-commands.md) | A displayed run and a later action can disagree. A correct decision for the other run is still wrong here. | Change the pointer between preview, approval and dispatch. |
| [Invocation protocol](../../spec/Invocation.tla) | Recording and binding do not supervise a process. Local and Git writes cannot be committed atomically together. | Lose the acknowledgement after the side effect, recover, and count actual starts independently. |

These are reasons to put the first assurance work on the path from bytes to
model, not to build a new planner. Layer checks forbid dependencies; they do
not constrain runtime data flow. A checked finite protocol is not an IO test.

## The first screen

Illustrative target once editing and checks are enabled:

```text
❯ Restore the 5 ms default. Check the regression.
● Read 3 files · 1 search                              ctrl+o expand
● Edit(src/config.rs)  +1 −1                             candidate B
● Run(defaults)  failed · expected 5, got 50                stderr ↗
  review → main   Does the override still win?                reply
─────────────────────────────────────────────────────────────────────
❯ ▏
─────────────────────────────────────────────────────────────────────
╭─ model :: ~/src/service :: fix-default :: ctx 31%
╰─ working · run A / fix · 1 gate owed · 1 question
   ● main       Checking fallback                        9s · ↓ 1.2k
   ○ review     Waiting for main                         3s · ↓ 420
```

Keep the prompt editable while work streams. Align the left activity gutter
and right statistics. Fold adjacent exploration, never failures, refusals,
omissions or questions. Ctrl+O opens retained output or a diff; explain
expired or redacted bytes. Escape exits preview, otherwise interrupts only
the focused task. Inspecting a worker neither changes the reply address nor
copies a transcript to a model. Show reported usage separately from estimates;
unknown is not zero. Make the two footer lines, meters, order, theme and
worker rows user-configurable. Offer bounded read-only extension slots over
redacted view data. A slow or broken slot drops out. Reserve warning and
approval space outside extensions. No arbitrary project startup code.

Treat responsiveness as an acceptance condition from the scripted build.
Measure keys to painted cells, first usable prompt, read/search latency,
policy and journal overhead separately from inference. Provisional local
budget: p95 key-to-paint below 50 ms under a recorded streaming load, no
lost keystrokes. Publish hardware, workload, cold/warm p50/p95 and tails
before tuning. Use PTY input and an independent terminal emulator at 60
and 120 columns; include resize, paste, wide glyphs, hostile control sequences,
slow output and terminal restoration. Coalesce repaints, **never** evidence.
Do not block the editor on Git, a checker, provider, extension or disk sync.

## A small tool surface

Expose only `read` in the first review. The ordinary coding set grows to
`read`, `edit`, `run`. A file range, bounded search, diff, KB lookup and
retained result can share `read` without granting shell access. Keep common
arguments short, return useful bytes first, a precise gap and a continuation
when needed. Let the host fill in run, policy, revision, digest and call IDs.
No model-authored tracking records, offset arithmetic or proof vocabulary.
For a busy tool, measure time to first useful result, bytes, retries and
routing errors on fixed fixtures before adding another schema.

Expose `spawn`, `send` and `wait` only where available and useful.
These are capabilities, not mandatory tools. `/tree`, `/resume`,
`/loop`, approvals and promotions are operator controls. Distinct operations
behind a name have distinct grants. Neither a script nor a formatter bypasses
admission. Start with one provider; no general plugin runtime, background
scheduler, agent DSL or additional policy language.

## What the operator has to do

Core is mandatory for a native session, never the reverse. Confirm the
project and displayed run once. Offer to create or attach a run through
Core; do not silently choose one or require
prompt boilerplate. Show the current step, outstanding check and next action
as work streams. Record each mediated attempt automatically, including
refusals and interruptions. Carry its identity into the result, tool detail,
checkpoint proposal and any later handoff. A user should never have to ask a
model to reconstruct the order from chat or paste receipt IDs into prompts.

Label local activity separately from a shared filing. A plan change, gate
execution, delivery, checkpoint or knowledge proposal goes through the normal
Core operation under the project's write policy. Show the result and the
new remainder immediately. Do not make every keystroke, redraw or lookup a
Git change. Without a resolvable KB and run, allow help, inspection and
explicit setup only. Never start a provider turn, execute a tool or silently
fall back to untracked work. Do not run project configuration on discovery.

### The first read-only console (#453)

`writfold-agent --kb DIR --run ID` starts from the subject checkout and
displays Core’s handover packet. `/packet`, `/plan`, `/gates`, `/find TEXT`
and `/profile NAME` are operator inspections, not tool witnesses or a way
to approve a model call. `--once` prints the packet without a terminal. No
automatic run selection. All reads call the existing library, preserve gaps
and carry no new judgement. No local history, checkpoint writes or provider
in this slice. A quoted plan status is a reading, never permission. Keep
Ctrl+C and `/quit` available during a query. Put slow Core reads off the
input thread; show a busy indication and reject additional submissions
visibly, without losing the draft.

## Packages and state

Follow [one toolchain](2026-12-13-toolchain-monorepo.md) and the exact
[ring map](../../tools/writfold-xtask/src/rings.rs). Initial development executable
`writfold-agent` avoids taking over `writfold`, including bare invocations,
PATH lookups and existing hooks. Product prominence does not require a
command rename. No flag or behaviour change on the Core install path.

| Boundary | Proposed ownership |
|---|---|
| `apps/writfold` | Existing network-free `writfold kb` and read-only `writfold watch`. Existing installer, version and `v…` tags. |
| `apps/writfold-agent` | Thin entry point. Compose the existing `writfold-kb` library, agent driver, terminal and adapters. No application imports or shells out to another as its API. |
| Composition and presentation | A driver consumes domain facts and narrow ports. The app supplies the KB port. No composition-to-composition import. The agent terminal renders view data, not the `watch` application. |
| Adapters | Journal, provider (rustls only), workspace, tools and peer IO. Add edges only where used. Keep provider types, async runtime and guest dependencies out of shared types and Core. |
| Domain and kernel | Reuse `writfold-domain` values and dependency-free `writfold-core` decisions. No second guard, planner, gate judge or proof project. |

Keep Git-backed KB records and `.writfold/` policy in their existing roots.
A run is not a conversation. Track one explicit run, step, subject and
prepared invocation where applicable. Derive the current plan and gate
standing through Core, not from status strings. Keep operational state in a
protected local journal outside tracked roots, separate from the disposable
KB index. A request is a bounded, disposable projection. Share only reviewed
checkpoints, candidate bytes and evidence through ordinary Git workflows.
A missing journal means missing local history, not an empty successful run.

Before publishing the agent, specify a separate package version, tag prefix,
asset, checksum, supported Core-format matrix and conformance record. Test
both named static musl builds alone and together, default and all features,
offline and release profiles, including build/dev edges. Plant an illegal
import and a transitive feature leak. Inspect actual linked artifacts and
trace Core startup, reads and hook fixtures with network denied and no agent,
provider settings or tokens. This tests those paths, not arbitrary commands
a user chooses to run through a gate. Uninstall the agent and repeat. No
silent migration or installer replacement; an unsupported format stops work.

## Rollout and stop points

1. [Witnessed reads](https://github.com/writfold-dev/writfold/milestone/82):
   [#451](https://github.com/writfold-dev/writfold/issues/451) first, a
   test-only calibration kit. Then #452 scripted broker and #453 real terminal
   together; #454 qualifies one provider. #449 is a labelled site preview,
   not evidence. Do not wait for a full scheduler to find a lost digit.
2. [Safe changes](https://github.com/writfold-dev/writfold/milestone/83):
   #455 one exact candidate edit; #456 one isolated command, named gate and
   interrupted handoff to a clean clone. Read-only remains usable without them.
3. [Branches and collaboration](https://github.com/writfold-dev/writfold/milestone/84):
   #457 history and context cuts; #458 bounded children then paired local
   sessions; #460 bounded continuation separately. Test the late-reply trace
   early with inert effects, not live workers. [Code Mode](2026-12-16-code-mode.md)
   is deferred to Later (#459), not a prerequisite for any milestone.

These are unversioned alongside [#427](https://github.com/writfold-dev/writfold/issues/427),
not a new Core release order. No new benchmark pilot. A failed control blocks
the corresponding capability. On unexpected drift, stop affected dispatch,
keep the original evidence and uncertainties, return to the last qualified
mode or use Core and the Claude Code hooks. Never resend to a different
provider as fallback. The adoption test is an actual interrupted change the
owner can inspect, resume and verify without guessing what ran.

## Alternatives

A single network-enabled binary weakens the install boundary. A separate
stack duplicates the hard decisions. An extension-only path cannot witness
what another host sent. A headless engine first would defer the costliest
interaction failures until after its event format was embedded.

## Decision log

- 2026-12-16: Owner chose Writfold as the coding agent with a standalone Core,
  first-class Claude Code hooks, minimal fast tools and a customizable terminal.
  The executable spelling, rule amendments and timing target are proposals
  for review, not changes to the shipped interface.
- 2026-12-16: Owner confirmed the one-way Core requirement. Use its KB, skills, policies, gates and checkpoint engine for every native session, including on an offline machine.
- 2026-12-16: Accepted for implementation (#450). Keep the offline application independent; use `writfold-agent` during development. The final command name may change. Test native fidelity alongside, not instead of, existing-host controls. The latency target is provisional until measured.
- 2026-12-16: Defer #459. Qualify the direct tools and supervised command
  without adding a script runtime.
- 2026-12-18: Amended by the harness direction and machinery RFCs: order, packages and terminal as their notes say. Owner decision the same day: Core is everything Writfold was and stands alone; Writfold is the toolchain and the harness.
