---
rfc: "2026-11-30-model-policy-extension"
title: "Optional model-evaluated policies through external command gates"
status: draft
implementation: not-started
authors:
  - tknawara
created: 2026-11-30
updated: 2026-11-30
issue: https://github.com/writfold-dev/writfold/issues/261
milestone: Later
supersedes: []
superseded_by: []
blocked_on:
  - "Owner grooming: first policy and extension ownership"
  - "#236 and #238 before blocking examples use unknown_exit"
---

# RFC: Optional model-evaluated policies through external command gates

## Summary

Let people author small, versioned semantic policies and evaluate them with
an optional external model runner. Connect selected results to existing
observed command gates and retained evidence. The extension owns model
dependencies and its authoring format; Writfold stays a static, model-free
CLI with Git records authoritative and SQLite derived.

The owner asked for planning intake on 30 November 2026 and will groom it
later today. That request overrides default acceptance: these proposals
are not permission to implement, train models or run comparative trials.
See [the tracker](https://github.com/writfold-dev/writfold/issues/261) and
[qualification RFC](2026-11-30-model-policy-qualification.md).

## Motivation

Some obligations are exact: a named skill revision was loaded, tests ran,
a receipt matches these bytes. Use deterministic checks for those. Others
ask about meaning: whether a release claim is supported by supplied
evidence, or whether a design note conflicts with two written constraints.
Today those can be reviewed by a person or an agent; a small specialist
model might make a useful, inexpensive additional check.

"System 1" is an informal label here, not a Writfold model category or an
assurance claim. A classifier, typed decision model or short-output LLM
can implement the same contract. Putting policies in a system prompt
conditions inference; it does not compile a policy into a proved rule,
train the weights or make the result deterministic.

## Behaviour

The first user-visible operation belongs to an external extension, with
a provisional executable name:

```text
writfold-model-policy check --policy model-policies/release-claims/policy.toml --out /tmp/release-check
```

It reads an explicit bundle and exact evidence files, evaluates once and
writes bounded request/result reports. It returns 0 for an accepted
semantic judgment, 1 for an evaluated violation and 2 for an abstention
or unusable evaluation. The report distinguishes these reasons.

A proposed repository-gate recipe follows. It is **not runnable on the
inspected v0.6.0-dev.36 release**: the executable is proposed, and
[unknown_exit #238](https://github.com/writfold-dev/writfold/issues/238)
depends on [kernel #236](https://github.com/writfold-dev/writfold/issues/236).
Do not publish it as built until those prerequisites ship.

```toml
schema = "writfold-gate/1"
id = "release-claims"
version = 1
class = "observed"
description = "Model judgment of release claims against the supplied evidence"
argv = ["writfold-model-policy", "check", "--policy", "model-policies/release-claims/policy.toml", "--out", "{artifacts}"]
workdir = "."
timeout_seconds = 60
unknown_exit = [2, 126, 127]
scope = ["docs/release.md", "evidence/release/**", "model-policies/release-claims/**", "tools/model-policy/**"]
retain = ["request.json", "result.json"]
accept = ["satisfied"]
```

The extension refuses inputs outside its declared, snapshotted closure.
The shown paths are one example, not universal defaults. Installation
must check that the gate scope covers every effective bundle/input file;
hashes recorded only inside a report do not extend Writfold's scope.

A gate reports unless a plan or guard names it. Start with advisory
inspection and no added obligation or enforcing rule. Later, a team may
explicitly require this gate for a narrow semantic question. Its pass
does not meet a different build, test, approval or research obligation.
With the shown accept list, a waiver is not a satisfied result.

| Evaluation | Extension exit | Gate outcome after #238 |
|---|---|---|
| Valid result meeting the authored decision rule | 0 | pass |
| Valid result finding a policy violation | 1 | fail |
| Abstention, conflicting evidence, missing required context | 2 | unknown |
| Invalid output, identity mismatch, missing model, internal failure | 2 | unknown |
| Wrapper cannot execute/find the checker | 126 or 127 | unknown |
| Writfold timeout, signal, launch failure or moving subject | no usable ending | unknown |

The wrapper reserves 1 for an evaluated violation. An unexpected runtime
failure must not accidentally exit 1 and masquerade as a negative answer.
Missing required retained evidence cannot produce pass.

No new Writfold verb or key, default inference, automatic gate
installation or changed behavior for a setup without the extension is
proposed. The existing gate reader does not parse semantic report content.

## Proof obligations

**Kernel boundary.** No new Writfold admission logic is proposed for the
first recipe. Reuse `writfold_core::gate` for outcome, subject/definition
binding and retained evidence; `policy::met` for accepted standings; the
existing plan and guard kernels for named obligations. The external
runner's semantic decision and deterministic threshold mapping are
tested, unproved checker behavior, exactly as an external linter's result
is outside Writfold's proof.

The pending signatures and proofs belong to #236/#238, not this RFC:

- `gate::answered(ending, unknown_exit) -> bool`.
- `gate::outcome(ending, subject_moved, answered) -> Outcome`.
- `gate::outcome_kept(..., answered, kept) -> Outcome`.

**Theorems to reuse and preserve.**

| Obligation | Existing or prerequisite theorem/law |
|---|---|
| No pass for an unanswered exit or moving subject | #236: `outcome_pass_iff`, `listed_exit_unknown`, `outcome_only_withholds` |
| Required retained evidence cannot be omitted to obtain pass | `kept_missing_never_pass`, `kept_never_promotes` |
| Policy can narrow accepted standings, never manufacture one | `policy_met_implements`; `Calculus.met_narrows` |
| An unresolved matched guard requirement cannot allow a call | `decide_implements`; `Calculus.unknown_never_passes` |
| Context completeness accounts for the declared remainder | `packet_complete_implements`; `Calculus.whole_counts` when packet inputs are used |

The authoritative links are in [proofs/laws.toml](../../proofs/laws.toml),
the [laws page](../writfold/laws.md), and
[unresolved-answer RFC](2026-11-29-unresolved-is-not-no.md).
Do not claim packet proofs cover a custom extension context collector.

Reuse the prerequisite mutants `outcome-ignores-answered`,
`kept-ignores-answered` and the retained-evidence checks. Integration
failure fixtures must also catch a changed policy outside scope,
unknown mapped to zero, a mismatched request digest, and an observed
result presented as mechanical. These fixtures test the external
adapter; they do not turn its semantic judgment into a Lean theorem.

If grooming introduces a new built-in decision, this RFC must first
name its pure `writfold-core` signature, calculus operation, link theorem,
adversarial mutants and claim-register row. Prove that slice before IO
wiring. Do not smuggle native admission logic into report parsing.

**Tested and unproved:** model inference, prompts, thresholds,
calibration, context collection, file hashing, runtime/artifact identity
checks, codecs, subprocess behavior and report rendering. Neither a
hash nor JSON validity proves that evidence supports a conclusion.

| Word | Referent and resolver | Universe and remainder | Site and posture |
|---|---|---|---|
| Semantic judgment | One rubric applied to the ordered bytes in the request | Explicit source manifest; omissions and overflow recorded | External checker; abstain on required missing/ambiguous inputs |
| pass / satisfied | The named command gate about its bound subject and definition | Existing gate scope plus declared retained files | Existing gate/plan/guard sites; unknown does not meet an owed gate |
| complete context | All entries of the declared input inventory were supplied | Selected, omitted, unreadable and truncated entries counted | Extension collector; no claim about all repository knowledge |
| replayed result | One retained evaluation attempt | Exact report and bindings | Offline reader; no new semantic or repeatability claim |

Add an exercised recipe's scope/trust limitation to the
[claims register](../guide/assurance.md#claims-register) when it ships.

## Design

### A portable policy bundle

Use an extension-owned directory, provisionally
`model-policies/<id>/`, containing:

- Manifest: ID/version, task family, allowed labels, authored outcome
  mapping, limits and required evidence.
- Rubric/prompt: exact policy text, examples and input-role boundaries.
- Provider lock: model, adapter, runtime, tokenizer/template,
  preprocessing, quantization and inference configuration.
- Context declaration: explicit input inventory or pinned producer
  output, source identities/revisions and ordering.
- Optional calibration artifact: task, data revision, threshold policy,
  qualification report and validity assumptions.

These are **not new built-in TOML keys** or a second Writfold
authorization language. Decide the manifest schema and package ownership
in grooming. Community bundles are reviewed code/configuration; loading
one never grants permission to execute its commands or fetch its models.

Begin with authored prompts and stock checkpoints. Fine-tuning or
distillation, if later useful, changes the producer identity and requires
new qualification. Do not build a training platform in this first slice.

### Request and result

The effective request digest covers canonical request bytes: ordered
evidence and options, rubric/schema, subject identity and item binding
where present, required/omitted context, provider lock and decision rule.
Attempt ID and timestamp are separate from the effective request
identity. Two identical requests are still separate evaluation attempts.

The result records:

- Request digest and attempt identity; requested and actual/reported
  producer identities are separate.
- Raw label/score output where available, score semantics, normalized
  outcome and bounded reason codes.
- Evidence spans into supplied inputs, plus validation of span identity.
  A fabricated or unsupported quote is not a grounded reference.
- Execution/abstention reason, omissions, resource measurements and
  runtime configuration. A finite numeric score is not automatically a
  calibrated probability.
- Optional short explanation, marked model-produced. No chain of thought
  or explanation is required to authorize the result.

Invalid labels, schema versions, digests, scores or required evidence
produce unknown. Label order and preprocessing are behavior inputs.
Provider capabilities are explicit: a fixed-label classifier cannot
silently accept a free-form policy it never interprets.

### Gates, provenance and staleness

Use the existing
[retained evidence](2026-11-24-retained-gate-evidence.md) mechanism,
including its current size limits (up to eight files, 1 MiB each,
4 MiB total). Keep model weights and large datasets out of run evidence.
The bounded request must retain the effective evidence bytes or refer to
exact available Git blobs; unavailable required bytes mean unknown.

The scope includes all policy and context inputs, the provider lock and
any tracked adapter implementation. A changed prompt, source, label
mapping, threshold, calibration or lock makes earlier evidence stale
under the ordinary scope/definition rules. Retaining a file alone is
not a declaration that its source participates in staleness.

Each explicit run verifies installed artifacts against the lock.
A later status read judges recorded bytes and the declared lock; it
does not inspect a live service or promise that another machine will
reproduce inference. A runtime removed after evaluation does not erase
the historical evaluation. Updating the declared runtime/model changes
the lock and therefore its current binding.

Propose `observed` for model evaluation and document that this includes
statistical semantic judgment. Even deterministic inference can be
wrong. A separate mechanical checker may validate a receipt's shape,
but its pass says only that shape/bindings validate. It must not be
advertised as proving the semantic conclusion.

Do not restore the removed assessed/derived gate abstraction
([#54](https://github.com/writfold-dev/writfold/issues/54),
[#153](https://github.com/writfold-dev/writfold/issues/153)).
Reuse [provenance work](2026-11-29-evidence-provenance.md) for later
checklist/report recipes. Its issuer `Check` is not synonymous with
mechanical or true: an observed command can also issue a check. Bind to
the specific gate/profile and preserve visible class/meaning.

### Execution, replay and trust

Inference happens only through an explicitly run external checker.
Status, resume, lint and ordinary retained-evidence inspection do not
download weights or invoke a model. Existing `gate verify` explicitly
re-executes a checker; document that it may disagree or consume resources
and must not be described as receipt replay.

The first slice has no model-result cache. A future cache must bind all
effective inputs and expose reuse; it cannot copy a gate receipt into a
different run/subject. Never retry until pass. Record bounded execution
retries and keep evaluation attempts distinguishable.

Use a one-shot process with owned timeout/resource limits. No resident
service, hooks that perform hidden inference, scheduler or automatic
hosted fallback is required. A later explicitly configured remote
provider declares data egress and what identity it can actually verify.

Treat supplied documents/code as data, with explicit boundaries and
injection fixtures. Those mitigations do not guarantee injection
resistance. Minimize retained text; redact secrets before constructing
and hashing the effective request. Never commit credentials, private
reference material or raw service tokens.

An arbitrary command or a worker able to rewrite policy/evidence can
lie. A digest does not authenticate an issuer. This proposal uses the
existing recorded/guarded trust tiers; it creates no stronger receiver
boundary or authority over a non-cooperating harness.

The first recipe introduces no new Writfold write protocol: the checker
writes into the existing artifact directory and Writfold publishes
retained evidence with its receipt. A partial/oversized report is unusable.
A future cross-process publication or cache protocol needs its own
crash/race analysis and TLA+ model before adoption.

## Compatibility and reversibility

Writfold is pre-alpha. Prefer a small explicit contract over legacy
readers or migration shims. Pin the minimum Writfold release supporting
`unknown_exit`; older binaries reject that definition. Do not silently
fall back to treating exit 2 as a policy violation.

Without the extension, existing core behavior is unchanged. Removing a
required evaluator leaves its gate unresolved; it does not remove the
obligation. Removing the policy itself is an explicit reviewed policy
change. Historical reports keep their original identities.

## Alternatives

- **Only deterministic checks and human/agent review:** retain this for
  exact obligations and high-consequence judgments. It is the baseline
  against which the extension must earn its cost.
- **A provider SDK in the core:** rejected; couples the static CLI,
  releases and users to inference dependencies.
- **A hosted-only provider or Cloudflare-specific contract:** rejected;
  local operation and provider choice are part of the user's request.
- **A new plugin marketplace, gate class or policy interpreter:** defer;
  an external command and existing receipts are enough to investigate.
- **Fine-tune a model for every prose policy:** defer until stock models
  and prompt-based bundles expose a measured need and usable labels.

## Evidence and tests

No model evaluation or performance result is claimed by this RFC.
Use a deterministic fixture provider for protocol tests, including
malformed output, missing context, overflow, conflicting sources,
artifact mismatch, timeout, moved input and absent retained report.

Test the ordinary sequence: evaluate -> retain -> inspect -> edit
policy/source -> stale -> re-evaluate. Prove a semantic pass cannot meet
another failing required gate through existing admission kernels.
Differentiate receipt replay from repeated inference. Selected real
models need the separate qualification plan before blocking use.

For implementation, complete the repo's quality/unit gates and any
changed proof gate. This planning PR changes documentation only and
runs RFC/document checks, not product gates or model trials.

## Rollout

All slices are provisionally in Later:

| Order | Issue | Size | Deliverable |
|---|---|---|---|
| 1 | [#262](https://github.com/writfold-dev/writfold/issues/262) | M | Portable policy bundle and contract |
| 2 | [#265](https://github.com/writfold-dev/writfold/issues/265) | M | One-policy qualification plan and candidate choice |
| 3 | [#263](https://github.com/writfold-dev/writfold/issues/263) | M | Fixture provider, then one selected local adapter |
| 4 | [#264](https://github.com/writfold-dev/writfold/issues/264) | L | Scope/binding audit and gate integration after #236/#238 |
| 5 | [#266](https://github.com/writfold-dev/writfold/issues/266) | M | Synthetic recipes and community authoring guide |

The fixture provider can precede real-model selection. An actual blocking
policy is a separate explicit adoption after qualification. Do not make
the broader knowledge-cycle proposal #259 a prerequisite for direct-file
examples, or reopen the parked evaluation programme #112/#141.

## Unresolved questions

- **Owner grooming:** first ordinary policy, tolerated false acceptance
  and abstention, and whether it should ever block.
- **Owner grooming:** extension package/repository ownership; the
  executable and directory names here are provisional.
- Confirm observed-gate wording and the minimum scope-coverage check.
- Choose one initial adapter after reviewing current artifacts,
  capabilities, license and local hardware.

## Decision log

- 2026-11-30: Owner requested RFCs/issues for later grooming. Inspected
  main at `2f3f3f5c63746eb1c354c6b9f122a261d3124d40`.
  Reused command/retained-evidence semantics; identified #236/#238 as
  pending prerequisites. No implementation, trial or publication claim.
