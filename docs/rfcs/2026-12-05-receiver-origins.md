---
rfc: "2026-12-05-receiver-origins"
title: "Law P at the receiver: whose inputs decided a handoff?"
status: accepted
implementation: in-progress
authors:
  - tknawara
created: 2026-12-05
updated: 2026-12-14
issue: "https://github.com/writfold-dev/writfold/issues/376"
milestone: "v0.6.0-dev.74"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Law P at the receiver: whose inputs decided a handoff?

Keep [the strict handoff check](2026-11-21-strict-handoff-check.md) and
add a second answer. `handoff=accepted` says every required gate has a
current mechanical pass. `received=yes` additionally requires that the
receiver, not the candidate or an unverified caller, supplied the basis
for that judgment. Choose [#376](https://github.com/writfold-dev/writfold/issues/376)'s
option (a): one local `writfold kb handoff receive` call. A call cannot
certify the workflow that chose to make it.

## Why the proofs missed it

A pull request can change the [example workflow](../guide/recipes/receiver/handoff-status.yml)
that judges it and report success under the same name. Even perfect
checks of the policy and receipts would not detect a workflow that
omitted the check entirely. [#372](https://github.com/writfold-dev/writfold/issues/372)
corrected the guide. The specification still lacks an input.

- `handoff.strict` and `handoff.checked` already implement law U over the
  required gates. `defined`, `approved` and `standing` are supplied to
  them. `approved` on an item compares definition digests; it does not
  establish who chose the definition, the policy revision or the run.
- In `crates/writfold-kb/src/handoff/mod.rs`, `check` resolves the caller's
  revisions and reads the selected run. The [hook](../guide/recipes/receiver/pre-receive)
  and the workflow separately decide how to select, run and judge the
  gates. The five hook pushes vary the required set, definitions and
  evidence but not the procedure ([sites V1–V5](../writfold/decision-sites.md#the-receiver-5)).
- Neither the issuer of an evidence reference (law P) nor the reporter of
  a guard event (law S) identifies who supplied a verdict's inputs. Keep
  both meanings; introduce an origin for each input at this site.

## Proof obligations

### Calculus first

In `proofs/Calculus/Received.lean`, import `Calculus.Account`. Give each
of `required`, `definitions`, `procedure` and `evidence` one `Origin`.
`Origins.all` lists those four fields in that order, never a filtered
list. The candidate commit itself is the **subject**, not a fifth input
that must be approved.

| Origin | From this receiver's point of view | `Origin.account` |
|---|---|---|
| `approved` | taken from policy the receiver approved before this candidate | `(.judged, .yes)` |
| `own` | produced by the receiver in this judgment | `(.judged, .yes)` |
| `candidate` | controlled by the party being judged | `(.judged, .no)` |
| `given` | supplied on someone's word, without establishing its source | `(.remainder, .unknown)` |

```lean
def received (o : Origins) (verdict : Tri) : Tri :=
  Tri.and (universal false (o.all.map Origin.account)) verdict
```

The second argument is the existing strict verdict (`Accepted` → `yes`,
`Refused` → `no`); prove the law for all three words. A failure wins over
a doubt. In particular `given` cannot soften a refusal to `unknown`.

State and prove with doc comments:

| Theorem | Obligation |
|---|---|
| `received_yes_iff` | `yes` iff the gates say `yes` and **each of the four fields** is `approved` or `own` |
| `candidate_input_never_received` | any candidate field forces `no`, whatever the other fields and verdict |
| `given_input_never_received` | any given field rules out `yes`; with a passing verdict and no candidate field the answer is `unknown` |
| `received_only_withholds` | `received = yes` implies the gates said `yes` |
| `own_inputs_keep_verdict` | with only approved or own inputs the answer equals the gates' word |
| `refusal_stands` | a `no` verdict always gives `no` |
| `pre_receive_keeps_verdict` | `(approved, approved, own, own)` preserves the verdict |
| `forge_as_written_refused` | even granting `(approved, approved, candidate, own)`, the answer is `no` |
| `check_alone_never_received` | four `given` fields can never yield `yes` |

State the field conditions independently of `Origins.all`, or prove its
four projections separately: dropping `procedure` must break a theorem,
not weaken its hypothesis. Core mutants in `laws/core_mutants.py`: omit
`procedure` (`forge_as_written_refused`), treat `given` as approved
(`check_alone_never_received`), downgrade `candidate` to doubt
(`candidate_input_never_received`), ignore the verdict (`refusal_stands`),
or turn a given-only doubt into a refusal (`given_input_never_received`'s
exact doubt case).

### Kernel, links and mutants

Extract a new top-level `writfold_core::receiver` in
`crates/writfold-core/src/receiver.rs`. Use `guard::Fact` with `Met`,
`Unmet`, `Unknown` corresponding to `yes`, `no`, `unknown`.

| Kernel | Proof in `proofs/Writfold/Receiver.lean` | Link in `proofs/Writfold/Conform/Receiver.lean` |
|---|---|---|
| `origin_fact(origin: Origin) -> Fact` | `origin_fact_spec`: the word of the account above | `origin_fact_implements` → `Calculus.Origin.account` (second projection) |
| `both_facts(a: Fact, b: Fact) -> Fact` | `both_facts_spec`: unmet first, then unknown, else met | `both_facts_implements` → `Calculus.Tri.and` |
| `received(origins: Origins, verdict: Fact) -> Fact` | `received_spec`: conjoin all four facts and the verdict | `received_implements` → `Calculus.received` |

Prove totality for each, `originOf_onto` for the four constructors and
`received_candidate_refused`, `received_given_untold` (never met) and
`received_own_keeps` for the translated kernel. Register the word and
links in `laws/laws.toml`; reuse the existing `factTri`. Kernel mutants
in `proofs/mutants.py`: `given-met` and `candidate-unknown` break
`origin_fact_spec`; `doubt-before-refusal` breaks `both_facts_spec`;
`skip-evidence`, `skip-procedure` and `skip-verdict` break `received_spec`.

### Tested boundary and claims register

These are conditional proofs, **not** proofs of Git, process isolation,
branch protection or a workflow's identity. Test the binding from each
site to the tuple, the actual reads and writes, invocation, parsing,
rendering and exits. First put these rows in the
[claims register](../guide/assurance.md#claims-register), with the four
inputs as universe and every `given` field named in the origins note:

| Site and referent | Required | Definitions | Procedure | Evidence | Posture |
|---|---|---|---|---|---|
| `handoff check`: candidate and policy resolved to commits in the subject repo; named or current run | given | given | given | given | reports strict verdict, never certifies receipt |
| Local `receive`: candidate judged against the old tip of the receiver-selected protected ref; fresh private run | approved | approved | own | own | only `yes` succeeds |
| Installed pre-receive hook: protected update's old and new OIDs; receiver owns hook and KB | approved | approved | own | own | any failure holds the update |
| Current `pull_request` example: base and proposed head; even granting honest base reads and fresh evidence | approved | approved | **candidate** | own | `no` under the law; advisory in practice |

The last row is a counterexample, **not** a claim that the job actually
made those reads or printed `no`. A rewritten job could control all four
fields. A raw caller-supplied base SHA is `given`, not independently
approved. For either local verb, when policy and candidate resolve to the
same commit, treat **both** policy inputs as `candidate`, even under two
different names. This forces `received=no`; it does not rewrite a strict
verdict. Failure to read a required input is an error or an incomplete
strict check, not evidence that its origin was good.

## Behaviour

```sh
writfold kb handoff receive --protected refs/heads/main --old OLD --candidate NEW
writfold kb handoff check --policy BASE --candidate NEW --run RUN
```

Show candidate OID, policy ref or revision and resolved OID, required IDs,
run ID, what ran, the existing gate rows, and the origins. For passing
checks, example excerpts in the order above:

```text
# note: origins: required=approved definitions=approved procedure=own evidence=own
# note: this call ran the required gates; the launcher and private KB are the receiver's responsibility
# … handoff=accepted received=yes

# note: origins: required=given definitions=given procedure=given evidence=given
# note: handoff check judges the supplied policy and run; nothing was run
# … handoff=accepted received=unknown
```

On a shared OID say `received=no: policy is the candidate; required and
definitions are candidate-controlled`. On strict refusal keep its cause
and say `handoff=refused received=no`, including for `check`. In JSON
add trailer `received` (`yes`, `no`, `unknown`) and `origins`, an object
with the four named strings. Keep `handoff`, the strict rows and counts.

- `check` stays read-only. Preserve its exits even when `received` is not
  `yes`: 0 for clean strict acceptance, 2 for a flagged answer, existing
  refusal and error exits otherwise. No opt-in flag can turn a caller's
  assertion into approval.
- `receive` returns 0 only on a clean `received=yes`, 2 for a judged `no`
  or `unknown`, 3 for a typed refusal before gate judgment (e.g. no
  protected tip or policy equal to candidate), 1 for usage or operational
  error. No success trailer on an abort.

## Design: the local call and its launcher

1. The receiver installs the hook and chooses the repository, protected
   full ref, binary, project and receiver-only KB, outside the push. The
   hook ignores other refs, refuses creation and deletion of the protected
   ref, and calls `receive` once per protected update with the full old
   and new commit OIDs. `--old` checks the independently read protected
   tip for consistency; it is not authority to choose the policy. A missing or
   changed tip is not a fallback to `HEAD` or to the candidate.
2. Resolve and pin both commits once from local Git, including quarantined
   objects. If they coincide, `receive` refuses **before** executing any
   gate, naming the candidate-controlled policy. Prepare a disposable
   detached candidate checkout without writing the receiving repo's refs.
   **Replace**, do not merge, `.writfold/` with the policy tree. Neither a
   candidate-only file nor a symlink may supply policy. Use
   `handoff::policy::read` at the old tip, not a shell parser. Bind the
   definition directory to the approved copy: the reader loads TOML from
   Git but resolves declared [inputs](2026-12-04-gate-inputs.md) beside
   the definition on disk. Refuse if that inventory cannot be bound.
3. Open a new run in the receiver KB. Pass its ID explicitly through gate
   execution and judgment; never select a previous or concurrent current
   run. Run the required gates under the approved definitions. No candidate
   plan, statements, receipts or fallback definitions. Keep the approved
   inputs fixed across gates and compare receipt scope against the pinned
   **candidate commit**, not a digest chosen from the overlaid work tree.
   An absent result, changed definition, scope mismatch or unread evidence
   cannot pass. A waiver, checklist or attestation is not a mechanical pass.
4. Apply `handoff::checked`, then `receiver::received`. Render once and
   discard the checkout. Use existing run and receipt writes (`KbWrite`);
   the KB retains the ordinary run, even if interrupted. No new durable
   transaction or ref update by Writfold: a crash gives no acceptance,
   Git owns the update, and a retry starts another run. Fault-test a stop
   between gates and before the final answer.

The binary can establish what **this call** did. It cannot know whether a
candidate chose the launcher, passed another ref or substituted a result.
`own` requires the receiver to keep candidate code away from the KB,
approved procedure, credentials and result channel. A fresh directory
alone does not isolate a process running as the same user. A deployment
that cannot provide these conditions cannot claim receiver enforcement.
Gates may execute candidate code and read undeclared inputs. An approved
`argv` that delegates the check to a candidate-editable script is not an
independent checker. This law neither proves checker quality nor
authenticates another worker's receipts
([#170](https://github.com/writfold-dev/writfold/issues/170)).

### Application boundary

Under [#415](https://github.com/writfold-dev/writfold/issues/415), the
existing CLI moves from `crates/writfold` to `apps/writfold`. Keep this
local verb there, sharing `crates/writfold-kb` for handoff and gate IO,
`crates/writfold-runtime` for Git, and the single core and formalization
under `crates/writfold-core`, `proofs/` and `laws/`. No network client,
lazy fetch, forge SDK, server or second judgment implementation. The
launcher supplies local objects; any networked forge integration belongs
outside the KB application and its dependency graph. No new application
is required by this decision.

## Planning #373: the hosted-forge exercise

Leave [the example](../guide/receiver.md) advisory. After #376,
[#373](https://github.com/writfold-dev/writfold/issues/373) must first
exercise the wrapper offline, then record a dated, release-specific trial
on a fixture forge repository with administrator approval. Require a
receiver-controlled, base-approved or pinned procedure, isolated untrusted
execution without secrets or persisted credentials, read-only permissions,
and a required result from the expected source **bound to the judged head**.
A trusted trigger alone, including `pull_request_target`, proves neither
safe execution nor that the check applies to that head. Record the actual
four origins and whether merge was prevented, not merely the job name.

For **both recipes** rehearse a pass, a failing candidate emptying the
required set, one weakening a definition, one carrying forged evidence
and a skip, a non-protected target, and a failing candidate editing its
copy of the judging procedure to pass. For the hook verify the installed
hook ran and the ref did not move; for the forge verify which workflow
ran and which commit the required check covered. Retain advisory wording
for any unexercised or bypassable candidate-controlled form. A required
check alone does not prevent direct pushes, admin bypass or grant an
enforcement point to a contributor without administration rights.

## Compatibility, alternatives and rollout

Option (b), two scripts and a law on paper, leaves policy selection and
execution duplicated and the law unlinked. Keep its register rows and
adverse cases **first**, but move local composition into the binary.
Changing `check` to fail on all given inputs would break existing scripts.
The old hook still works; deploy the new binary before the one-call hook,
restore the old hook before downgrade. No new record format or schema.

For v0.6.0-dev.74:

1. Add the register rows and adverse fixtures; distinguish expected from
   observed outcomes. Extend `receiver-rehearsal.sh` and the CLI's
   `receiver_hook.rs` with the procedure case, policy replacement,
   quarantined objects, missing tip, creation and deletion.
2. Add the calculus, extracted kernel, proofs, links and mutants. Regenerate
   `laws.md` and the assurance table. Record passing `scripts/release claims`
   (drift, `lake build`, axiom audit, mutants) **before wiring either verb**.
3. Test all origin combinations and verdicts, then `writfold-kb` handoff
   tests for identical OIDs under aliases, strict refusals, unread inputs,
   fresh-run isolation, text, JSON and exits. Wire the local verbs and
   hook, update V1–V5, the receiver, gates, effects and changes guides,
   and run quality and unit on main. #373's live trial is separate.

## Decision log

- 2026-12-05: accepted under the owner's standing acceptance for #376.
  Option (a), with the recipe accounting and procedure cases from (b).
- 2026-12-13: resumed against `89f67e75`; distinguished the local call
  from the launching site's trust and kept forge networking outside
  `apps/writfold`. No hosted exercise or implementation receipt is claimed.
- 2026-12-13: Added the unwired `receiver` kernel, calculus, links and mutant
  declarations. These sources do not constitute a recorded proof run. The CLI
  and recipes must wait for verification of the integrated tree.
- 2026-12-14: Wired the local verbs after the integrated claims record
  (`10cbbf37`). Require `--old OLD` with `--candidate NEW` as full OIDs
  for `receive`; only `check` takes revision expressions. Bind all required
  repository command gates before opening a run. Recreate the detached
  checkout and restore the same literal policy bytes for each command.
  Missing commands abort without a verdict; an empty but complete set
  remains a strict refusal. Local fixture tests are not release gates or
  evidence of hosted enforcement.
