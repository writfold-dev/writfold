---
rfc: "2026-12-23-checked-claims"
title: "Checked claims: what exists, two recipes, and controls for a command gate"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-23
updated: 2026-12-23
issue: "https://github.com/writfold-dev/writfold/issues/1054"
milestone: "v0.6.0-dev.94"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Checked claims

A proposal reached us from field experience running agent flows: have an
agent state its task as claims, each with a check that is independent of
the agent, and let only the checks say which claims are established. It
asked for a claim record, a graph of claims, a vocabulary for the strength
of evidence, inventories that must be complete before "all" is said, and
verbs to propose, challenge and verify a claim.

This RFC is the review of that proposal against what is built. Most of it
exists, proved, under the names Writfold already uses. It records that
mapping, says what is not built and why, adds two recipes, and proposes one
small key, `controls`, which is held until a measurement says it is worth a
kernel.

Accepted on 23 December 2026 under the owner's standing approval. What is
accepted: the mapping, what is not built, and slice A. **Slice B is held:**
its laws are stated here, and no kernel, key or receipt field is built
until the calibration's line in the decision log says go
([#1059](https://github.com/writfold-dev/writfold/issues/1059)).

## Summary

- **No claim record, no claim graph, no `claim` verbs, no strength words.**
  An obligation is a gate. The "for all" rule is law U. A counterexample
  refuting a partial universe is `universal_no_of_witness`. The table in
  [What exists already](#what-exists-already) gives each idea its place.
- **Slice A, no decision logic.** Two recipes with rehearsals the unit gate
  runs:
  - `check-with-controls.sh`: a check counts as passing only after the same
    command refused each known violation kept beside the gate.
  - `every-member.sh`: law U for a check that is run once per member of a
    list. A member that fails is a witness even when the list is partial; a
    member nobody could judge leaves the answer unknown.
- **A measurement** of whether controls catch a weakened checker, what they
  wrongly refuse and what time they add.
- **Slice B, held.** A `controls` key on a mechanical gate, judged by one
  proved conjunction. Built only if the measurement says so. Its laws are
  stated here so that nothing is wired before them.

Nothing changes for a gate that uses neither recipe nor, later, the key.

## Proof obligations

Slice A: none. No decision logic changes. Both recipes are commands a gate
runs. What they exit with is read by the proved `gate::answered` and
`gate::outcome`, as for any command.

Slice B, when it is taken up:

**Law.** `proofs/Calculus/Control.lean`, plain Lean. One new word and one
conjunction. A sketch, not compiled:

```lean
import Calculus.Word
namespace Calculus

/-- The word of a gate's controls. Each run is the check's own word about
one known violation: `no` is a refusal, which is what a control asks for.
The word is `yes` exactly when every declared control was run and refused.
It is never `no`: a control the check let through says the check cannot
tell, not that the subject is wrong. -/
def controls (declared : Nat) (runs : List Tri) : Tri :=
  if runs.length == declared && runs.all (· == .no) then .yes else .unknown

/-- A run's word under its controls. -/
def controlled (main : Tri) (declared : Nat) (runs : List Tri) : Tri :=
  Tri.and main (controls declared runs)
```

- `controls_yes_iff`: `controls d rs = .yes ↔ rs.length = d ∧ ∀ o ∈ rs, o = .no`.
- `controls_never_no`: `controls d rs ≠ .no`.
- `controlled_yes_iff`: a pass exactly when the run passed, every declared
  control was run and each was refused.
- `controls_only_withhold`: `controlled m d rs = .yes → m = .yes`.
- `missed_control_never_passes` (`.yes ∈ rs`),
  `undecided_control_never_passes` (`.unknown ∈ rs`),
  `unrun_control_never_passes` (`rs.length ≠ d`): none of the three is ever
  `.yes`. The third is stated over what the definition declares, not over
  what a caller supplied: a theorem over the runs supplied cannot see the
  run a caller forgot (the lesson of
  [#432](https://github.com/writfold-dev/writfold/issues/432) and
  [#433](https://github.com/writfold-dev/writfold/issues/433)).
- `failure_stands`: `controlled .no d rs = .no`. A failure is the check's
  answer about the subject, whatever its controls did.
- `controls_never_refute`: `controlled m d rs = .no ↔ m = .no`.
- `no_controls_unchanged`: `controlled m 0 [] = m`.

No new family of laws: this is `Tri.and`, as
[`gate::outcome_kept`](../../crates/writfold-core/src/gate.rs) is, with one
new word beside `keptTri`.

**Kernel.** `writfold_core::gate::control`, small, in the Charon
`start_from` list:

```rust
/// One control's run, from `gate::outcome` of its ending.
pub enum Control { Refused, Missed, Undecided }      // Fail, Pass, Unknown
pub fn control(outcome: Outcome) -> Control;
/// A run's outcome under the controls its definition declares.
pub fn outcome(main: Outcome, declared: usize, runs: &[Control]) -> Outcome;
```

`gate run` and every reader of a receipt call the same `outcome`. A receipt
that records a pass under a definition declaring two controls, and holds
fewer than two refusals, reads `unknown` in every reader. Link theorem
`gate_control_outcome_implements` to `Calculus.controlled`; total.

**Mutants.** `missed-control-passes`, `undecided-control-passes`,
`control-count-ignored` (each breaks `controlled_yes_iff`);
`missed-control-hides-failure` (breaks `failure_stands`);
`missed-control-fails` (breaks `controls_never_refute`).

**Tested and unproved.** Reading the key; listing and hashing each entry
(the reader `inputs` uses); copying a control to a private directory;
running the command there; the receipt codec; the gate row.

**Referent.** `controls=2/2 refused` is about the entries the definition
names, at the bytes in its digest. The definition chooses them.

**Universe.** The declared controls and nothing else. The word says the
command refused these violations. It does not say it would refuse another
one. The remainder is printed as the control that was missed, undecided or
not run.

**Site.** The gate judgment every reader shares. A control it cannot judge
leaves the gate owed as `unknown`.

No protocol changes: the receipt is written once, after every run, in the
write it is written in today. No TLA+ model.

## Motivation

Three things go wrong in agent flows. The proposal names the second and the
third. The first is what its own worked example shows, and this repository
has met it before.

1. **A check written for one task passes without checking.** A search
   pattern with a typo finds nothing and exits 0. A script looks in the
   wrong directory. Writfold has met this before: `["true", "&&", "cargo",
   "test"]` used to record `pass` without running the tests
   ([#228](https://github.com/writfold-dev/writfold/issues/228)); a Vale
   configuration that matches nothing is caught by the profile's canary
   line, and the run reads `unknown`
   ([delivery modes](../guide/delivery-modes.md#documents-and-vale),
   `vale::rules`). A script an agent writes for one task has had no second
   reader, and nothing asks of a command gate what the canary asks of Vale.
2. **"All callers are migrated" after a text search.** The rule that
   refuses this is proved (law U). No guide page shows how to use it when
   the members are targets or call sites and each is judged by a command.
3. **A conclusion about a system from one function.** A reader who sees
   that a predicate's bytes are the same in two releases can conclude that
   a fault is still open when the fix went in front of it. This repository
   has such a pair: `ground::of_receipt` did not change while
   `receipt::of_receipt` was added before it
   ([receipt validity](2026-12-15-receipt-validity.md)). No check catches
   that reading. It is a control for assertion review, which
   [#444](https://github.com/writfold-dev/writfold/issues/444) already
   asks for.

An offline rehearsal outside this repository tested the proposal's own
example: a hand-written checker for a small C++ client, with a compiler
probe for call sites and a sweep of 204 traces. Its figures reproduce. The
checker also accepted two wrong candidates written against it in a few
minutes (one that used the new API only in the probe's build, one that
printed the expected trace without making the calls), missed an old call
inside an uninstantiated template and another in a build nobody listed, and
left a correct refactor unknown because it expected exactly two call sites.
A careful author's checker for thirty lines passed two candidates built to
fool it, was blind to two old calls and was too strict once. Each of the
first four is a violation that checker, run on it as a control, would have
failed to refuse. That is evidence for item 1, and item 1 is the only part
of the proposal this RFC finds worth a kernel.

## What exists already

| Idea | Where it is | Law or kernel |
|---|---|---|
| A claim with a check, a scope and what it depends on | a gate: `argv`, `scope`, `premises`, `inputs`, `base`, and a receipt bound to each ([gates](../guide/gates.md)) | `gate::judge`, `Calculus.premised`, law I |
| Kinds of evidence that are not one scale | four classes and a policy that is a set of standings, not a threshold; issuers read from a reference's form | `class_never_promoted`, `Accept`, `issuer_never_promoted` ([Evidence.lean](../../proofs/Calculus/Evidence.lean)) |
| "All" needs a complete inventory | a scope gate's manifest says `complete` or `partial`; a partial one gives no units ([research](../guide/research.md)) | `universal_yes_iff`, `remainder_never_whole` ([Account.lean](../../proofs/Calculus/Account.lean)) |
| One counterexample refutes, complete or not | `account::every`, `find --where … --expect none` | `universal_no_of_witness`, `every_no_iff` |
| Nothing found is not nothing there | a `none-found` row cites a look and what it searched | `absence_needs_whole` |
| A page, a passage, whether it applies, whether the code meets it | a snapshot; a citation at a revision; a person's or reviewer's statement ("grounded is not the same as relevant"); a gate whose `premises` name the record that holds the reading | `store::snapshot`, `ground::cited`, `bind` |
| A source that moved re-opens what stood on it | a moved premise, input, base or citation makes the receipt `stale`; `ages_as` ages one about outside state | `premises_only_withhold`, `inputs_moved_never_current`, `another_pass_cannot_renew` |
| What is owed comes back as the next action | `why:` and `next:` on every owed row; a stop rule that refuses the stop with what is owed, a bounded number of times ([harness](../guide/harness.md)) | `Calculus.Turn.stop_bounded` |
| The obligations outlive the session | they are files in the run | |
| An agent cannot quietly drop an obligation | the receiver reads the required set at the operator's policy revision; a skipped step is never shown done; an edited definition reads `policy moved` | `handoff::strict`, `statement_never_passes` |
| Propose, inspect, challenge, verify, explain | a definition file; `gate status`; `gate verify` and an `unsupported` row; `gate run`; `why:` | |
| A one-off check becomes a kept one | a script beside a definition is in its digest; a rule soaks in `mode = "audit"` | |

What each row claims and does not is on the page it links. In particular
the tiers still hold: recorded evidence resists mistakes, a guard resists
what a hook sees, and only a receiver resists a worker that edits its own
checks ([assurance](../guide/assurance.md#limits)).

## Behaviour

### Slice A: `check-with-controls.sh`

```toml
# .writfold/gates/no-relative-timeout.toml
schema = "writfold-gate/1"
id = "no-relative-timeout"
version = 1
class = "mechanical"
argv = ["sh", "{gate}/check-with-controls.sh", "{gate}/no-relative-timeout.controls", "{artifacts}/controls", "--", "sh", "{gate}/no-relative-timeout.sh"]
timeout_seconds = 120
scope = ["src/**"]
inputs = ["no-relative-timeout.controls/"]
unknown_exit = [3, 127]
accept = ["satisfied"]
```

`no-relative-timeout.controls/` holds one directory per known violation: a
small tree in which the check must find something (`wrapped-call/`,
`in-a-macro/`). The wrapper:

1. runs the check on the subject. A status other than 0 is returned as it
   is: a failure stands (the check's own statuses must not include the
   wrapper's 3);
2. copies each control into the work directory it was given and runs the
   same command with that copy as its working directory. The directory is
   under `{artifacts}`, which is the one place a contained gate (one that
   declares `outputs`) may write besides its outputs. The command must
   exit with a status that is neither 0 nor one the wrapper treats as "did
   not run";
3. exits 0 only when every control was refused. A control that passed, a
   control that could not be run, or no control at all exits 3, which the
   definition lists in `unknown_exit`.

The wrapper's last lines name each control and what happened to it
(`control in-a-macro: not refused (exit 0)`), since the gate row shows a
status and nothing else.

The gate then reads `satisfied`, `failed` or `unknown` as any command gate
does. The controls and both scripts are in the definition's digest, so
editing or deleting a control makes earlier receipts `stale`. **Whose word
it is:** the wrapper's. Writfold sees an exit status.

The rehearsal runs: no control directory; every control refused; one
control passed; one control timed out; a control edited after a pass; a
failing subject beside a missed control. The exact `argv` above is settled
by the rehearsal.

### Slice A: `every-member.sh`

```toml
# .writfold/gates/callers-migrated.toml
schema = "writfold-gate/1"
id = "callers-migrated"
version = 1
class = "mechanical"
argv = ["sh", "{gate}/every-member.sh", "{gate}/callers-migrated.members", "{artifacts}/report.json", "--", "sh", "{gate}/callers-migrated-one.sh"]
timeout_seconds = 1800
scope = ["**", "!target/**"]
inputs = ["callers-migrated.members"]
retain = ["report.json"]
unknown_exit = [2, 127]
accept = ["satisfied"]
```

The members file is the operator's list: build targets, configurations,
services. It is an `inputs` entry, so editing the list makes an earlier
receipt `stale`. The wrapper runs the per-member command once for each. It
runs every member and does not stop at the first failure, so one run names
every witness.

**The report names what was not examined, not only that something was
not.** A report that says "2 unknown" sends its reader back to find out
which; this one is for daily work, so:

- `report.json` has one row per member, in the list's order: `held`;
  `witness`, with the command's status and its last lines; or
  `not examined`, with why (`could not be judged (exit 127)`,
  `timed out after 60s`, `not reached`, `named twice in the list`).
- It has a `not_examined` array of those names by themselves, the counts,
  and the digest of the members file. It says what the universe was: the
  members of that file, and nothing that is not listed.
- It is written before the first member, with every member `not reached`,
  and rewritten after each. A run that is killed leaves a report that
  names what it did not reach.
- The wrapper's last lines name them too, because a gate row shows a
  status and not a file: a count line, then `witness: NAME (exit 1)` and
  `not examined: NAME: REASON`, one line each; past twenty of a kind, the
  first twenty, a count and the report's path.
- A member's last lines are cut to twenty lines and 2 KiB, so the report
  stays inside what `retain` keeps. Past that the names stay and the
  lines go.

It exits:

| Case | Exit | The gate reads |
|---|---|---|
| any member failed, whatever else happened | 1 | `failed`; the report names the witness |
| no member failed, and one could not be judged or the list did not read | 2 | `unknown`; the report names the remainder |
| the list is empty | 2 | `unknown` |
| every member held | 0 | `satisfied` |

This is `account::every` written as a script, and the page says so. The
list is whole only for what the operator listed: a target nobody listed is
not in the universe, and the guide section says in whose hands that is. It
also says what a migration inside one build should try first: remove or
deprecate the old API and build every listed target, which makes the
compiler the inventory.

### Slice B: the `controls` key (held)

```toml
controls = ["controls/wrapped-call/", "controls/in-a-macro/"]   # 1 to 8 entries beside the definition
```

```text
$ writfold kb gate run no-relative-timeout
gate no-relative-timeout [satisfied] mechanical pass exit=0 controls=2/2 refused at api@4be03f7897b6 scope=… paths=12 @runs/run-…/gates/no-relative-timeout-….json:1

gate no-relative-timeout [unknown] mechanical unknown exit=0 controls=1/2 refused at api@4be03f7897b6 …
  why: control controls/in-a-macro/ was not refused (exit=0): this check cannot tell that violation from a pass
  next: fix the check or the control, then: writfold kb gate run no-relative-timeout
```

- Accepted on a mechanical gate. A directory entry is a control for a
  repository gate: it is copied to a private directory and the command is
  run with that directory as the tree. A file entry is a control for a
  candidate gate: `{candidate}` and `{source}` expand to it. Refused at its
  line on any other class and beside `base` (a control has no history).
- Controls run only after the subject passed, each under the gate's
  timeout, and contained exactly as the gate's own run is.
- The receipt gains `"controls": [{"path": …, "outcome": "fail", "exit_code": 1}, …]`.
  A gate without the key writes the receipt it writes today.
- The entries join the definition digest by the inventory rules of
  `inputs`. An entry that does not read refuses the definition.
- `gate verify` runs the controls again.
- **What it claims, and what it does not.** The command refused these
  violations at these bytes and then passed the subject. It does not claim
  the command would refuse any other violation, and it does not say who
  wrote the controls. An agent that writes a check can write its controls;
  both are in one diff for a reviewer, and a receiver reads both at the
  policy revision.

What an existing setup can notice: nothing, until it writes the key.

## Design

Slice A is two POSIX shell scripts under `docs/guide/recipes/`, each with a
`-rehearsal.sh` and a test in `apps/writfold/tests/` that runs it against
the real binary, as `changed-scope-rehearsal.sh` is run.

Slice B adds the key to the one definition parser, the entries to the
definition digest through the input inventory, the control runs to
`gate run` after a pass, the `controls` array to the receipt, and the call
to `gate::control::outcome` in the receipt reader that every reader shares.
A crash before the receipt is written leaves nothing, as today.

## Not built, with the reason

| Proposed | Reason |
|---|---|
| A claim or obligation record, a graph of claims, dependencies between gates | an obligation is a gate; references are leaves; a general evaluator that derives "met" from grounded premises is the assessed gate removed on 21 November ([evidence-governed execution](2026-11-25-evidence-governed-execution.md#not-built-with-the-reason)). Currency across runs has its own calculus ([#435](https://github.com/writfold-dev/writfold/issues/435)) |
| Verbs to propose, inspect, challenge, verify and explain a claim | each exists under a gate verb; a second name for one thing is what the [simplification](2026-12-18-simplification.md) removed |
| A recorded strength for evidence (proved, exhaustively checked, tested) | a label the gate's author writes and nothing checks. What a pass means is the checker's; Writfold records that this command exited so on these bytes |
| Call-site inventories from a compiler, and adapters per language, in Core | what a program refers to is the checker's question. A producer of code facts is optional and outside ([#140](https://github.com/writfold-dev/writfold/issues/140)). The recipe shows where its answer goes |
| A verdict per member read from one run's report (a composite gate) | declined for now in [#405](https://github.com/writfold-dev/writfold/issues/405) and [#506](https://github.com/writfold-dev/writfold/issues/506). `every-member.sh` is the recipe that shows whether it is needed |
| Counting how many peers follow a convention, as a check | it needs a classifier per convention, which is itself an unchecked program; where it is a text search the counts are the weak evidence the rule is meant to refuse. The questions (which group is this code in, who is the exception, why) belong in a review checklist's `instructions` |
| A search for two situations that would look the same and need different conclusions, as a mechanism | the set of situations cannot be listed, so it is a prompt, not a decision. For a kernel it holds by construction. The discipline is the [claims register](../guide/assurance.md#claims-register): a referent, a universe, a printed remainder |
| A model that judges whether a passage applies or what it means, inside Core | model-evaluated policy stays outside Writfold; a gate may call anything ([#266](https://github.com/writfold-dev/writfold/issues/266)) |
| A temporary check an agent wrote, trusted because it ran | a command gate may run anything. Trust comes from its controls, from review of its diff and from the receiver |
| A new project, or a new component beside Core, the harness, the crawler and the KB | nothing here needs one |

## Compatibility and reversibility

Slice A adds files under `docs/guide/recipes/` and tests. Deleting them
reverts it.

Slice B: the key joins the digest only when written, so no existing
receipt moves. An older binary refuses the key, as it refuses any unknown
key, so such a gate reads `[invalid]` there and is never met. Removing the
key from a definition makes its receipts `stale` once. After a revert of
the release, a receipt that holds a `controls` array must read to the older
binary as a receipt made under `unknown_exit` reads to a binary before that
key: `[invalid]` and counted, never a pass. Slice B's tests include that
read.

## Alternatives

- **Nothing.** The mapping table alone answers the proposal. The recipes
  cost a few hundred lines and are the cheapest way to learn whether
  controls matter.
- **The recipe and never the key.** This may be the outcome. What the key
  adds is that Writfold, not a wrapper, ran the controls and recorded each
  result; a `why:` line that names the missed control; and a reader that
  refuses a pass recorded without them.
- **Mutation testing of the subject.** It asks whether a test suite
  notices a change to the code, for one language, at a cost of hours. A
  control asks whether this command notices this violation, for any
  command, in the time the command takes. Both can be gates.
- **Controls that must pass.** A check that refuses everything is seen the
  first time it is run. Left out.
- **A second model that reviews the checker.** A gate may run one. It is
  not a decision of Core.

## Evidence and tests

Slice A: the two rehearsals and their tests in the unit gate.

**The calibration** (its script and report under
`docs/rfcs/2026-12-23-checked-claims/`). Thresholds are fixed and written
there before the run.

- Corpus: the script checks this repository ships (`links-check.sh`, the
  commit-format and research-document fixtures, `payload-labels.sh`,
  `person-verbs.sh`, `changed-scope.sh`), each with two hand-written
  controls.
- A fixed list of weakening edits is applied to each checker, one at a
  time: a typo in the pattern, the wrong directory, an inverted test,
  `|| true`, an early `exit 0`, an emptied loop body.
- **False accept:** weakened checkers that still pass their real subject,
  without the wrapper and with it.
- **False reject:** unweakened checkers that read `unknown` or `failed` on
  their good subject because of a control. The target is none.
- **Time added:** wall time of one gate run with and without the wrapper,
  the median of five on an idle machine.

**Thresholds** (settled 23 December 2026). Slice B goes on only when all
five hold:

1. at least a third of the applicable weakenings are silent: the weakened
   checker still passes its real subject with no wrapper;
2. the wrapper turns at least four in five of the silent ones `unknown`;
3. no false reject;
4. a gate with two controls takes at most three times its time without
   them, plus one second;
5. the wrapper is in use on three real gates of a working flow. This one
   comes from use and not from the script; the decision-log line names
   the gates.

The review of the proposed thresholds found them sound and added two
things. The fourth is new: the draft measured the time and set no bound on
it. And the report states a limit: the controls and the weakenings have
one author, and the controls are committed before the script that weakens.
So the measurement bounds what controls catch when they are written with
care. It says nothing of a check written to fool them, which is the
receiver's ground.

**A seeded-change trial** is not part of slice A (decided 23 December
2026). It spends model calls and stays with
[#406](https://github.com/writfold-dev/writfold/issues/406): ten past
changes of this repository with a known later fix, each with a plausible
wrong variant, expected results sealed before the run, one arm with
ordinary gates and one with the recipes. It counts wrong candidates
accepted at handoff, correct ones refused or left unknown, repairs made
before handoff, and added calls and time. Ten is too few for a rate; it
reports counts.

Slice B: the proofs gate (drift, build, axiom audit, the mutants above),
then unit and quality. The rehearsal of `check-with-controls.sh` is kept
and run against the key, so the two must give the same standings.

## Rollout

Tracker [#1054](https://github.com/writfold-dev/writfold/issues/1054).

**Slice A**, in v0.6.0-dev.94. It touches no kernel:

1. [#1055](https://github.com/writfold-dev/writfold/issues/1055) **Recipe: a check that shows it can refuse
   (`check-with-controls.sh`).** The script, a definition in the guide,
   the rehearsal with its six cases, the test. Guide: a section in
   [gates](../guide/gates.md) after "An external checker as a gate".
2. [#1056](https://github.com/writfold-dev/writfold/issues/1056) **Recipe: a check owed for every member of a list
   (`every-member.sh`).** The script, the rehearsal, the test, a kept
   `report.json` that names each member not examined. Guide: a section in
   [research](../guide/research.md) that states the universe and what a
   compiler can and cannot list.
3. [#1057](https://github.com/writfold-dev/writfold/issues/1057) **Fixture for assertion review: unchanged bytes,
   changed behaviour.** For [#444](https://github.com/writfold-dev/writfold/issues/444): a packet in which a fresh
   citation of an unchanged function supports the wrong conclusion, with
   the caller as the evidence that refutes it. A fixture oracle outside
   product code, as that issue requires.
4. [#1058](https://github.com/writfold-dev/writfold/issues/1058) **Calibration.** The script, the thresholds written
   first, the report, and a decision-log line here that says go or no go
   for slice B. Needs item 1.

**Slice B, held:** one issue, [#1059](https://github.com/writfold-dev/writfold/issues/1059), blocked by #1058. If it
is unheld it is built in this order, each its own change: the law
(`proofs/Calculus/Control.lean`, its mutants, the laws page); the kernel
`gate::control`, linked and proved, with its `laws/laws.toml` rows, the
claims-register row and `proofs/claims.json`; the wiring of the key
(parser and diagnostics, digest, the control runs, the receipt field, the
shared reader, `gate verify`, the gate row and its JSON); the guide, and
the rehearsal run against the key.

Item 3 should land with or before #444. Slice B touches the gate runner
that [#437](https://github.com/writfold-dev/writfold/issues/437) also touches; whichever is second rebases.

## Unresolved questions

1. Whether a candidate gate's file controls are in the first cut of slice
   B or follow it. Decided if slice B is unheld.

Settled on 23 December 2026: the thresholds (above); the seeded-change
trial is not part of slice A; the key, if it is ever built, is named
`controls`.

## Decision log

- 2026-12-23: Drafted from a review of the proposal against the tree at
  `710d08d1`. Not accepted. Slice A is recipes and tests and may proceed as
  ordinary issues. Slice B is blocked on the calibration and on the owner's
  thresholds; no kernel, key or receipt field may be built on this draft.
- 2026-12-23: Accepted under the owner's standing approval, after a second
  review against the tree and the open issues. Its verdict stands: no
  claim record, graph, verbs or strength labels. Slice A goes ahead in
  v0.6.0-dev.94 (#1055 to #1058). **Slice B is held** behind the
  calibration (#1059, blocked by #1058): this acceptance does not license
  a kernel, a key or a receipt field. Settled: the proposed thresholds,
  with a bound on added time; the trial with a model in the loop is not
  part of slice A and stays with #406; the key's name, if built, is
  `controls`.
- 2026-12-23: Changed by the review. `every-member.sh` names each member
  that was not examined, in the kept report and in its last lines, runs
  every member, and writes the report as it goes so that a killed run
  still names what it did not reach; the members file is an `inputs`
  entry. `check-with-controls.sh` is given its work directory under
  `{artifacts}`, since a contained gate can write nowhere else, and names
  each control in its last lines.
