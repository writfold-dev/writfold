# Knowledge cycle: grooming map

Owner request, 30 November 2026: create RFCs/issues for grooming after work.
[Planning epic #259](https://github.com/writfold-dev/writfold/issues/259)
is the entry point. These are drafts, with no release commitment.

## New slices

| Issue | Design | Provisional size | Dependencies / first cut |
|---|---|---|---|
| [#255](https://github.com/writfold-dev/writfold/issues/255) | [Versioned project ontology](../2026-11-30-project-ontology.md) | L | Small authored Package/Contract vocabulary; type/endpoint/property validation |
| [#256](https://github.com/writfold-dev/writfold/issues/256) | [Scoped claims](../2026-11-30-scoped-knowledge-claims.md) | L | #255 vocabulary; exact revision/scope/evidence; shared #139 conflict resolver |
| [#257](https://github.com/writfold-dev/writfold/issues/257) | [Plan premises](../2026-11-30-plan-knowledge-premises.md) | L | #256; direct bindings first; #110 owns obligation amendments |
| [#258](https://github.com/writfold-dev/writfold/issues/258) | [Reference journey and website proposal](../2026-11-30-knowledge-to-improvement-cycle.md) | M after selected prerequisites | Scope the fixture first; exercise slices as they land |

All new issues are unassigned in Later and labelled needs-triage. L/M are
rough implementation sizes under the repository's conventions, not estimates
of elapsed time or commitments to deliver the whole programme.

## Existing owners

| Work | Existing home | Integration decision |
|---|---|---|
| Lesson payload, lifecycle, retrieval and exact use/outcome | [#108](https://github.com/writfold-dev/writfold/issues/108), [draft RFC](https://github.com/writfold-dev/writfold/blob/docs/long-running-work-rfcs/docs/rfcs/2026-11-24-reflection-reuse.md), PR #114 | Reuse one payload; shared claim primitives must not introduce another lesson store |
| Replanning and amendments | [#110](https://github.com/writfold-dev/writfold/issues/110) | A new premise binding cannot drop required work |
| Task-aware context | [#138](https://github.com/writfold-dev/writfold/issues/138), PR #142 | Exact selection reasons and semantic paths; retrieval does not satisfy a premise |
| Conflicts and replacements | [#139](https://github.com/writfold-dev/writfold/issues/139), [draft RFC](https://github.com/writfold-dev/writfold/blob/docs/witan-review-2026-11-25/docs/rfcs/2026-11-25-witan-knowledge-conflicts.md) | One scoped resolver; notices survive body cuts |
| Source-bound code producers | [#140](https://github.com/writfold-dev/writfold/issues/140) | Optional candidate intake; authored first slice does not wait for it |
| Semantic search | [#27](https://github.com/writfold-dev/writfold/issues/27) | Separate exploration; no backend/runtime decision made here |
| Website | [#113](https://github.com/writfold-dev/writfold/issues/113) | Update generator and exercised examples in the website repository; no publication here |
| Product acceptance | [#48](https://github.com/writfold-dev/writfold/issues/48) | Owner's ordinary adoption |

## Decisions to make during grooming

1. Choose package identity or a service investigation as the first daily task.
   The included package story is synthetic and cannot be cited as a verified
   incident diagnosis.
2. Agree the minimum entity/relation definitions; avoid modeling every kind
   before a question needs it.
3. Choose the claim payload and explicit scope predicates with #108/#139.
4. Choose an authoritative premise inventory and an explicit empty policy.
5. Select direct bindings versus support-chain invalidation for the first
   release; conservative invalidation is acceptable, hidden gaps are not.
6. Put only selected slices into a release milestone. Leave the rest draft.
7. Keep website current/planned claims aligned with exercised release output.

## Preserve the parked work

[#112's owner disposition](https://github.com/writfold-dev/writfold/issues/112#issuecomment-7249831344)
closed the evaluation programme as not planned on 29 November and explicitly
paused #141. The earlier #108 draft still refers to #112 as future evaluation;
that reference is historical, not renewed authorization.

Do not reopen #112, start #141, launch paid trials or build a telemetry system
through this intake. Minimal explicit use/outcome records belong to #108.
The proposed fixture checks record semantics and exposes unexercised parts;
it cannot establish causal improvement or benchmark performance.

## Architectural decisions carried forward

- Git text is authoritative; SQLite remains a rebuildable projection.
- Domain identity, evidence provenance and operational definition IDs are
  reused, not recreated in an ontology-specific control plane.
- Claim lifecycle, applicability, source freshness and support remain distinct.
- Knowledge can inform a plan; policy decides admission.
- Historical uses retain exact revisions after correction or supersession.
- External extraction proposes; structural conformance does not accept truth.
- Procedure improvements are separately reviewed edits to skill/plan/gate
  definitions; accepted advice cannot authorize them.
- Calculus laws and Lean proofs precede new decision wiring. IO, extraction
  and factual truth are outside those proof claims.

## Review basis

Read on 30 November 2026:
- Product main: 611cc1b4c8ac4e524dfb4e6158d75a710b59e179.
- Website main: ca9bd6ff56a0ff053ff3a297a74c6ce2a5dc57c9; the homepage source
  already has the continuity hero and Remember / Verify / Improve.
- AGENTS.md, CONTRIBUTING.md, RFC process/template, KB layout/feedback/
  research guides, index schema and impact reader.
- Existing #108/#110/#113/#138/#139/#140 and draft RFC ownership; #112's
  explicit closed/not-planned disposition.

The user specifically requested later grooming. That overrides the general
default-acceptance process for this set: do not relabel these drafts accepted
or implement every item simply because the documents exist.
