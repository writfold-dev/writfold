# Knowledge cycle: grooming map

Owner request, 30 November 2026: create RFCs/issues for grooming after work.
[Planning epic #259](https://github.com/writfold-dev/writfold/issues/259)
is the entry point. These are drafts, with no release commitment.

## Follow-up amendment

The owner asked to amend the set after Frank Coyle's [talk](
https://www.youtube.com/watch?v=438fSpJ-FjE): taxonomy, ontology, graph and
guardrails; user authoring; observable flow contracts; SHACL/SWRL plus PROV-O
and ODRL as reusable semantic languages.

Read these concrete companions:
- [Authoring entities and relationships](authoring.md): standard Turtle example
  with SKOS/RDFS definitions, instances, statement identity and SHACL shapes.
- [Semantic tools and backend choices](semantic-tools.md): the Vale-style
  adapter boundary, PROV-O mapping, ODRL profile decisions, SWRL limits, and
  current Omnigraph relocation RFC/implementation status.
- [Observable transition contracts](flow-contract.md): existing formalization,
  component ownership, composition laws and required positive/adverse traces.

The further owner request adds:
- [Rust stack and qualification](rust-stack.md): oxrdf/oxttl, existing rusqlite,
  focused Rudof shacl, optional SPARQL components and alternatives.
- [Worked Writfold notions](worked-notions.md): definitions, records, gates,
  guardrails and the knowledge cycle, with runnable RDF/SHACL/query examples.
- [Lean proof plan](proof-plan.md): proof-first laws and actual Rust links for
  every new Writfold-owned semantic decision, with an honest trusted boundary.

Preferred first slice: standard vocabularies plus one pinned SHACL checker over
Git records, with SQLite derived. No custom all-TOML ontology interpreter and no
mandatory graph server. PROV-O maps existing evidence; ODRL needs a scoped
execution contract; general rule inference stays a separately selected extension.

## New slices

| Issue | Design | Provisional size | Dependencies / first cut |
|---|---|---|---|
| [#255](https://github.com/writfold-dev/writfold/issues/255) | [Versioned project ontology](../2026-11-30-project-ontology.md) | L | Standard Package/Contract vocabulary; user authoring; bound SHACL checker |
| [#256](https://github.com/writfold-dev/writfold/issues/256) | [Scoped claims](../2026-11-30-scoped-knowledge-claims.md) | L | #255 vocabulary; exact revision/scope/evidence, PROV-O mapping; shared #139 conflict resolver |
| [#257](https://github.com/writfold-dev/writfold/issues/257) | [Plan premises](../2026-11-30-plan-knowledge-premises.md) | L | #256; use-site rechecks and policy-profile decision; #110 owns amendments |
| [#258](https://github.com/writfold-dev/writfold/issues/258) | [Reference journey and website proposal](../2026-11-30-knowledge-to-improvement-cycle.md) | L; split composition and fixture | Specify observable contracts, then exercise selected slices |

The expanded L issues should be split during grooming into dependency/profile
qualification, projection semantics, checker admission, policy lowering and
composition slices; the examples are already available as planning artifacts.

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
2. Agree the standard language/profile, user authoring surface and one checker.
   Choose authoritative RDF roots versus projection of existing records.
3. Choose the claim payload and explicit scope predicates with #108/#139.
4. Choose an authoritative premise inventory and an explicit empty policy.
5. Select direct bindings versus support-chain invalidation for the first
   release; conservative invalidation is acceptable, hidden gaps are not.
6. Put only selected slices into a release milestone. Leave the rest draft.
7. Keep website current/planned claims aligned with exercised release output.
8. Scope PROV-O mappings and any ODRL profile; choose an evaluator/translation
   before promising executable policy. Keep SWRL/richer inference separate.
9. Link composition laws to actual kernels; preserve tested-only fold/IO and
   harness limits, and reuse #241's planned passage law.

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
- Initial product main: 611cc1b4c8ac4e524dfb4e6158d75a710b59e179.
- Follow-up main: df4a4629dbf5cedb1092079b4e2898054cc266e6; calculus, assurance,
  plan/round kernels, grounding, Vale adapter and run-record/passage proposal.
- W3C SKOS/RDFS/Turtle/SHACL/PROV-O/ODRL/SWRL sources; pySHACL and rudof docs;
  Omnigraph main 38ca41a9bbd53ef6a947d149a8ce0664a0337851 and #1233/#1234/#1235/#1451.
- Website main: ca9bd6ff56a0ff053ff3a297a74c6ce2a5dc57c9; the homepage source
  already has the continuity hero and Remember / Verify / Improve.
- AGENTS.md, CONTRIBUTING.md, RFC process/template, KB layout/feedback/
  research guides, index schema and impact reader.
- Existing #108/#110/#113/#138/#139/#140 and draft RFC ownership; #112's
  explicit closed/not-planned disposition.

The user specifically requested later grooming. That overrides the general
default-acceptance process for this set: do not relabel these drafts accepted
or implement every item simply because the documents exist.
