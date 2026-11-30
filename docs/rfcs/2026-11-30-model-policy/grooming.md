# Model policy extension: grooming map

Owner request, 30 November 2026: create issues and RFCs for grooming later
today. Keep the RFCs draft/not-started and all new issues unassigned in
Later until groomed; default acceptance does not apply to this intake.

Start at [epic #261](https://github.com/writfold-dev/writfold/issues/261).

| Draft | Decision |
|---|---|
| [Extension](../2026-11-30-model-policy-extension.md) | Optional external runner, authored bundles, observed gates and exact evidence binding |
| [Qualification](../2026-11-30-model-policy-qualification.md) | One-policy model selection, local feasibility and independent evidence |

## Issues and dependencies

| Issue | Size | First useful result | Dependency |
|---|---|---|---|
| [#262](https://github.com/writfold-dev/writfold/issues/262) | M | Versioned bundle and request/result fixture | Groom extension boundary |
| [#265](https://github.com/writfold-dev/writfold/issues/265) | M | Named policy, baseline and bounded trial proposal | Owner's task/hardware/error tolerance |
| [#263](https://github.com/writfold-dev/writfold/issues/263) | M | Fixture runner, then one local adapter | Contract; real adapter selected through #265 |
| [#264](https://github.com/writfold-dev/writfold/issues/264) | L | Current/unknown/stale outcomes over retained reports | #262, fixture runner, #236/#238 |
| [#266](https://github.com/writfold-dev/writfold/issues/266) | M | Synthetic community authoring recipe | Selected contract and fixture integration |

These are provisional sizes, not release commitments. The qualification
issue proposes a trial; it does not start one. A fixture runner can be
useful before a real model is selected.

## Suggested first slice

Pick a short design-note or release-claim policy over two explicit,
synthetic evidence files. Start with a fixture provider and an advisory
report. Exercise pass, violation, abstention, wrong subject, moved policy,
missing report and overflow. This tests the contract without model
downloads or claims about accuracy.

Then choose one small local candidate for the actual task: GLiNER for
label classification, a pinned Strands Qwen or compact Laya checkpoint
for an expressible decision task, or NLI for claim/source screening.
Check each adapter's actual rubric support. Kev and H2O-Lightning are
alternatives; neither a brand nor a smaller parameter count qualifies it.

## Reuse instead of duplicate

- #121 retained gate evidence: artifacts are opaque to the gate reader.
- #236/#238 unresolved-answer proofs and unknown_exit: pending
  prerequisites, not shipped behavior in v0.6.0-dev.36.
- #231–#233 provenance and report bindings, only for recipes using them.
  Check issuer does not imply mechanical or semantically true.
- #138/#139 context composition and conflict/remainder visibility; #259
  knowledge-cycle plans when later extending beyond direct evidence.
- Existing plan/guard obligations: a semantic pass cannot waive another
  gate. Do not reintroduce assessed/derived gate machinery removed in
  #54 and rejected during #153's grooming.
- #112 closed not planned and #141 parked: preserve those decisions.
  This set starts no comparative continuity evaluation.

## Decisions to make

1. First policy and its oracle; advisory use first.
2. Extension package/repository ownership and naming.
3. Exact input-scope closure and visible observed-gate semantics.
4. One model/runtime and a model-free baseline, with licenses checked.
5. Error tolerance, evidence needed for blocking, resource budget.
6. The next independent slice; leave the rest in Later.

## Claims to keep separate

- Typed answer versus correct answer.
- Repeatable inference versus correct judgment.
- Replay of a recorded verdict versus another inference.
- Current evidence binding versus semantic truth.
- Model-file size versus actual RAM/VRAM.
- A command check's issuer versus a deterministic mechanical result.
- A complete declared input inventory versus all relevant knowledge.

No core implementation, model runtime, training, evaluation or public
website claim ships with this planning set.
