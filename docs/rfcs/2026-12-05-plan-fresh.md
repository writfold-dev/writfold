---
rfc: "2026-12-05-plan-fresh"
title: "Law U at the guard: plan.fresh over the run's done steps"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-05
updated: 2026-12-14
issue: "https://github.com/writfold-dev/writfold/issues/377"
milestone: "v0.6.0-dev.74"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Law U at the guard: plan.fresh over the run's done steps

This amends [premise pins](2026-12-02-premise-pins.md) at the
[guard site](2026-11-29-guard-second-round.md). Add one opt-in requirement,
`plan.fresh`. It asks whether what justified the run's done steps still
holds. It neither reopens a step nor declares a receipt out of date.

## Why the proofs missed it

In [the scope-change rehearsal](../guide/recipes/rescope-rehearsal.sh),
edit just `TASK-1` after `change#1/design` is done. `plan status` shows
`[done] !stale`; the push still passes. Changing the code too, as in
[#370](https://github.com/writfold-dev/writfold/issues/370), can make a
scoped gate stale and hold the push. Changing intent alone need not.

`plan.premise.stale` already judges the step. `gates.met` asks about owed
gates, not the step's premises; `step.met` asks about the current step,
which never moves back on staleness. A mechanical gate can declare its
own `premises`; a checklist or attestation cannot. The missing decision
is [T3](../writfold/decision-sites.md): no requirement in
`crates/writfold-kb/src/guard/require/fact.rs` asks about done steps.

## Proof obligations

### Calculus

State `Calculus.planFresh` in `proofs/Calculus/PlanFresh.lean` as an
instance of [law U](../../proofs/Calculus/Account.lean), not a second
notion of standing. For a read plan, use `universal true` on this account:

| Member | Account |
|---|---|
| Done, still holds | `(.judged, .yes)` |
| Done, known stale | `(.judged, .no)` |
| Done, some necessary records could not be read | `(.remainder, .unknown)` |

A plan not read has a single remainder for the unknown universe, **not**
an empty list. A read plan may really have no members. Prove that reducing
a read account to counts of failures and remainders preserves the word
(`plan_fresh_counts`): ordering and the number of held members do not
matter. Use `universal_yes_iff`, `universal_no_of_witness` and
`remainder_never_whole`. State `empty_plan_fresh`, `stale_step_witness`
(a known failure wins even with a remainder), `unread_only_unknown` and
`unread_plan_unknown` with doc comments. Core mutants: disallow empty
(breaks `empty_plan_fresh`), omit remainders (`unread_only_unknown`),
replace an unread plan with `[]` (`unread_plan_unknown`), or let a doubt
hide a failure (`stale_step_witness`).

### Kernel and link

In `crates/writfold-core/src/planfresh.rs`, a separate translation unit
using `guard::require::Looked` and `guard::Fact`:

```rust
pub fn plan_fact(read: Looked, stale: usize, unread: usize) -> Fact
```

| `read` | `stale` | `unread` | Result |
|---|---|---|---|
| `No` or `Failed` | any | any | `Unknown` |
| `Read` | positive | any | `Unmet` |
| `Read` | 0 | positive | `Unknown` |
| `Read` | 0 | 0 | `Met` |

Prove in `proofs/Writfold/PlanFresh.lean` for all inputs:

- `plan_fact_total`, `plan_fact_spec`: terminates and returns the table.
- `stale_step_never_fresh`: positive `stale` excludes `Met` even when the
  plan did not read.
- `unread_plan_never_fresh`: a failed or absent read, or only unread steps
  among the outstanding steps, gives neither `Met` nor `Unmet`.
- `fresh_iff`: `Met` iff `Read` and both counts zero.
- In `proofs/Writfold/Conform/PlanFresh.lean`, `plan_fact_implements`:
  `factTri` of the result equals `Calculus.planFresh` for that read and
  those counts. Link `planfresh.plan_fact` in `laws/laws.toml`.

Kernel mutants: `stale-step-fresh` breaks `stale_step_never_fresh`;
`unread-plan-fresh` and treating unread steps as held break
`unread_plan_never_fresh`; `stale-is-unknown` and checking unread before
stale break `plan_fact_spec`. Exercise `No` and `Failed` separately.

### Tested boundary and claims register

The proof starts at the read result and counts. Test the rule reader,
run and subject resolution, listing, folding, KB lookups, Git hashing,
projection to those counts, and text and JSON separately. No new write
or crash protocol: this is a read at the existing guard site.

Add this [claims-register](../guide/assurance.md#claims-register) row:
`plan.fresh` refers to the current run selected by the session, work-tree
or shared pointer for the command's effective directory. Its universe is
all done steps not superseded by a newer loop round, including splices.
A failed read names the missing run, plan or subject; a partial judgment
names the first unread step and cause and counts the rest in `owes`, even
beside a stale witness. A matched rule takes its action on `Unknown` as
on `Unmet` (`guard.decide`); audit logs rather than blocking. This is
cooperation, not a receiver. No change to posture before a match.

## Behaviour

```toml
# .writfold/guards/push.toml
schema = "writfold-guard-rule/1"
id = "push"
event = "pre-tool-use"
commands = ["git push"]
require = ["run.current", "gates.met", "plan.fresh"]
action = "deny"
```

With just the task record edited, the rule's line in `kb guard check
--kind shell --command 'git push'` reads:

```text
guard push [deny] git push owes: step change#1/design is done but no longer holds: premise TASK-1 [moved]; next: writfold kb plan status @.writfold/guards/push.toml
```

Name the first stale step in plan order, what moved in `plan status`'s
words and the number of other stale steps. For a gate, give its own
agent remedy, e.g. `writfold kb gate run design-review`. On doubt, say
what could not be read, e.g. `cannot read premise TASK-1 of step
change#1/design`. Preserve the existing run and pointer context.

`guard status` shows `requires … plan.fresh`, `would-deny` for this rule
and an `owes:` line (`!unknown` on a doubt); `would-pass` once every
requirement holds. No new exit codes: this denial is 3 from `guard check`
and 2 from `guard status`. Ask, Stop and audit retain their existing
behaviour. Keep the JSON shape: `owes`, `decided`, `effect` and the
rule's `way_past`. In `guard status --ways` and `way_past`, distinguish
meeting a gate from a person's `writfold kb plan repin --step S --premise
ID --revision R --reason TEXT --by WHO`, recorded in
`runs/<run>/plan/adoptions/adopt-*.json`. Never offer the person's command
in a refusal ([#249](https://github.com/writfold-dev/writfold/issues/249)).

## Design

- Gather once for a matched group that asks for the word, using the same
  run and place as `step.met`. No run is `No` (unknown as for `gates.met`);
  an indeterminate place or failed plan read is `Failed`. Use
  `plan::Loaded::open`'s fold and adoptions. Preserve listing errors:
  both `plan/fold.rs::read_under` and `plan/adoption.rs::read` currently
  flatten `read_dir` errors. A failed listing, a broken snapshot or an
  invalid event must not become “no plan” or “no adoption”. Use `Failed`
  if the membership cannot be established; if only a known step's
  records are incomplete, account for that step as unread.
  Only a known absent plan or a read plan with no done members is
  vacuously met. A required subject or judgment that cannot be obtained
  is not a pass.
- Select `done.is_some()` and not `graph.superseded(&step.path)`. Exclude
  skipped, open and future steps. Use `plan::judge`'s per-step gates,
  including deliveries, the gate's `accept` and the step's own run-record
  window. Keep the existing waiver disclosure. Resolve recorded premise
  IDs to present KB bytes under any adoption in force, not to the latest
  template or a later step's pins.
- Use the linked `plan.premise.stale` on told inputs. A non-holding gate,
  moved pin, known missing record or ambiguous ID is a witness. Separate
  `Now::Unreadable` **before** missing, ambiguous and unreadable collapse
  to `Pin::Unreadable`: it is a doubt here even though `plan status` flags
  all three `!stale`. With a readable plan, a witness wins even on the
  same step as an unread file; count the step once as stale and still
  name the unread file. Otherwise count a step with unread records once
  as unread. Never infer `Met` by filtering out a failed read.

## Compatibility and alternatives

This is a guard word only, not a `close_requires` change. No schema,
record, default rule, current step or existing requirement changes. An
older binary reports the rule invalid and cannot guard with it; upgrade
before enabling it, remove the word before downgrading. Do not widen
`step.met` or `gates.met`: both would change rules that never asked about
done steps. Do not add `plan rescope`: an assertion cannot invalidate
otherwise current evidence. A changed intention that nobody records, or
a record no step or gate names, is still outside this check.

## Evidence and rollout (v0.6.0-dev.74)

1. Add the calculus, extracted kernel, proofs, links and mutants, regenerate
   `laws.md` and the assurance table, and record a passing
   `scripts/release claims` (drift, `lake build`, axiom audit, mutants)
   **before** the parser accepts the word.
2. Wire `Require::PlanFresh`, the rule reader, `guard/require` and
   `guard/ways.rs` in `crates/writfold-kb`. Exercise the table in
   `tests/guard_plan_fresh.rs`, including no plan versus a failed listing,
   invalid events, adoption, mixed witnesses and doubts, skipped steps
   and superseded rounds. Compare hook, check and status, test the ways
   against their files and keep all existing guard goldens byte-identical.
3. Extend [#374](https://github.com/writfold-dev/writfold/issues/374)'s
   rehearsal and `kb_rescope_recipe.rs` in the CLI (`apps/writfold` after
   the move). Until then keep the documented premise-only pass. With the
   word, show the edit alone denying; splice `plan use rescope`, redo and
   close those steps, and show the original step **still stale**. Only
   after review and explicit adoption for that step does the push pass
   with all gates met. Retain the separate gate-premise case. Update
   `hooks.md`, `run-graph.md`, `changes.md`, T3 and the claims register;
   run quality and unit on main.

## Decision log

- 2026-12-05: accepted under the owner's standing acceptance for #377.
  Separate `planfresh` module; unreadable is a doubt; adoption belongs
  in the ways table, not the refusal.
- 2026-12-13: resumed against `89f67e75`. Distinguished an absent plan
  from an unread listing and made the recorded claims run a prerequisite
  to wiring. This decision does not record a proof run or a rehearsal.
- 2026-12-13: Prepared the kernel, law, link and mutant sources. The
  guard remains unwired pending a recorded proof run.
- 2026-12-14: Wired the guard after the claims record in `10cbbf37`.
  The plan and adoption readers reuse the evidence lister, retaining
  failures in the fold. The guard discloses accepted waivers, including
  delivery checks. The CLI rehearsal now exercises all seven cases;
  the guard tests cover the tested boundary. This is not a release or a
  quality or unit gate receipt.
