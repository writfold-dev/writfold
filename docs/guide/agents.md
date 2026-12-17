# Agents: skills, profiles and invocations

> **Status:** built in v0.6.0-dev.22 ([#143](https://github.com/writfold-dev/writfold/issues/143), [RFC](../rfcs/2026-11-25-agent-vocabulary.md)): tool, skill and agent profile files, `kb lint` over them, `agent inspect`, `agent prepare`, `deliver prepare --invocation` and the built-in check `invocation.bound`. Built in v0.6.0-dev.23 ([#153](https://github.com/writfold-dev/writfold/issues/153)): requirements at prepare (`needs`) and `agent prepare --for`, with [research contracts](research.md). Writfold starts no model: an external harness runs the worker. On `main`: [one offline read contract](#checking-a-read) ([#146](https://github.com/writfold-dev/writfold/issues/146)). Planned: budgets and delegation ([#159](https://github.com/writfold-dev/writfold/issues/159)); Built in v0.6.0-dev.25: the agent a mode names is pinned with the run's policy ([#161](https://github.com/writfold-dev/writfold/issues/161)), and a [Claude Code adapter](claude-code-adapter.md) outside the binary ([#150](https://github.com/writfold-dev/writfold/issues/150)). Built in v0.6.0-dev.24 ([#163](https://github.com/writfold-dev/writfold/issues/163)): a report judged at the step it recorded, `--out` and `--for` checked at prepare, and the needs a record stood on.

Writfold records and judges agent work; it does not run it. You describe a worker in three kinds of file. `agent prepare` records exactly what a worker is handed, at the run's current step. The worker's report comes back as a delivery candidate bound to that record. A plan step that owes the report cannot be done until the binding holds.

`writfold kb init --example agent` writes the files on this page into a new KB. The repository's copy, `fixtures/kb/agent-review/`, also has `worker.sh`, a fake worker that reads a package and writes a report, which the tests run in place of a model.

How the pieces fit:

```text
agent profile ──skills (ordered)──▶ skill ──tools──▶ tool
     │                               └──plan──▶ plan template ──step owes──▶ deliver:<mode>
     └──tools (granted)──▶ tool                                                   │
                                                                                  ▼
agent prepare ──▶ runs/<run>/invocations/<id>.json ◀──invocation.bound── report (a delivery candidate)
```

Write a **skill** for a piece of work you would give to any worker: what to do, which tools it needs, and which plan its work belongs to. Write a **profile** for one kind of worker: which skills it carries, in which order, which tools it is granted, and its own standing instructions. One skill can be in several profiles; a profile adds no obligation of its own.

## The three files

Each file lives under `.writfold/` in the KB root, or in the repository under review, and is named after its `id`. `kb lint` reports every fault at its line and column, as for every other file Writfold reads. Instructions may be written as multi-line `"""` strings.

A **tool** is a name your harness gives a worker and one line about it. Its id is a slug, or two slugs joined by one `.`.

```toml
# .writfold/tools/repo.read.toml
schema = "writfold-tool/1"
id = "repo.read"
description = "Read files in the repository under review."
```

```toml
# .writfold/tools/git.diff.toml
schema = "writfold-tool/1"
id = "git.diff"
description = "Show the change under review."
```

### Checking a read

To opt in, add `contract = "repo.read/1"` to **`repo.read.toml` only**. Without it the tool is still just a name. Run `writfold kb lint`, `writfold kb agent inspect reviewer` and `writfold kb agent view --json` to check your files, inspect the new closure and see the declaration on the tool node. Changing an already pinned profile's contract moves that run's policy. Review it before repinning. No validator, command or resource can be supplied by the project.

The [offline example](../../crates/writfold-kb/tests/agent_read.rs) prepares a reviewer, captures both sides of a scripted exchange and checks them against the current run. Run `cargo test -p writfold-kb --test agent_read --test agent_contract`. The Rust library call `writfold_kb::agents::check_read` compares the pending request, the adapter's input and reply, and both retained frames. It reopens the KB, verifies the prepared package, checks the policy and profile, resolves the subject's HEAD again and parses both frames. The [grammar and limits](../rfcs/2026-11-25-agent-vocabulary.md#one-offline-read-contract-146) are fixed.

For example, replaying `fallback=5` after capturing `fallback=50` fails even when the replacement parses. If the adapter itself returned the wrong digit and the captures agree, the **contract can pass**. Checking those bytes against Git is a separate obligation. The [pinned Git example](../../crates/writfold-kb/tests/agent_read/pinned.rs) reads one line despite an unrelated working copy edit. It then changes the retry count from `5` to `3` in a second, internally consistent exchange. The contract accepts both; the source comparison rejects the changed count. Neither a declaration, `agent prepare` nor a contract pass establishes a call, grants access, confines a process or submits evidence. The checker does not start a worker.

### Skills and profiles

A **skill** is instructions, the tools they need, and at most one plan template its work belongs to. It has exactly one of `instructions` and `instructions_file`. The file is relative to the root that holds the skill and stays inside it, so a skill can bind the `SKILL.md` your harness already loads instead of copying it.

```toml
# .writfold/skills/verify-claims.toml
schema = "writfold-skill/1"
id = "verify-claims"
tools = ["repo.read", "git.diff"]
plan = "claims-review"
instructions = """
List each claim the change description makes. For each one, say whether
the diff supports it, and quote the lines that do.
"""
```

```toml
# .writfold/skills/summarise.toml
schema = "writfold-skill/1"
id = "summarise"
instructions_file = "docs/summarise.md"
```

An **agent profile** lists its skills in order, the tools it grants, whether it needs the run's context packet, a `model` hint, and its own instructions. It names no gate and no step: plans and delivery modes are the only places that say what a step owes, so choosing a profile never changes it.

```toml
# .writfold/agents/reviewer.toml
schema = "writfold-agent-profile/1"
id = "reviewer"
skills = ["verify-claims", "summarise"]
tools = ["repo.read", "git.diff"]
packet = "none"
model = "reviewer"
instructions = """
Review only the change you are given. Do not edit files.
"""
```

`packet` is `none` (the default) or `required`. `model` is recorded and exported. Nothing judges the name by itself, but it is part of the closure digest, so editing it makes an earlier report read `closure-moved`.

### Needs: gates that must be met when a worker is set up

A skill or a profile may list gates that must be met now, when `agent prepare` sets up the worker. This is what plan order alone cannot say: a step done earlier whose gate has since gone stale does not count.

```toml
# .writfold/gates/unit.toml
schema = "writfold-gate/1"
id = "unit"
version = 1
class = "mechanical"
argv = ["cargo", "test"]
timeout_seconds = 600
scope = ["src/**"]
```

```toml
# .writfold/agents/checked-reviewer.toml
schema = "writfold-agent-profile/1"
id = "checked-reviewer"
skills = ["verify-claims"]
tools = ["repo.read", "git.diff"]
needs = ["unit"]
instructions = "Review only the change you are given."
```

Each need is judged for the run and its subject repository exactly as a guard rule's `gate:<id>` requirement is. `prepare` refuses, after its eight facts, at the first need that is not met. It names who needs the gate, the gate's standing and the next step; when the gates cannot be judged (no subject repository, for example) it says `cannot be judged`. `kb lint` reports a need that no gate defines (`ref.undefined`). `needs` joins the closure digest only when it is written, so a file without it keeps the digest it had.

### Where evidence is consulted

Writfold judges evidence at four places. Each can refuse only what passes through it:

| Where | Verb | Refuses | Cannot refuse | Exercised by |
|---|---|---|---|---|
| a step's end | `plan advance` | a step whose gates or deliveries are not met | work done without advancing | `plan_deliver.rs` (`advance_is_refused_until_a_candidate_is_ready`) |
| before a tool call | the `pre-tool-use` hook's guard rules | a matched command while a requirement is unmet | a call that does not go through the hook: a guard, not enforcement | `guard_status.rs` (`gate_judgements_match_hooks`, `failed_and_unknown_gates_ask`), `guard.rs` |
| a receiver | `handoff check` | a candidate without a current mechanical pass of every required gate; a statement is never a pass | nothing it is given: it reads the policy and evidence itself | `handoff.rs` |
| setting up a worker | `agent prepare` | a profile whose closure, plans, input, packet or `needs` do not hold | a worker started without `prepare` | `agent_prepare.rs`, `agent_needs.rs` |

## Inspect: does the profile hold together?

```text
$ writfold kb agent inspect reviewer
agent reviewer .writfold/agents/reviewer.toml
skill verify-claims found via `skills` in .writfold/agents/reviewer.toml
skill summarise found via `skills` in .writfold/agents/reviewer.toml
tool repo.read found via `tools` in .writfold/agents/reviewer.toml
tool git.diff found via `tools` in .writfold/agents/reviewer.toml
tool repo.read found via `tools` in .writfold/skills/verify-claims.toml
tool git.diff found via `tools` in .writfold/skills/verify-claims.toml
plan claims-review found via `plan` in .writfold/skills/verify-claims.toml
# closure=sha256:788a8052…
# note: read only; nothing was recorded
# coverage=complete answer=admitted
```

The closure is refused (exit 3) at its first fault: a skill, tool or plan that is missing, of another kind, or defined in both the KB root and the repository; then a tool a listed skill needs that the profile does not grant. `kb lint` reports each of those as `ref.undefined`, `ref.wrong-kind`, `file.twice` or `value.unmeetable`.

The closure digest covers behaviour only: the packet rule, the model hint and the profile's instruction bytes, then each skill in listed order with its instruction bytes and plan, then the granted tools sorted, each with its optional compiled contract definition. A comment or a description does not change it; one instruction byte or the order of skills does.

## Prepare: record what the worker is handed

A skill's plan must be in the run first. `prepare` never splices one.

```text
$ writfold kb agent prepare reviewer --input task.md --out pkg
writfold kb: refused: run run-… has no current step to prepare reviewer at; next: writfold kb plan use <template>
$ writfold kb plan use claims-review
step claims-review#1/review [current] owes: deliver:claims-report [open] @runs/run-…/plan/splice-claims-review.1.json:1
$ writfold kb agent prepare reviewer --input task.md --out pkg --by harness
invocation 20261126T072714Z-73b989 reviewer at claims-review#1/review
# record=runs/run-…/invocations/20261126T072714Z-73b989.json
# package=pkg
# closure=sha256:788a8052…
# note: Writfold starts no model; give the package to a harness; record its report with writfold kb deliver prepare --mode MODE --from REPORT --invocation 20261126T072714Z-73b989
# coverage=complete answer=prepared
```

`prepare` judges eight facts in a fixed order and refuses at the first that does not hold. A refusal writes nothing and exits 3:

| Fact | Refusal ends with |
|---|---|
| the run is open | `next: writfold kb status <run> --set open` |
| the run has a current step | `next: writfold kb plan use <template>` |
| the profile's closure is admitted | `next: writfold kb agent inspect <id>` |
| every plan a listed skill names is in the run, at the current step or an ancestor (a `use=` include counts) | `next: writfold kb plan use <plan>` |
| the input file was read (non-empty, at most 1 MiB) | `next: pass a readable, non-empty file …` |
| a required packet is complete | `next: writfold kb resume <run> --packet, with a larger --budget-tokens` |
| `--out` is outside the KB, after `..` and symbolic links are resolved (from v0.6.0-dev.24) | `next: name a directory outside <kb>` |
| `--for GATE.ITEM`, when given, names a defined checklist and an item it has now; for a generated checklist, a unit made from its scope now (from v0.6.0-dev.24) | `next: writfold kb gate status <gate>` |

When it is admitted, `prepare` writes the record `runs/<run>/invocations/<id>.json` (schema `writfold-invocation/1`) as one create-new file. The write is guarded: if another session moved the plan since `prepare` read it, the record is refused and not written at a stale step. The record holds paths and digests, never copies: the step path (a loop round is part of it), the agent, the closure digest, each definition file with its digest, the input's name, size and digest, the packet's digest, the package's digest, `retry_of`, `by`, `model` and the time; `for` when `--for` was given; and, when the profile or a skill has `needs`, one entry per need with the gate and the receipt or statement it stood on (`"needs": [{"gate": "related-scope", "on": "runs/…/gates/related-scope-….json"}]`, from v0.6.0-dev.24). It writes no absolute path.

Then it writes the package into `--out`, which must be new or empty and outside the KB (a package inside it would be indexed and would move any gate whose scope covers it):

- `invocation.json`, a copy of the record;
- `instructions.md`, the profile's instructions and then each skill's, in listed order;
- `input`, the input's exact bytes;
- `packet.md`, the run's context packet, when the profile requires one.

A crash after the record and before the package leaves a readable invocation; preparing again records another. That crash is not in `spec/Invocation.tla`; the kill tests of the write protocol cover the record's own write. Two prepares with the same input are two invocations.

## Deliver: the report, bound to its invocation

The worker's report is an ordinary delivery candidate that names its invocation. A mode that lists `invocation.bound` names the profile whose reports it accepts:

```toml
# .writfold/deliveries/claims-report.toml
schema = "writfold-delivery-mode/1"
mode = "claims-report"
checks = ["invocation.bound"]
agent = "reviewer"
attest = ["report.read"]
```

```toml
# .writfold/plans/claims-review.toml
schema = "writfold-plan/1"
name = "claims-review"
steps = [
  "review: deliver:claims-report",
]
```

`agent` is required when the check is listed and refused when it is not. The check is never a default.

```text
$ writfold kb deliver prepare --mode claims-report --from report.md --invocation 20261126T072714Z-73b989
$ writfold kb deliver check
  check: invocation.bound [satisfied] mechanical pass for ba5d6388e806 (invocation 20261126T072714Z-73b989 of reviewer at claims-review#1/review) @runs/…/checks/invocation.bound-….json:1
  check: report.read [open] attested needs: writfold kb deliver attest … --check report.read --statement TEXT --by WHO !open
```

`invocation.bound` judges records, never what the report says. It fails, with one finding per fact, when:

| Finding | Why |
|---|---|
| `no-invocation` | the candidate names no invocation |
| `another-step` | it was prepared at another step than the one that owes this mode |
| `another-agent` | it is of another agent than the mode's `agent` |
| `closure-moved` | the profile's closure changed since it was prepared |
| `two-reports` | another live candidate names it with other bytes (withdraw one) |

It is `unknown` when the named record does not read. A record of another run is not filed under this run, so it does not read here: it is `unknown`, never a pass. The kernel keeps a `this_run` fact, which the files do not reach today. Delivering the same bytes twice changes nothing. `deliver prepare --invocation` refuses an id the run has no record of, and writes no plan record.

The step is the one the report recorded: `deliver prepare --invocation` writes the run's current step into the candidate as `step`, re-checked under the write lock. So the answer does not change when the plan moves on: checking an unchanged report again after `plan advance` passes as before ([#164](https://github.com/writfold-dev/writfold/issues/164)). A report prepared while another step was current fails as `another-step`, and the finding names both steps. A candidate written before v0.6.0-dev.24 has no `step` and is judged against the run's current step.

A passed receipt is judged again on every read. If the closure moves (an edited profile, skill, tool or instructions file) or a second report appears, it reads `stale`, and a done step bound to the candidate shows `!stale`:

```text
  check: invocation.bound [stale] mechanical pass for ba5d6388e806 (…); the profile's closure moved @runs/…:1 !stale
```

Because a report is a delivery candidate, the delivery guard's lenient rule counts it: a listed posting call whose bytes the guard cannot read is held back while any live candidate, an unchecked report included, is not ready ([delivery-modes](delivery-modes.md#listed-commands-and-tools-the-lenient-rule)).

Binding is not correctness: a report that says the wrong thing passes `invocation.bound` as long as it is bound, which is why the example's mode also asks a person to attest `report.read`. A model's judgment is never a mechanical pass. Whether the report is right is a statement (`deliver attest`), shown as attested. A harness that observed the worker records the same way, with `--by` as given.

`resume` lists the run's newest invocations, each with a derived state: `prepared` (no report yet), `delivered`, `conflicting` (two reports with different bytes) or `retried` (a later invocation names it with `--retry-of`). The run row in `runs` and `resume` counts them (`invocations: 1 delivered`). State is never stored.

## Pinned with the run's policy

When a plan is set or a template spliced, the run's pin records each delivery mode its steps owe and, for a mode with `agent = "<id>"`, that agent's closure digest as `agent:<id>` (from v0.6.0-dev.25, [RFC](../rfcs/2026-11-26-pinned-agent-closures.md)). While a step owing the mode is open, an edit to the mode or to the agent's closure (the profile, a skill, the `model` hint, an instructions file, or a tool it needs going missing) makes the run read `policy moved`, and the plan cannot read `complete` until the files are restored or `plan repin --reason TEXT --by WHO` adopts them ([policy](policy.md)). Once the step is done its own `!stale` shows the edit instead, from `invocation.bound`'s re-check. A tool's `description` is not behaviour and moves nothing.

A receiver's `handoff check` reads neither modes nor profiles: it judges the gates it requires at its own policy revision, each met only by a mechanical receipt. An edited mode or profile in the candidate cannot change its verdict.

## Inherited obligations and an independent review

**A spawn that waits for its invocation** (from v0.6.0-dev.39, [#250](https://github.com/writfold-dev/writfold/issues/250)). When the harness starts the reviewer with its own spawn tool, nothing prepared an invocation, so its report can be bound to nothing. A guard rule refuses the spawn until one is prepared:

```toml
schema = "writfold-guard-rule/1"
id = "review-needs-invocation"
event = "pre-tool-use"
spawns = ["reviewer"]
require = ["invocation.prepared:reviewer"]
action = "deny"
```

The denial names `writfold kb agent prepare reviewer … --for <gate>.<item>`. The requirement asks for an invocation of the profile in the current run with no report yet; it does not narrow to the current step.

A team that asks for "workers inherit obligations" and "an independent review" gets, from v0.6.0-dev.22 to dev.25: a profile's `needs`, which a prepared invocation carries to the worker; `invocation.bound`, which says a report belongs to the invocation it answers; a bound reviewer report a gate can require; and the [receiver](receiver.md), which re-judges what arrives. What these do not cover: a worker the harness spawns by itself, without `kb agent prepare`. Writfold sees that worker only through the calls a hook is shown (a `spawn` event when the harness reports one), and inherits nothing to it, unless the spawn was handed a prepared package.

### Recipe: a reviewer the harness spawns carries a prepared invocation

The harness's own spawn tool is a fine transport for a package prepared first ([#235](https://github.com/writfold-dev/writfold/issues/235)). Three steps:

1. `writfold kb agent prepare reviewer --input task.md --out DIR --for review.errors` writes the invocation record and the package in `DIR`, and prints the invocation ID.
2. Spawn the harness's own subagent (Claude Code's `Agent` tool, type `reviewer`) with a prompt that names `DIR`: the package holds its instructions, skills and input. The subagent writes its report to a file.
3. `writfold kb deliver prepare --mode review --from report.md --invocation ID`, `writfold kb deliver check <candidate>`, then `writfold kb gate cover review errors supported delivery:<candidate> --by WHO`.

A report delivered without `--invocation` never grounds (`invocation.bound`), so it is refused as evidence: `reference "delivery:<candidate>" is not grounded (…)`. With `evidence_from = ["errors: agent:reviewer"]` (and `takes = ["report"]`) the item then takes nothing else. `crates/writfold-kb/tests/agent_evidence.rs` runs the three steps on the fixture, the spawn being a copy of the package.

Not built, on purpose: `agent prepare --adopt-spawn`, an invocation recorded from a harness `spawn` event after the work. The event is of the reported class, and a record written from it would promote it into a mechanical pass (`class_never_promoted`). Prepare first; spawn second.

From v0.6.0-dev.36 ([#233](https://github.com/writfold-dev/writfold/issues/233)) a checklist item can require the reviewer's report itself: `evidence_from = ["errors: agent:reviewer"]` takes a `delivery:` reference that grounds (bound, ready, live) and whose invocation record names the profile `reviewer`, unless it was prepared `--for` another item. A report of another profile is refused with the profile named (`… delivery:20261129T101822Z-91ab0c is a report of general-purpose`), and a note or a look that names the reviewer is not a report. Two tiers answer two questions, side by side:

| Question | Tier | How |
|---|---|---|
| Did the reviewer's own bound report cover this item? | tracked: the same answer on every clone | `evidence_from = ["item: agent:reviewer"]` on the checklist, `takes = ["report"]` to refuse everything else ([gates](gates.md)) |
| Was a reviewer spawned in this session before the cover? | guarded: this machine's hook, of the reported class | a guard rule with `require = ["saw:spawn:reviewer"]` and `saw_by = "session"`, or `agents` to leave a type out ([hooks](hooks.md#what-the-harness-reported-saw)) |

The harness's `agent_type` never enters a checklist's standing: a forged session ledger changes no item.

## The execution view

> **Status:** built in v0.6.0-dev.64 as a library function, the first slice of [#332](https://github.com/writfold-dev/writfold/issues/332) ([RFC](../rfcs/2026-12-02-execution-vocabulary-view.md)); printed and asked by `writfold kb agent view` since v0.6.0-dev.68 ([#358](https://github.com/writfold-dev/writfold/issues/358), the RFC's 4 December amendment), and traced end to end in [stage 9 of the journey](ontology-journey.md#8-the-execution-view-a-worker-traced-stage-9). Not built: tool contracts and the reading of a worker's tool calls ([#146](https://github.com/writfold-dev/writfold/issues/146)).

The execution view puts the files on this page and one run's records into one sourced graph: the profile, the skills it includes and the tools it grants, the tools each skill requires and the plan it names, the template's steps and what each owes, the run's steps, the invocation `agent prepare` recorded, the candidate that reports it, its check receipts and statements, the receipt or statement each gate stands on, the KB records a done step recorded as premises, and the run's checkpoint. It writes nothing and holds nothing of its own: rebuilt from the same files and records it reads the same, also after `kb index` is rebuilt.

```text
writfold kb agent view [--run ID] [--repo DIR] [--json]
writfold kb agent view --from NODE --rel REL [--to NODE] [--run ID] [--repo DIR] [--json]
```

Read only; exit 0 whatever the answer, 1 for a usage or IO error. Without `--from`, it prints one line per root, node and edge, then what is left over and each scope's account:

```text
$ writfold kb agent view
view sha256:d5e8178c… run=run-… nodes=12 edges=19
root calls observed-calls [unread]
root definitions kb [read]
…
node agent:kb:reviewer agent .writfold/agents/reviewer.toml answer=admitted digest=sha256:788a8052… revision=sha256:d160707e…
…
edge agent:kb:reviewer grants tool:kb:repo.read [resolved] declaration @.writfold/agents/reviewer.toml#tools
…
# scope definitions whole=true left=0
# scope run whole=true left=0
# scope calls whole=false left=1
# note: read only; nothing was recorded
```

With `--json` it prints the normal form below. With `--from NODE --rel REL` it asks one question: is there an edge of that relation from that node, and, with `--to NODE`, does one reach that node.

```text
$ writfold kb agent view --from agent:kb:reviewer --rel grants --to tool:kb:repo.read
ask agent:kb:reviewer grants tool:kb:repo.read scope=definitions answer=yes
  end agent:kb:reviewer grants tool:kb:repo.read [resolved] declaration @.writfold/agents/reviewer.toml#tools
# note: read only; nothing was recorded
# coverage=complete answer=yes
$ writfold kb agent view --from invocation:runs/run-…/invocations/….json --rel called
ask invocation:runs/run-…/invocations/….json called scope=calls answer=unknown
  left: observed-calls [unread]
# note: read only; nothing was recorded
# coverage=partial answer=unknown
```

`REL` is one of the edge relations below or `called`. The question is answered in the node's scope: `definitions` for a tool, skill, agent, template, template step, gate or delivery mode, `run` for any other node, `calls` for `called`. The answer is `yes` when an edge of that relation from the node resolved (to the named node, with `--to`), in any scope; `no` only when the scope was read whole (every root read, nothing left over) and every such edge resolved; `unknown` otherwise, with a `left:` line for each reason. It is `out:R`, decided by the same kernel call as `find --where`'s `out:R` (`instance::interpret`); `called` reads nothing yet, so whether a worker called a tool is never `no`. `--json` prints `writfold-execution-answer/1`: `snapshot` (`digest`, `run`), `from`, `rel`, `to`, `scope`, `whole`, `out` (`out:R`), `answer` (the named node's, else `out`), `ends` (`to`, `class`, `source`, `standing`, `revision` of each end's edge) and `left` (`what`, `why`).

Its normal form, schema `writfold-execution-view/1`:

| Key | What it holds |
|---|---|
| `snapshot` | `digest` (over the roots and each node's identity, revision and any compiled contract definition), `run`, and `roots`: each root of each scope (`definitions`: `kb` and the repository by its name; `run`: the run and its subject repository; `calls`: the tool calls a worker made, which nothing reads yet) and whether it was `read`, `unread` or `missing` |
| `nodes` | `id` (`<kind>:<root>:<name>` for a definition, `step:<run>:<path>` for a step, `<kind>:<path>` for a record), `kind`, `root`, `path`, `revision` (the digest of the bytes, or a premise's Git blob), optional `contract` (`name`, `definition`, `validator`, `adapter`, `declared_effect`) on a tool, and, where an existing verb already decides one, `state` (a step's, folded from its events) and `judgment` (a profile's closure as `agent inspect` gives it; each gate of a judged step with its standing as `plan status` gives it) |
| `edges` | `from`, `rel` (`includes`, `grants`, `requires`, `names-plan`, `needs`, `has-step`, `owes`, `uses`, `instance-of`, `premise`, `prepared-for`, `at-step`, `used`, `reports`, `of-mode`, `checks`, `states`, `stands-on`, `reflection`), `to`, `target` (`resolved`, `unresolved` or `ambiguous`), `source` (the file and key, or the record, that states it), `class` (`declaration`, `observation`, `checked`, `attested`, `waived`), and, when the source pins one, `revision`; only `stands-on` carries a `standing` |
| `remainder` | each root not read, each edge that did not resolve and each file or record that did not read, with why |
| `scopes` | for each scope, whether it is `whole` and how much is `left` |

What it may say is proved in `proofs/Calculus/Execution.lean`; a question's answer is linked to the shipped `instance::interpret` in `proofs/Writfold/Conform/Execution.lean`:

- Every edge has a source, and a definition whose name only matches is never an edge. A reference that does not resolve stays an edge, unresolved or ambiguous, and is left over; a tool defined in both roots is ambiguous, never a witness.
- "There is no such edge" is said only over a scope with nothing left over (law U, through the proved `account::whole` and `account::search`). A missing tool, a repository that is not there, a run that cannot be read: each leaves the answer unknown, never no.
- A question's every end is the target of a resolved edge of that relation from that node; "no" needs the node's scope read whole and every such edge resolved (`execution_ask_end_has_source`, `execution_ask_none_needs_whole`).
- An edge keeps its source's class (law P). A profile's grant is a declaration and never an observed call: the view reads no tool call, so "was `repo.read` called?" is unknown. An invocation or a report is an observation and carries no standing. The only standings shown are the ones `plan status` shows, copied; a receipt about other bytes stands `stale`, never `satisfied`.

The fixture (`crates/writfold-kb/tests/execution_view.rs`, `execution_adverse.rs`) walks the example above with the fake worker, adds a repository gate and a premise to its step, and checks the view against `agent inspect`, `plan status --gates` and `gate status` on the same snapshot, before and after the index is rebuilt; then a missing and a duplicated tool, an unread repository and run, a stale receipt, a candidate naming an invocation the run does not hold, and a skill edited after prepare. `execution_ask.rs` asks the questions above over the same example (a witness, a whole "no", `called` unknown, a missing, an ambiguous and an unread end), and the journey's [stage 9](ontology-journey.md#8-the-execution-view-a-worker-traced-stage-9) replays the whole trace and its adverse rows on the built binary. It is a fixture: the fake worker proves nothing about a real model.

## What is proved and what is tested

The decisions are kernels in `writfold-core`, proved in Lean ([assurance](assurance.md)):

- `compose::closure`: whether the closure holds;
- `invoke::prepare_check`: the eight facts, in order, and `invoke::prepare`: then each need;
- `invoke::bound`: `invocation.bound`, including that two different reports never pass;
- `ground::of_delivery`: a `delivery:` reference, which a withdrawn report never grounds.

The protocol (prepare, deliver, check, advance, merge, with crashes and a retry) is the TLA+ model `spec/Invocation.tla`. Its `CheckIsStable` says a passing check still passes after `plan advance`. TLC runs are manual ([assurance](assurance.md#model-checked)). Reading the files, resolving references, the digests, the record's codec, the package bytes and rendering are tested, not proved.

Limits: on a re-check the definitions are read from the KB root and the run's repository. A worker that edits the KB can write a record, but every record is in Git, where you can see it. Writfold cannot see whether a harness actually gave the package to a model.

What Writfold cannot enforce here, and what it offers instead, is listed in [assurance: limits](assurance.md#limits).
