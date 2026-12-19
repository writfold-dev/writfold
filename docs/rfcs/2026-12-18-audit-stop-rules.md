---
rfc: "2026-12-18-audit-stop-rules"
title: "Audit mode on stop rules"
status: accepted
implementation: complete
authors: [Fable]
created: 2026-12-18
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/508"
milestone: "Harness 3: the owner's flow"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Audit mode on stop rules

A stop rule can block the end of a turn, so it should be possible to try
one before it decides, as a `pre-tool-use` rule can be. From an adopter
report ([#506](https://github.com/writfold-dev/writfold/issues/506), ask 4).

## Summary

`mode = "audit"` is accepted on a rule with `event = "stop"`. The rule is
judged exactly as an enforcing one, its would-be decision goes to the guard
log, and the turn ends as if the rule were not there. A promotion date on
an audit rule is declined.

## Proof obligations

**Kernel.** `writfold_core::site` (the stop decision, `block_again`) and
`guard::effect`. The mode joins the stop decision where `effect` joins it
for a call.

**Theorems.**

- `stop_audit_never_blocks`, `stop_audit_never_nudges`: under audit, no
  judged outcome continues the turn.
- `stop_audit_spends_nothing`: evaluating an audit rule leaves the block
  count and the nudged flag as they were. It cannot use up an enforcing
  rule's `limit` or its once-per-session nudge.
- `stop_enforce_unchanged`: for an enforcing rule the decision is today's,
  and `block_bounded` still holds.
- `stop_audit_changes_no_other_rule`: the decision of a stop whose rules
  include an audit rule equals the decision without that rule.

**Mutants.** `stop-audit-blocks`, `stop-audit-spends-limit`,
`stop-audit-masks-enforcing`, each breaking the theorem it is named for.

**Law.** The one `guard::effect` is linked to (`effect_audit_passes`): an
audit rule is no rule at the site. No new law.

**Tested and unproved.** The rule reader, the hook's output and the guard
log line.

**Referent, universe, site.** The words `would-block` and `would-nudge`
are about the rule's judged decision at this stop. The universe is the stop
rules that apply; nothing is left over by this change. The site is `stop`,
and an audit rule gives it nothing.

## Motivation

Since `action = "block"` a stop rule is a decision. A wrong one costs a
turn that will not end. `mode` on a stop rule is refused today, so the only
soft form is the nudge, and a nudge still continues the turn once. A team
that soaks every new refusal before enforcing it has no way to soak this
kind.

## Behaviour

```toml
schema = "writfold-guard-rule/1"
id = "finish-with-gates"
event = "stop"
require = ["run.current", "gates.met"]
action = "block"
mode = "audit"
```

- At a stop, an audit rule prints nothing to the harness. The hook writes
  one line to stderr, `writfold kb hook: guard rule <id> (audit) would
  block: <reason>`.
- One guard-log entry is written per evaluation, passes included, with the
  event, `decided` (`block`, `nudge` or `pass`) and `effect: pass`.
- `guard status` shows `would-block` or `would-nudge`, flags the rule
  `!audit` and counts a refusing one under `audit=`, exit 2. `guard log`
  gains its row and the `next: remove mode = "audit"` line when the rule
  matched and never refused.
- `guard check --event stop` exits 0 for a stop where only audit rules are
  unmet, and says so on stderr.
- `kb lint` warns `policy.required-audit` for a required stop rule in
  audit.
- The harness's stop site
  ([#467](https://github.com/writfold-dev/writfold/issues/467)) reads the
  same rule the same way.

Any value of `mode` other than `enforce` and `audit` is still refused.

## Design

The rule reader stops refusing the key on stop rules. The stop evaluation
leaves audit rules out of the decision and out of the counters, and logs
them. No file format beyond the one key's wider reach, and no new schema
name.

## Compatibility and reversibility

A binary without this refuses the rule file, and a rule file that does not
parse is skipped and reported, as today. Removing the key makes the rule
enforce.

## Alternatives

- **Soak as a nudge.** It changes the session: the turn continues once.
  What a team wants to learn is what a block would have done, without
  doing anything.
- **A `promote_by` date, with a `kb lint` warning once past.** Declined.
  `kb lint` gives the same answer for the same files on every day and in
  every clone, and a date would end that for a reminder. Whether a rule is
  ready is shown by what it would have refused: `guard log` counts it and
  prints the `next:` line, and `guard status` flags every audit rule. A
  date can stay in a comment in the rule file. Reopens if audit rules are
  found left behind in practice; the answer would be evidence on
  `guard status` (since when, how many matches), not a date. Writfold
  never promotes a rule.

## Evidence and tests

Kernel property tests. Hook tests: an audit blocking rule beside an
enforcing one (the enforcing one still blocks, its limit is not spent by
the audit one); an audit nudge does not set the flag; the log line. One
audit stop rule in the two-host fixture of
[#477](https://github.com/writfold-dev/writfold/issues/477). Removing the
mode check at the stop site fails a test. Proofs, unit and quality gates.

## Rollout

1. The kernel change with its theorems, mutants and link; the proofs gate.
2. The rule reader, the hook, `guard check`, `guard status`, `guard log`
   and the guide.

Milestone: Harness 3: the owner's flow.

## Unresolved questions

None.

## Decision log

- 2026-12-18: Accepted under the owner's standing policy and blanket
  approval of this day, from the triage of
  [#506](https://github.com/writfold-dev/writfold/issues/506). The
  promotion date is declined with its reason above.
- 2026-12-19: Built (#508). The kernel is `guard::stop_join` and
  `guard::stop_spend`, proved in `proofs/Writfold/StopAudit.lean`; the join
  also serves the nudge flag, so there is one function for "an audit rule
  adds nothing" rather than one per stop outcome. The rule reader, the
  hook, the harness's stop site (which calls the same `guard::stop`),
  `guard check --event stop`, `guard status` and `guard log` follow.
- 2026-12-19: the declined promotion date is reopened, under the condition
  stated above, by [2026-12-19-audit-ends](2026-12-19-audit-ends.md): the
  day is read at the site, and `kb lint` still reads no clock.
