---
rfc: "2026-11-30-knowledge-to-improvement-cycle"
title: "An inspectable journey from knowledge to later improvements"
status: draft
implementation: not-started
authors:
  - tknawara
  - codex
created: 2026-11-30
updated: 2026-11-30
issue: "https://github.com/writfold-dev/writfold/issues/258"
milestone: "Later"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: An inspectable journey from knowledge to later improvements

## Proof obligations

The owner-requested amendment adds a composition specification over observable
transitions. The [flow contract](2026-11-30-knowledge-cycle/flow-contract.md)
states proposed laws for exact admission bindings, no evidence promotion,
rechecks at use, preserved history, explicit policy changes, visible exceptions
and projection agreement. These are new proof obligations, not shipped theorems.

Component decisions remain owned by ontology, claim, premise, lesson and conflict
kernels. State the composition laws in Calculus and link the participating
operations before claiming the complete cycle. Do not introduce a generic stored
phase machine; the existing event fold and fact-gathering remain tested boundaries
unless separately proved. Reuse #241's planned passage law without treating it
as implemented.

The fixture must name the implementation/receipt for each claim it makes;
creating a demo is not proof that an unimplemented boundary exists.

Tested and unproved: the future end-to-end fixture, the correspondence of its
displayed output to a pinned binary, references to exact revisions across
clones, and the website's current/planned labeling. A recorded use and a
successful outcome do not establish that the lesson caused the success.

Referent: one named synthetic package-identity scenario and its exact
artifacts, followed by a separately recorded later run.
Universe: the scenario steps/cases listed below, with unexercised parts named.
Site: fixture assertions judge record behavior; ordinary owner adoption under
#48 remains the product acceptance test.


The owner additionally requested Lean coverage for every decision-bearing notion.
Apply the [cross-cutting proof plan](2026-11-30-knowledge-cycle/proof-plan.md):
every new Writfold-owned semantic interpretation, projection/normalization and
admission decision needs a Calculus law and a link to its actual extracted Rust
operation before wiring. Existing proof-backed decisions are reused. The RDF
parser, third-party engine, SQLite and IO are not thereby proved. The
[worked notions](2026-11-30-knowledge-cycle/worked-notions.md) distinguish
structural examples, existing decisions and new proof obligations.

## Summary

Deliver one inspectable knowledge -> plan -> execution -> outcome -> reviewed
improvement -> later-use example. Reuse #108 for lessons, #138 for task
context, #139 for conflicts and #110 for replanning. Connect the new ontology,
claim and premise proposals through that example.

Use it to explain the product journey on the website under existing #113.
No separate lesson subsystem, benchmark programme or publishing workflow is
introduced.

## Motivation and current boundary

At product snapshot 611cc1b4c8ac4e524dfb4e6158d75a710b59e179, Writfold has
assets/relationships, cited records, research scopes, plan/gate receipts,
reflection entries and reviewable proposals. Those pieces do not by
themselves establish that a later task reused an applicable lesson or improved.

Website source ca9bd6ff56a0ff053ff3a297a74c6ce2a5dc57c9 already contains the
continuity hero and Remember / Verify / Improve. Extend that narrative with
the connections and a worked example; do not duplicate its existing sections.

The 29 November disposition on #112 explicitly closes the evaluation programme
as not planned while benchmarks are paused, and says #141 should not start.
This RFC preserves that decision. Synthetic correctness fixtures and ordinary
work records are distinct from comparative trials. No paid model calls,
telemetry programme or performance/causal claims are requested here.

## Behaviour

The proposed complete journey:

~~~mermaid
flowchart TD
    K["Knowledge and evidence"] --> P["Plans and assumptions"]
    P --> E["Execution and checks"]
    E --> O["Recorded outcomes"]
    O --> I["Proposed improvements"]
    I -->|Review and accept| K
    I -->|Revise skills and plans| P
    K -.->|Changed premises require review| P
~~~

A user can inspect why knowledge was selected, what assumption used it, which
check produced an outcome, what improvement was proposed and which revision
a later run used. Any unsupported link remains explicitly unknown.

## Observable flow and standard languages

The [flow contract](2026-11-30-knowledge-cycle/flow-contract.md) specifies each
transition's inputs, admission site, durable result and owner. Existing plan,
loop and invocation formalizations are reused. Research may repeat; a run may
stop blocked or conclude with no lesson. No unconditional progress or semantic
truth theorem is claimed.

The [authoring walkthrough](2026-11-30-knowledge-cycle/authoring.md) supplies
concrete domain definitions, instances and a relationship. The [semantic tools
comparison](2026-11-30-knowledge-cycle/semantic-tools.md) distinguishes standard
vocabularies (SKOS/RDFS/PROV-O/ODRL), validation (SHACL), inference (SWRL) and an
actual checker/evaluator. TOML is retained for configuration, without inventing
an independent semantic language for every concept.

The knowledge-to-plan demonstration must not imply that a SHACL-conforming
assertion is true, that a provenance graph authenticates its author, or that
describing an ODRL duty fulfills it.

## Design: the first reference journey

Use an invented package producer/store, informed by the owner's package-
identity discussion but not presented as a verified Gripsack incident report.
All commands operate on isolated disposable fixtures; no real store cleanup
or destructive recovery is part of the example.

| Step | Record or behavior | Owner |
|---|---|---|
| Model | Package, producer and identity contract, with typed relations | Ontology RFC |
| Capture | Version-scoped claim with exact fixture evidence; a separate interpretation | Claim RFC |
| Discover | Relevant decision/claim/earlier outcome plus selection reasons | #138 |
| Plan | Bind a diagnostic step to the exact applicable claim revision | Premise RFC; #110 for revisions |
| Execute | A controlled check reports an observed result on the fixture subject | Existing gates and evidence |
| Reflect | Propose a narrowly scoped lesson, or explicitly record none | #108 |
| Review | Accept, amend or reject the proposal; policy changes get separate review | Existing proposal flow; #108 |
| Reuse | A fresh clone selects an accepted applicable lesson and retains its revision | #108 and handover readers |
| Observe later work | Keep the later outcome separately, including harm/no benefit/unknown | #108's minimal use/outcome payload |
| Explain | Show this route with exact sources and current/planned boundaries | #113 |

The example's lesson concerns checking producer/identity compatibility under
named conditions. It must never generalize one observed cleanup result into
an unconditional instruction to clear stores.

Case matrix for the future fixture:

| Case | Required result |
|---|---|
| Accepted, matching lesson with usable evidence | May appear as applicable advice with exact revision |
| Proposed lesson or explicit no-lesson outcome | Not promoted to accepted advice |
| Different environment/producer scope | Mismatch, or Unknown if comparison is unresolved |
| Missing supporting bytes | Unknown with a recovery path; never a fresh pass |
| Supporting code changed after plan preparation | Affected premise needs review; original step history remains |
| Accepted advice has a known applicable contradiction | Conflict visible even with one-body budget |
| Lesson corrected after an earlier use | Earlier run retains old revision; later selection explains successor |
| Later attempt is unsuccessful | Outcome retained; no success inferred from reflection/checklist completion |
| Candidate graph extraction passes structural checks | Remains a candidate until explicitly accepted |
| Fresh clone rebuilds the index | Same semantic rows and judgments given the same retained inputs |

These are proposed correctness cases, not a comparative performance experiment.
The fixture may be added in slices and explicitly mark missing capabilities.

## Integration and ownership

Keep one canonical lesson payload/lifecycle under #108 and one conflict resolver
under #139. The claims RFC provides general evidence/scope primitives; adapt
the existing drafts during grooming rather than merging competing formats.

#140 remains the optional source-bound producer track. Its candidate intake
should preserve producer/version/config, source snapshot and coverage, and
use the same identity/proposal/claim boundaries. It is not a prerequisite for
the authored first example.

#138 owns retrieval composition and why-selected explanations. Semantic search
remains #27. No model execution or automatic network fetching is added to
passive reads. A future backend may be a projection of the same Git records.

#141 remains paused under the #112 disposition. Minimal explicit lesson-use
and later-outcome records already proposed in #108 are sufficient for this
example; do not smuggle in retrieval telemetry or restart the rejected
evaluation programme.

Possible procedure changes are proposals against the exact skill/plan/gate
revision, with expected behavior and validation evidence. Their acceptance
is separate from accepting a lesson. Retrieved advice cannot waive obligations
or rewrite policy.

## Website proposal, owned by #113

Suggested copy for grooming:

> Carry knowledge forward into better agent work.
>
> Writfold connects project knowledge, plans, checks and outcomes in Git.
> Agents can recover why decisions were made, see which assumptions need
> rechecking, and propose lessons for future work.
>
> We are building toward a complete cycle: knowledge informs plans,
> execution produces evidence, and reviewed outcomes improve the knowledge
> and procedures used next time.

Retain the existing Remember / Verify / Improve structure and add one small
cycle illustration plus the worked example. A capability map must distinguish:

- Exercised today: sourced KB records, existing graph readers, plans/gates,
  recorded reflections and reviewable proposals, linked to their real examples.
- Proposed: explicit ontology declarations, scoped proposition records,
  knowledge-bound premises and later lesson reuse, until each lands and is
  exercised with the release binary.

Describe determinism as judgments over declared inputs. Describe improvement
as reviewed changes to memory and procedures. Do not imply deterministic
model output, model-weight training, causal improvement, universal harness
enforcement or a proven autonomous learning system.

Implementation belongs in the website repository's source generator and its
documented validation/publication flow. This RFC and #113 do not publish a site.

## Compatibility and reversibility

No format or runtime change is introduced by this RFC alone. Its component
RFCs own their contracts. A partial implementation remains useful and the
demonstration labels omissions. Removing a demo does not remove knowledge.

## Alternatives

- Ship disconnected ontology primitives first: easier to specify independently,
  but harder for the owner to judge their everyday value.
- Build a broad enterprise ontology: more maintenance than the first use needs.
- Add another reflection score or evaluation dashboard: conflicts with the
  parked programme and would not establish useful reuse.
- Rewrite the website around ontology jargon: obscures the continuity benefit.
  Explain the user journey first and the architecture below it.

## Evidence and tests

Future validation runs the reference fixture from a pinned binary and fresh
clone, checking positive and adverse cases above. It retains the exact input/
output artifacts and labels illustrative output. Product components follow
their own proof/unit/quality requirements.

Website implementation uses its rendering/link/mobile/theme/zoom and packaging/
manifest checks. Do not invent a passing receipt or call this draft exercised.
Ordinary adoption continues under #48; no benchmark outcome is claimed.

Primary background:
- [TechWithCorey talk](https://www.youtube.com/watch?v=upVkmKSH2Ds), especially
  6:51-9:34, read via the public transcript on 30 November. It motivates shared
  meaning and action integration, not a measured Writfold benefit.
- [Palantir ontology overview](https://www.palantir.com/docs/foundry/ontology/overview):
  objects/links and operational actions are useful conceptual precedent.
- [W3C SHACL](https://www.w3.org/TR/shacl/): graph validation constraints as
  prior art, not a selected Writfold runtime dependency.
- [Existing feedback flow](../guide/feeding-back.md) and
  [research contracts](../guide/research.md).

## Rollout

All new work is provisionally in Later. Grooming chooses independent slices:
1. Approve the scenario and vocabulary without committing to a general engine.
2. Implement the smallest authored ontology/claim slice and direct premise.
3. Complete the relevant #108/#138/#139 slices and exercise a later fresh run.
4. Add the narrative/example under #113 as each part becomes exercised.

Current website wording can improve independently. Do not block existing
retrieval/lesson work on the entire ontology programme.

## Unresolved questions

- Owner: choose package-identity work or a service investigation as first example.
- Minimum fields of #108's outcome record that existing run evidence cannot
  already express.
- Which component is small enough for the next release; Later is not a release
  commitment.
- Final website headline and placement, keeping the current visual style.

## Decision log

- 2026-11-30: Added the owner's Rust-library review, worked examples across
  Writfold notions and proof-first semantic/refinement requirements. New
  language examples do not claim new product code or Lean proofs are shipped.

- 2026-11-30: Expanded the integration proposal with observable transition
  contracts and composition obligations on the owner's request. Added standard
  language authoring/checker/provenance/policy companions. Provisional #258 size
  becomes L for composition plus fixture; grooming can split them. Draft remains
  not-started and no stored worker-phase machine is reintroduced.

- 2026-11-30: Drafted for the owner's later grooming. Preserves #112's explicit
  closed/not-planned decision and #141's pause. No feature implementation,
  benchmark, paid call, website edit or publication is performed by this RFC.
