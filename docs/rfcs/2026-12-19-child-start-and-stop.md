---
rfc: "2026-12-19-child-start-and-stop"
title: "A child's start and stop: the subagent sites under Claude Code, and stop rules that name actors"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-19
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/709"
milestone: "Flow gaps 1: laws"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A child's start and stop: the subagent sites under Claude Code, and stop rules that name actors

From a review of field experience running agent flows under Claude Code
hooks ([#704](https://github.com/writfold-dev/writfold/issues/704)).

## Summary

Under Claude Code, Core registers the host's two subagent events. At a
child's start it injects what the child's calls will owe. At a child's
stop it judges the stop rules that name the child. A stop rule may carry
`agents`; without it, it judges the main agent's stop only, as today. The
block count is per actor. The native harness reads the same rules at the
end of a child's turn.

## Motivation

In the field flow, delegated work was where enforcement stopped:

- Most hooks returned early for a subagent. A rule that held the main agent
  did not hold the agents that did most of the editing.
- There was no check at the end of a child's turn. A child could return
  with its obligations open and the parent would carry on.
- The compensation was a check of the words of the task handed to a child
  (does it mention the rules?). It only warned, and it listed agent types by
  name, so a new type was outside it.
- "Read-only" for a kind of child was a sentence in its prompt.

Writfold's state, read from `main`:

- A call made inside a subagent reaches `PreToolUse` and `PostToolUse` with
  the child's id and type, and a rule without `agents` judges every actor
  (`guard/require/saw.rs::Who`). A `saw:` fact is asked of the actor. So
  requirements on effects already reach a child, and a parent's load never
  counts for it. This is the part the field flow lacked, and it needs no
  change.
- The plugin registers no subagent event
  (`plugins/writfold/hooks/hooks.json`), so a child is told nothing at its
  start and its stop is not a site.
- `agents` on a stop rule is refused
  (`crates/writfold-kb/src/guard/rule_check.rs:291-298`).
- In the harness a child's return is a site (`subagent-return`) that binds
  its report to its invocation; stop rules are read for the main turn.

## Behaviour

**Start.** `kb hook subagent-start` prints, as context for the child, the
generated text of what its calls will owe: the flow text
([flows](2026-12-19-flows.md)), or until flows exist one line per rule
that can refuse this actor type, each with its `next:`. When no rule can
refuse it, nothing is printed. The start cannot be refused there (the host
does not allow it); a spawn is refused at `pre-tool-use`, as today
(`kinds = ["spawn"]`, `invocation.prepared:<profile>`).

The text is not what holds the child. The rules are, at each call. The
text saves the refused call.

**Stop.**

```toml
schema = "writfold-guard-rule/1"
id = "worker-leaves-clean"
event = "stop"
agents = ["worker", "builder"]
require = ["saw:shell:cargo test"]
action = "block"
limit = 2
```

- Without `agents`, a stop rule judges the main agent's stop only. Nothing
  changes for existing rules.
- With `agents`, it judges the stops of the actors named: agent types, the
  word `main`, or `*` for every actor.
- A child's stop that is unmet continues the child's turn with what is owed
  and one `next:` line, at most `limit` times for that child. Then the
  child ends, and the unmet requirement is in the guard log.
- A requirement about the turn as a whole (`gates.met`, `step.settled`) is
  allowed on a child's stop; `kb lint` warns (`rule.child-stop-run`) that a
  child may not be able to meet it.
- `mode = "audit"` works as on any stop rule.

**The harness.** The same rule is judged when a child's turn ends, before
`subagent-return`. A child that ends with a requirement still owed returns
with that said in the host's line of its report, which the parent reads.

## Proof obligations

**Kernel.** The stop decision in `writfold_core::site` and
`guard::{stop_join, stop_spend}`, with the actor as an input; scope by
actor through `guard::applies`.

**Theorems.**

- `stop_main_unchanged`: for the main agent and a rule without `agents`,
  every decision is today's.
- `stop_scope_told`: a rule with `agents` is left out of an actor's stop
  only when the host told an actor that is not named.
- `child_stop_doubt_keeps_rule`: an actor whose type the host did not tell
  keeps a rule that names types (`Calculus.doubt_keeps_rule`).
- `child_block_bounded`: a child's turn is continued at most `limit` times
  (`block_bounded`, per actor).
- `blocks_are_apart`: one actor's blocks spend nothing of another's count,
  nor of the main agent's.
- The audit theorems of `proofs/Writfold/StopAudit.lean`, per actor.

**Mutants.** `stop-rule-reaches-every-actor`, `child-spends-main-limit`.

**Tested and unproved.** The two hook events' input, the injected text,
where the per-actor count is kept, the lint warning.

**Referent.** "The child's stop" is the host's report that a subagent's
turn is ending, with its id and type. A child the host ends without that
report (a kill, a crash) has no stop.

**Universe.** The stop rules that apply to the actor. A host that reports
no subagent stop leaves children out; the [census](2026-12-19-site-census.md)
shows a start with no stop.

**Site.** Two more of Core's sites under Claude Code, `subagent-start` and
`subagent-stop`; in the harness, the end of a child's turn.

## Design

Two registrations in the plugin, two events in `hook::run`. The stop
counters gain the actor in their key. The start text is the generator of
the flows RFC, filtered by the rules that can apply to the actor type.

To be checked against the host's hook documentation when wiring (it has
changed between versions): that a subagent's start accepts added context
and cannot block; that its stop can block and reports the actor's id and
type; and whether a skill preloaded into a child by its definition is
reported anywhere (as far as is known it is not, which is why the
[skill witness](2026-12-19-skill-load-witness.md) accepts a whole read).

## Compatibility and reversibility

A stop rule without `agents` behaves as today. A host version without the
two events ignores the registrations. Removing them removes the two sites.

## Alternatives

- **Every stop rule judges every actor's stop.** Declined: `gates.met` at
  the stop of a child that only reads would block it for something that is
  the parent's to settle.
- **Check the words of the task handed to a child.** Declined. It was the
  field's compensation and it measured the wrong thing; whether a task
  mentions a rule says nothing about whether the child keeps it.
- **A separate mechanism by which a child inherits its parent's
  obligations.** Not needed: a requirement on an effect has no actor in it,
  so it already holds for a child. What a child must not inherit is the
  parent's evidence, and it does not (`saw_by = "actor"`).
- **Refuse a child's start.** The host does not allow it, and the spawn
  call is already a judged site.

## Evidence and tests

Kernel property tests. Hook tests: a child's stop blocked and bounded; two
children whose counts are apart; a rule without `agents` not read at a
child's stop; an actor with no type under a rule naming types. A harness
test for the same rule. One row in the two-host fixture.

## Rollout

1. Laws: [#709](https://github.com/writfold-dev/writfold/issues/709).
2. Core and the plugin:
   [#720](https://github.com/writfold-dev/writfold/issues/720).
3. The harness: [#725](https://github.com/writfold-dev/writfold/issues/725).

## Unresolved questions

None for the owner.

## Decision log

- 2026-12-19: Drafted from the review in
  [#704](https://github.com/writfold-dev/writfold/issues/704) after reading
  the plugin's registrations, `guard/rule_check.rs` and
  `guard/require/saw.rs` on `main`. Accepted under the owner's standing
  policy. Nothing is implemented.
- 2026-12-19: Owner decision: accepted as written. Asked under the
  [flows RFC](2026-12-19-flows.md) whether any row must not hold for some
  kind of child, the owner answered none, so nothing here gains an
  exemption by actor.
- 2026-12-19: A stop rule may also say which calls bring it in
  ([a stop rule scoped by what was done](2026-12-19-stop-scope.md)).
  `agents` keeps its meaning here, whose stop is judged; the calls read
  are those of that actor and of the actors it started.
- 2026-12-20: Laws step ([#709](https://github.com/writfold-dev/writfold/issues/709)).
  The kernel is `writfold_core::stopactor`: `stop_applies` (without
  `agents` the main agent's stop only, with them `guard::applies` over the
  told facts of the actor, both unknown for a child whose type the host did
  not tell) and a per-actor count (`count_of`, `with_count`, `spend_for`,
  which moves the actor's own count by `guard::stop_spend`). The counts are
  a list of `(actor, blocked)` entries so that a count's key carries the
  actor and no other actor's entry is touched. Proved in
  `Calculus.StopActor`: `stop_main_unchanged`, `stop_scope_told`,
  `child_stop_doubt_keeps_rule`, `blocks_are_apart`,
  `child_block_bounded` and `rounds_are_apart` over `n` stops, and the
  audit join per actor (`audit_spends_no_actor_block`). The only precondition
  of the link is that a count is below the machine's largest count, where
  `stop_spend` saturates.
