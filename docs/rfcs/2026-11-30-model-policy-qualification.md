---
rfc: "2026-11-30-model-policy-qualification"
title: "Qualifying lightweight local evaluators for one authored policy"
status: draft
implementation: not-started
authors:
  - tknawara
created: 2026-11-30
updated: 2026-11-30
issue: https://github.com/writfold-dev/writfold/issues/265
milestone: Later
supersedes: []
superseded_by: []
blocked_on:
  - "Owner grooming: first policy, hardware, error tolerance and execution scope"
  - "Portable contract and explicit capability mapping in #262"
---

# RFC: Qualifying lightweight local evaluators for one authored policy

## Summary

Define how to choose a local evaluator for a specific policy rather than
selecting a model from its size, branding or JSON reliability. Prepare a
dated inventory, a small protected task set and an honest result format.
The initial decision is which experiment would be useful, not a default
model or permission to make a model gate blocking.

This accompanies the
[extension RFC](2026-11-30-model-policy-extension.md) and
[issue #265](https://github.com/writfold-dev/writfold/issues/265).
The owner requested issues/RFCs for later grooming. No benchmark,
download, training, cloud call or measured improvement is part of this
planning delivery.

## Motivation

The user's goals are local execution, inexpensive narrowly scoped
decisions and community-authored policies. These requirements admit
several different architectures: encoder classifiers, NLI models, typed
decision heads and small instruction models. Their capabilities differ.
A model with dynamic labels may still be poor at applying a long rubric;
a model trained for entailment is not a general policy interpreter.

Three properties need separate evidence:

| Property | What a check can establish | What it cannot establish |
|---|---|---|
| Structural validity | The answer conforms to the declared schema/labels | That the label is correct |
| Repeatability | Repeated requests under named conditions agree | Correctness, or equality on a different runtime |
| Semantic accuracy | Performance against independent labels on a scoped task set | A universal proof or future out-of-distribution reliability |

A model can produce the same wrong answer every time. Greedy decoding,
temperature zero, fixed seeds and typed outputs do not remove all
numerical/batching/runtime differences, and none proves semantic truth.

## Behaviour

A qualification proposal names:

1. One policy and intended use: advisory, review triage or a candidate for
   a later explicitly configured blocking gate.
2. Exact source inventory, candidate artifacts/runtimes and a baseline.
3. Dataset/split definitions, independent labeling procedure, intended
   error tolerance, abstention rule and resource budget.
4. A report template and the decision it may support.

No proposed CLI command or configuration silently starts evaluation.
First use synthetic fixtures to test the contract. A separately groomed
real trial would produce a versioned report under the extension's
evaluation assets, not claim that a Writfold gate receipt is an accuracy
certificate. Large datasets and weights remain external pinned artifacts.

## Proof obligations

None for this planning slice: it changes no Writfold decision logic.
Statistical accuracy, confidence calibration and inference repeatability
are empirical properties, not Lean proof obligations.

The [extension RFC](2026-11-30-model-policy-extension.md#proof-obligations)
defines the formal boundary when an evaluation result is consumed.
If a later native qualification check changes a met/allowed/refused
decision, specify and prove its pure kernel and calculus link before
wiring. A deterministic check that a report has fields or meets an
authored numeric threshold does not prove the report's labels are true.

**Referent:** one policy, labeled population and pinned producer.
**Universe:** every predeclared test item and attempted evaluation,
including abstentions, errors and exclusions.
**Remainder:** missing labels, untested languages/domains/hardware,
failed runs and excluded examples are printed with counts and reasons.
**Site:** an offline report and owner adoption decision; no report
automatically registers a gate, edits a policy or upgrades evidence class.

## Design

### Candidate inventory

Inventory reviewed for this proposal on 30 November 2026. These are
**candidates, not Writfold benchmarks, supported adapters or selected
defaults**. Read the exact checkpoint's license and runtime requirements
again when pinning it; "open weights" does not mean the training data,
complete recipe and every dependency are open under the same terms.

| Candidate and primary card | Published scale | Potential role | Limitation to investigate |
|---|---|---|---|
| [GLiNER2.5-Decide](https://huggingface.co/fastino/GLiNER2.5-Decide) | About 340M; Apache-2.0 card | CPU-first label/intent decisions | Dynamic labels do not establish comprehension of an arbitrary long policy; document actual rubric support |
| [Laya compact English](https://huggingface.co/convaiinnovations/laya), [multilingual](https://huggingface.co/convaiinnovations/laya-multilingual), [typed decisions](https://huggingface.co/convaiinnovations/laya-typed-decisions) | Compact checkpoints about 322M/421M; Apache-2.0 cards | Typed choices on CPU or GPU | Pin the compact checkpoint and its own context/runtime limits; do not inherit newer Laya 0.5 LLM-engine claims |
| [Strands Decider Qwen v1](https://huggingface.co/StrandsAgents/strands-decider-2B-qwen3.5-v1-2610) | About 1.9B; Apache-2.0 card | Natural-language decision/policy candidate | Evaluate the pinned v1 specifically; later Gemma E2B branding is not 2B total parameters or 2B memory use |
| [Kev 0.8B](https://huggingface.co/jaredpalmer/kev-0.8b) | About 0.8B; Apache-2.0 card | Small constrained-choice comparison | Its card explicitly cautions against tool-call routing; weak held-out rule composition matters for policies |
| [H2O-Lightning 4B](https://huggingface.co/h2oai/h2o-lightning-4b) | 4B class; Apache-2.0 card | Larger capability comparison | [Official GGUF](https://huggingface.co/h2oai/h2o-lightning-4b-gguf) weights include about 2.71 GB Q4 and 4.48 GB Q8; these are not peak runtime RAM, and engine differences matter |
| [DeBERTa-small NLI](https://huggingface.co/cross-encoder/nli-deberta-v3-small) | Small encoder; Apache-2.0 card | Narrow claim/source entailment or contradiction baseline | Not a general policy engine; technical/code claims and domain shift need independent labels |
| [Cloudflare Clef](https://blog.cloudflare.com/clef-decision-models/) / [CLM 8B](https://huggingface.co/Contrastive-LM/CLM-v0.1-8B) | Clef 9B/27B; CLM 8B backbone | Optional larger decision/ranking comparison | Tiny heads do not remove backbone memory; not the first CPU-only option |

Suggested initial comparison, subject to grooming: a mechanical/heuristic
baseline, GLiNER for a label task, Strands Qwen for a prose-rule task,
and NLI only for a claim/source task. H2O-Lightning can be a larger
comparison if the smaller candidates fail and the hardware budget
allows it. Do not require all models or all tasks to proceed together.
Laya and Kev are useful alternatives to inspect, not mandatory adapters.

Jev/hosted APIs are not required. Cloudflare is background inspiration,
not the extension's contract or provider restriction. Exact model-card
examples should be verified in an isolated environment before promising
a local install recipe.

### Pick a task that an oracle can judge

Start with one ordinary workflow, such as a short release claim against
an exact small set of evidence, or a design note against two constraints.
Specify what counts as satisfied, violated and genuinely indeterminate.

Keep receipt/hash checks mechanical. Do not use a model to infer whether
a command ran when a command receipt can answer it. Do not turn the
first experiment into autonomous tool authorization, destructive-action
approval or a general claim that all repository knowledge was reviewed.

A baseline can be a deterministic rule where one exists, a simple
classifier or ordinary human review. A stronger model is optional and
is not automatically ground truth.

### Labels, splits and provenance

- Use synthetic examples for contract/failure fixtures, and separately
  selected representative examples for accuracy. Mark their origin.
- Label independently of the tested evaluator. Resolve disagreement
  explicitly or retain indeterminate labels; do not force uncertain
  examples into binary truth.
- Split by document, task/policy family or source lineage to avoid
  near-duplicate leakage. Keep a protected hold-out apart from prompt,
  threshold and fine-tuning development.
- Pin rubric, labels, evidence revision, split manifest and any
  calibration/training data. Redact private data before constructing
  the effective input; the public recipe uses synthetic material.
- Record every attempted item, execution failure, abstention and
  exclusion with its reason. Do not keep only the best retry.

User-authored policy changes require re-evaluation of applicability and
performance. Training on one set of policies is not a reason to claim
transfer to all future prose rules.

### Metrics and adoption

Report all denominators and a confusion matrix. For blocking use the
main concern is accepting a violation; also report rejection of compliant
inputs, abstention/coverage and unresolved/failed execution. Use
uncertainty intervals appropriate to the metric and sample design.
A small set with no observed false acceptance does not establish a
production zero-error rate.

A self-reported confidence sentence is not a calibrated probability.
For providers exposing usable scores, calibrate on development data and
test the frozen rule on held-out data. Record score type, label space,
threshold and calibration revision; never compare raw scores across
providers as if they share a scale. A provider without scores can still
be tested on label errors and explicit abstention behavior.

Predeclare the tolerated error, evidence needed for that tolerance and
review path. If the sample cannot support a blocking claim, say so and
keep the policy advisory. No universal numeric threshold is selected in
this RFC. Unknown does not become satisfied just to improve coverage.

### Perturbations and repeatability

The planned case matrix includes:

- Negation, exception clauses, paraphrase and irrelevant text.
- Reordered labels/options and changed label names.
- Near-boundary examples, insufficient context and contradictory sources.
- Technical identifiers/code snippets and unsupported languages.
- Instructions injected inside quoted evidence or retrieved text.
- Context overflow, truncation, stale source revisions and empty input.
- Same exact request repeated on the same pinned runtime.
- Deliberate changes to hardware, precision/quantization, batching,
  tokenizer, inference engine, thread configuration and model revision.

Separate score drift, label disagreement and byte-for-byte differences.
Record seeds, sampling/decoding settings and deterministic runtime flags
where available; never claim portable equality from temperature zero.

A replay reads one already recorded result and validates its binding.
A repeatability test runs inference again. A re-evaluation uses a changed
policy/model or input. Reports must say which operation occurred.

### Local feasibility

For each real trial, name CPU/GPU, RAM/VRAM, OS, adapter/runtime version,
model and tokenizer artifact hashes, dtype/quantization, context length
and batch/concurrency. Record:

- Install/download size, separately from loaded weight memory.
- Peak process RSS/VRAM with actual input lengths.
- Cold model/process startup and warm p50/p95 latency separately.
- Throughput at declared concurrency and time spent in preprocessing,
  tokenization and output validation where measurable.
- Timeout/error rates and absence/presence of network use.

Do not equate parameter count or a quantized file size with the memory
needed for weights, context/KV cache and runtime overhead. The first
runner is one-shot, so startup cost counts in the actual gate path.
A separately warmed microbenchmark is not that path's latency.

### A retained qualification record

The report template contains policy and producer closure digests,
dataset/split manifest hashes, labeling procedure, hardware/runtime,
all metrics and denominators, failures, perturbation results, limitations
and the advisory/blocking recommendation with its rationale.

No report automatically qualifies a newer checkpoint, different
quantization, changed rubric or longer input distribution. Define
re-qualification triggers. A future cache or fine-tuned model is a new
configuration, not an invisible improvement.

## Compatibility and reversibility

This proposal changes no core formats or defaults. The optional
extension's evaluation assets are Git-versioned text plus pinned external
datasets/artifacts. Removing an experiment loses no core capability and
does not silently remove an already adopted gate obligation.

## Alternatives

- **Choose the smallest popular model:** ignores rubric expressiveness,
  false acceptance and real runtime memory.
- **Choose only from Cloudflare's models:** unnecessarily restricts local
  options and confuses a provider with an interface.
- **Use one public aggregate benchmark score:** useful for candidate
  discovery, insufficient for a particular policy or error tolerance.
- **Train before measuring a baseline:** adds data, licensing and
  maintenance cost before establishing the failure to solve.
- **Restart the continuity benchmark programme:** outside this request.
  [#112](https://github.com/writfold-dev/writfold/issues/112) is closed
  not planned, and #141 remains parked under that decision.

## Evidence and tests

The model table reports source claims, not tests performed for Writfold.
An implementation's fixture provider checks contract behavior, including
malformed output and abstention; it cannot establish a real model's
accuracy. Real trials need a separately groomed bounded execution plan.

Documentation checks validate frontmatter, registry agreement and
references. No weights were downloaded or evaluations run in preparing
this proposal.

## Rollout

1. Groom #265: choose one policy, independent labels, hardware and
   affordable scope; keep unselected candidates as references.
2. Complete #262's capability contract and #263's fixture provider.
3. Accept a bounded execution plan separately, then evaluate one or two
   candidates on the chosen task. Preserve #112/#141's parked status.
4. Publish limitations and retain initial advisory use.
5. Only after sufficient evidence and explicit policy adoption, use
   #264/#266 for a narrow blocking recipe.

## Unresolved questions

- **Owner grooming:** which everyday policy is valuable enough to test?
- **Owner grooming:** CPU-only minimum, acceptable resource/latency budget,
  false-acceptance tolerance and intended review path.
- Who supplies independent labels and reviews disputed cases?
- Which single local adapter and exact checkpoint meet the chosen task's
  capabilities and licensing constraints?

## Decision log

- 2026-11-30: Drafted a provider-neutral candidate inventory and
  qualification method at the owner's request. All model suitability,
  latency, memory-in-use and accuracy remain unmeasured for Writfold.
