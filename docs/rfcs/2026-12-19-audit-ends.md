---
rfc: "2026-12-19-audit-ends"
title: "An audit rule states its end"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-19
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/706"
milestone: "Flow gaps 1: laws"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: An audit rule states its end

From a review of field experience running agent flows under Claude Code
hooks ([#704](https://github.com/writfold-dev/writfold/issues/704)).

## Summary

`mode = "audit"` needs `audit_until = "YYYY-MM-DD"`. Through that day the
rule is an audit rule, exactly as today. After it the rule enforces.
Extending an audit is an edit to the rule file. `kb lint` still reads no
clock; the day is read at the site, which already reads it.

## Motivation

The [audit-on-stop RFC](2026-12-18-audit-stop-rules.md) declined a
promotion date, for a good reason: a date that `kb lint` checks makes lint
answer differently on different days. It said the question reopens "if
audit rules are found left behind in practice", and that the answer would
then be evidence on `guard status`, not a date.

They were found left behind. The field flow kept every new refusal in an
audit period first, with a review date written beside most of them. Over
some weeks dozens of rules entered audit and hardly any left it. Nothing read the
dates, and the review that was supposed to read the evidence was a task
nobody was scheduled to do. The end state of several rules (ask instead of
deny) was never built, because the rule never had to leave audit.

That is a finding about evidence too. The counts were there, in a log, and
they were not read. Evidence on `guard status` relies on the same thing the
dates relied on: someone coming to look. An exemption that ends only when
somebody acts does not end.

So the default is turned around. An audit ends by itself, and keeping it
takes an act: a change to a tracked file, which is reviewed like any other
change to policy.

## Behaviour

```toml
schema = "writfold-guard-rule/1"
id = "finish-with-gates"
event = "stop"
require = ["run.current", "gates.met"]
action = "block"
mode = "audit"
audit_until = "2027-01-09"
```

- Through 9 January 2027 (the site's day, UTC) nothing differs from today's
  audit rule: it is judged, logged, and decides nothing.
- From 10 January it enforces. Its refusal starts with one more line:
  `audit ended on 2027-01-09; this rule now enforces`.
- `kb lint`: `mode = "audit"` without `audit_until` is an error
  (`rule.audit-unbounded`); `audit_until` without `mode = "audit"` is an
  error (`rule.audit-until-unused`); a day that does not parse is an error.
  Lint does not compare the day with today.
- `guard status` shows `!audit until 2027-01-09`, and after the day
  `!lapsed 2027-01-09` until the two keys are removed. `guard log` keeps
  the rule's counts across the lapse. `kb policy` lists each audit rule
  with its end.
- A site that cannot tell the day enforces.

The same two keys are read on a flow row
([flows](2026-12-19-flows.md)).

## Proof obligations

**Kernel.** `guard::mode_at(mode, until, today) -> Mode` in
`crates/writfold-core`: `Audit` only when the mode is audit, `today` is
known and `today` is not after `until`; `Enforce` otherwise.
`guard::effect`, `guard::stop_join` and `guard::stop_spend` are unchanged
and take its result.

**Theorems.**

- `audit_lapses`: after the day, the mode is enforce.
- `audit_within_unchanged`: on or before the day, the mode is audit, so
  `effect_audit_passes` and the `stop_audit_*` theorems of
  `proofs/Writfold/StopAudit.lean` apply as they are.
- `unknown_day_enforces`: with no day the mode is enforce (an exemption is
  never granted on an unknown).
- `enforce_unchanged`: an enforcing rule is not touched by any day.
- `bound_only_narrows`: for every input, the decision with a bound is at
  least as strict as the decision without one.

**Mutants.** `audit-outlives-bound`, `unknown-day-audits`,
`bound-off-by-one`.

**Tested and unproved.** Parsing the day, the site's clock, the words of
the refusal, `guard status`, `guard log`, `kb policy`.

**Referent.** "Audit" means: this rule does not decide, through the day its
file names. The day is the site's UTC day when the event is judged.

**Universe.** The rules that apply at the event; unchanged.

**Site.** `pre-tool-use` and `stop`, on both hosts. A site's decision
already depends on the time (`checkpoint.fresh`); the same files and the
same instant give the same decision on every clone, which a rule promoted
from a local log would not.

## Design

Two keys in the rule reader and one call at each of the two sites. The
site's clock is the one `HookEnv::now` carries, and the harness's own.

## Compatibility and reversibility

An audit rule without an end stops loading, and a rule file that does not
load is skipped and reported (or makes the site undecided when the rule is
required). There is no compatibility constraint; the repository's own
audit rules and fixtures get a day in the wiring issue. Removing the two
keys makes a rule enforce.

## Alternatives

- **Evidence on `guard status` and no date**, as the earlier RFC preferred.
  Kept (`!audit until`, the counts, `!unmatched` from the
  [census RFC](2026-12-19-site-census.md)), and not enough alone, for the
  reason above.
- **A date that `kb lint` checks.** Still declined, for the earlier RFC's
  reason.
- **Promote when the log shows N matches and no refusal.** Declined. The
  log is local, so two clones would decide differently for the same files,
  and a rule's behaviour would change with nobody having written anything.
- **Lapse into asking the operator instead of enforcing.** Not proposed. A
  rule's `action` already says whether it asks or denies; a second, softer
  landing is one more state, and an unattended session treats an ask as a
  refusal anyway.
- **A longest allowed audit.** No; the day is the author's to choose, and it
  is visible in `kb policy`.

## Evidence and tests

Kernel property tests against the model, with the boundary day. Hook tests
on both sides of the day and with no clock. One row in the two-host
fixture. Removing the call at either site fails a test.

## Rollout

1. Laws: [#706](https://github.com/writfold-dev/writfold/issues/706).
2. Core: [#713](https://github.com/writfold-dev/writfold/issues/713).
3. The harness: [#725](https://github.com/writfold-dev/writfold/issues/725).

## Unresolved questions

None open.

1. **Owner:** enforce at the lapse (proposed), or ask? *Answered on 19
   December 2026: enforce.*

## Decision log

- 2026-12-19: Drafted from the review in
  [#704](https://github.com/writfold-dev/writfold/issues/704). It reopens
  the promotion date declined on 18 December under that RFC's own
  condition, and keeps that RFC's objection: lint reads no clock. The
  sentence "Writfold never promotes a rule" becomes "the author names the
  day; Writfold never extends an audit". Accepted under the owner's
  standing policy. Nothing is implemented.
- 2026-12-19: Owner decision: accepted as written. An audit rule that
  passes its day enforces; it does not fall back to asking
  ([#713](https://github.com/writfold-dev/writfold/issues/713)).
