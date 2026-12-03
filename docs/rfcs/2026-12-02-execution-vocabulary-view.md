---
rfc: "2026-12-02-execution-vocabulary-view"
title: "Execution vocabulary: sourced definitions, instances and tool contracts"
status: accepted
implementation: in-progress
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-03
issue: "https://github.com/writfold-dev/writfold/issues/332"
milestone: "v0.6.0-dev.64"
supersedes: []
superseded_by: []
blocked_on:
  - "public query wiring only: an amendment with the exact CLI and JSON normal form of the view"
  - "public query wiring only: stage 9 fixture and normal-form review"
---

# RFC: Execution vocabulary

## Summary

Expose a coherent derived view of Writfold's own tools, skills, profiles,
plans, steps, gates, guard rules, invocations and evidence. Build it from
the existing definitions and records, using their existing resolvers and
judgment kernels. Keep the built-in semantic register and the user domain
vocabulary connected through references, without copying definitions into
new asset records.

#332 owns the read model and its exercised examples. #146 continues to own
tool schemas and declared effects. The current harness binding files
(shipped through #183) remain the binding authority.

## Proof obligations

First define the read model against `Calculus.Entity` and the existing
agent/plan/gate semantics. Proposed pure operations, only where the current
kernels do not already suffice:

- `edge_fact(reference, expected_sort, resolution) -> Fact`: a semantic
  relation is known only when its source and the required reference resolve.
- `scan_edges(account, edge_facts) -> SearchResult`: reuse law U/query
  accounting for existential answers and absence.
- Tool-contract admission, in #146: a small adapter over the chosen
  validator result plus supported-profile, subject and input-binding facts.
  The exact validator/input grammar must be specified before that kernel
  is implemented.

| Proposed theorem | Meaning |
|---|---|
| `execution_edge_has_source` | Every asserted derived edge has a corresponding authored field or recorded event |
| `execution_reference_unique` | A positive resolved edge identifies one target of the expected sort |
| `execution_absence_needs_whole` | Missing/ambiguous/unread roots prevent a definitive no-edge answer |
| `execution_view_preserves_judgment` | Any standing shown for a step/gate equals the existing kernel's standing on the same captured facts |
| `execution_class_not_promoted` | Declaration, reported observation and checked evidence retain their classes |
| `contract_unsupported_never_met` | Unknown keywords or unsupported contract versions cannot pass validation |
| `contract_binding_required` | A validation result for another payload, schema/profile or subject cannot satisfy this contract |
| `contract_change_invalidates` | A semantically relevant contract change invalidates the old applicable binding |

These are proposed obligations. Existing `compose`, `invoke`, `gate`,
`pin`, `query`, `ground` and `resolve` laws should be reused, with
conformance links rather than a second engine. Add a new law only if an
existing law cannot state the decision.

Mutants: invent an edge from a matching name; select one ambiguous
definition; treat an unread root as empty; turn a profile's grant into
observed tool use; ignore a schema digest; accept a validation error;
reuse a receipt for another invocation. Each must fail its named proof or
the IO/wiring test when the decision is in trusted plumbing.

Tested boundaries include file parsing, graph construction, path/span
rendering, SQLite storage, adapter observations and external validator
execution. A JSON Schema engine is not proved by checking its exit code.

**As proved for the first slice (3 December 2026, v0.6.0-dev.64).**
`proofs/Calculus/Execution.lean` states the three obligations the grooming
of #344 put first, as links to the laws that already exist; no kernel is
added, because the view decides nothing the shipped kernels do not:

| Theorem | Law | Caught by |
|---|---|---|
| `execution_edge_has_source`: every asserted edge is the edge of a field it was given | R (sourced) | `edge-from-name`, `unresolved-edge-dropped` |
| `execution_unresolved_kept`: a reference that does not resolve stays an edge | U | `edge-from-name`, `unresolved-edge-dropped` |
| `execution_reference_unique`: a resolved edge names the one definition of its sort and id | R | `ambiguous-picked` |
| `execution_edge_witness`, `execution_whole_none` | U (`search`) | `edge-witness-ignored`, `edge-never-none` |
| `execution_absence_needs_whole`: "no edge" only over a scope with nothing left over | U (`absence_needs_whole`) | `edge-absence-without-whole`, `edge-never-none` |
| `execution_unread_root_never_none`, `execution_unresolved_never_none` | U | `unread-root-judged`, `unresolved-not-counted` |
| `execution_class_not_promoted`: a shown standing stands on its source's class | P (`class_never_promoted`) | `observation-checked`, `grant-observed` |
| `execution_grant_never_observed`, `execution_observation_never_met`, `execution_satisfied_only_checked` | P, S | `grant-observed`, `observation-checked` |

The Rust says "no edge" through the proved `account::whole` and
`account::search`, resolves the agent closure's references through the
facts `agent inspect` reads (`compose::RefFact`), and copies each standing
from `plan::judge`, the judgment `plan status` shows
(`execution_view_preserves_judgment` holds by construction and is tested,
not proved). `execution_reference_unique`'s resolver over the other
definition kinds is tested. The contract theorems stay with #146.

**Referent:** the identified definition or run record asked about.
**Universe:** the declared definition roots and selected run/record set,
with unresolved references and unread files named in a remainder.
**Site:** passive inspection/query. Contract admission occurs only at an
explicit operation that actually receives the checked bytes; unseen calls
remain unobserved.

## Motivation and evidence

The [sort register](../writfold/entities.md) accounts for schema names.
The [agent vocabulary](2026-11-25-agent-vocabulary.md) already composes
profiles, skills and tool names and binds delivery reports to invocations.
The domain vocabulary, however, judges assets/relationships, and its
`find --where` surface does not expose all those execution relationships.

The owner asked for formal, worked coverage of every Writfold notion.
A common sourced view makes that coverage assessable. It does not require
general-purpose new record kinds or a new ontology engine.

## Behaviour

The first slice adds a documented derived normal form and a fixture that
compares it with `agent inspect`, plan status and gate status. Before a
new public command is wired, amend this RFC with its exact CLI and JSON
schema. Do not silently broaden `find --where` from asset queries to all
record types.

Illustrative inspection questions, not new command syntax:

- Which skills require tool `repo.read`, and which profiles grant it?
- Which gate or delivery obligation does this instantiated step owe?
- Which invocation produced the candidate named by that done event?
- Which receipt currently supports this transition, and what subject and
  inputs does it bind?
- Which KB revision did this step record as a premise?
- Which reflection entries exist, and where were they written?

Each answer names its source or says what could not be resolved.

## Design

### Definitions, instances and evidence

| Notion | Existing authority | Relationship the view may assert |
|---|---|---|
| Tool | `.writfold/tools/` | Named capability; later contract references from #146 |
| Skill | `.writfold/skills/` | Requires listed tools; names its plan/instructions |
| Profile | `.writfold/agents/` | Includes ordered skills and grants named tools |
| Plan/template step | `.writfold/plans/` and snapshots | Declares step order and gate/delivery obligations |
| Instantiated step | Run's splice/done/skip events | Belongs to this run and records its actual outcome |
| Gate | Gate definition and receipts | Judges declared subject/inputs; has a computed standing |
| Guard rule | Existing guard definitions | Matches a declared site and requires named facts |
| Invocation/candidate | Invocation and delivery records | Candidate names an invocation and its binding |
| Receipt | Existing gate/delivery/check records | Reports outcome for identified subject and inputs |
| Premise | Done event, later gate receipt | Names the actual recorded record revision |
| Reflection | Checkpoint/run records | Entry exists and cites sources; quality remains unjudged |

Use typed identities that distinguish at least source root, definition
kind, local identifier and revision where relevant. A template step and
a step instantiated twice in two runs must never collide. Reuse existing
IDs and pins as components; no new opaque global ID service is needed.
Source-root identity comes from the declared repository/root, not its
machine-local absolute path, so a clone keeps the same identities.

A node's source is a file and location plus the existing content identity.
A relation carries its source reference and evidence class. Missing
references remain named unresolved edges; they are not silently deleted
from the universe. A tool declaration has no invocation evidence unless
a separate observed/reported event supplies it.

The view is rebuilt from Git/current captured inputs. If SQLite indexes
it, the index must reproduce the same result from a rebuild. Do not create
a parallel authoritative graph or redefine plan/gate standing in SQL.

### Worked scenario

Reuse `fixtures/kb/agent-review/` for a deterministic fake worker:
a reviewer profile includes a claim-checking skill that requires
`repo.read` and `git.diff`; its plan owes a delivery checked by
`invocation.bound`. Trace each declaration, invocation, candidate and
receipt to its source. Run the same example with a missing tool, duplicate
profile, changed skill instructions, wrong-run candidate and stale receipt.

Add the ontology retirement journey's domain asset and premise links to
show how operational and domain knowledge meet. Record a reflection, but
do not infer that the worker followed the skill or improved from it.

### Tool contracts (#146)

The read model can ship without tool contracts. #146 must subsequently
provide an actual consumer of any schema:

1. Select an offline validator/profile on concrete request/response
   examples. JSON Schema is a candidate; dialect and supported keywords
   are explicit, and unsupported constructs refuse.
2. Reference the contract from the tool definition and include its
   semantically relevant bytes, transitive local dependencies and profile
   identity in the closure/binding. Preserve the existing distinction that
   tool IDs are bound while descriptions were historically not.
3. Validate only requests/responses the relevant adapter or explicit
   checking operation actually sees. `agent prepare` can check definition
   availability; it cannot certify future unseen calls.
4. Retain checked payload/schema identities and the result through the
   existing evidence mechanisms. Missing observations remain reported or
   unknown as appropriate.
5. Treat effects as declared categories with finite containment checks
   where useful. A declared `repository.read` effect is not a sandbox,
   and no arbitrary glob-inclusion solver is implied.
6. Reuse existing harness bindings from #183 and checker-input work from
   #116 when needed. No Gripsack or harness-specific hard dependency.

A full contract implementation needs an RFC amendment containing the
selected grammar, exact consuming operation and retention shape. This
proposal does not freeze an untested JSON Schema subset.

## 3 December follow-through (proposed amendment)

Stage 1–8 of the journey shipped in dev.58; stage 9 is a concrete consumer, and #344 schedules the first slice of #332 for dev.64. Keep it a draft until groomed. #345 proposes a shared record-interpretation boundary; reuse identity/referent, source, coverage and evidence class abstractions where they exist, without making this read-only slice wait for a wholesale migration.

**First-slice boundary.** A finite internal/fixture normal form, not a new command or schema commitment: a snapshot identity (root(s), definition/content pins and inventory account); typed nodes (definition, template step, instantiated step, run, invocation, receipt, premise, reflection, domain referent); typed edges (source ID, relation, target reference or unresolved/ambiguous outcome, source witness, evidence class); explicit unresolved/unread remainder and per-scope completeness. Keep definition identity distinct from revision, template vs instance and invocation vs receipt. Use the sort register and existing domain IDs rather than reauthoring built-ins as assets. Any queried standing must reuse the existing judgment on the same facts, not a SQL approximation. If a new public schema is later chosen, register it and amend this RFC with exact CLI/JSON first.

**Acceptance extension.** Stage 9 must trace a real deterministic worker through profile → skill → tool declaration → plan step → gate/delivery → invocation/candidate → receipt and domain-premise revision, then reflection. Include a fixture with a grant and no observed call, a reported call without independent evidence, an observed payload that fails its contract (when #146 ships), a wrong-subject receipt, a stale definition/premise, duplicate/missing target and an incomplete root. Positive edges have a source; negative answers require relevant whole coverage; a grant or report never becomes checked evidence. Compare against existing inspect/status outputs and a rebuilt index. No claim that the fake worker proves real model adherence.

**Scheduling recommendation for grooming.** Keep #332's dev.64 first slice. Make #116's checker-resource completeness/currency and #146's actual observed request/response checks explicit near-term successors (coordinate shared bindings rather than two mechanisms). #108 owns reviewed lesson applicability and use; connect lesson/observation sources without a new automatic-learning claim. Neither the deferred contract validator nor new public query syntax blocks the finite view. All new decisions still need the obligations above and gate evidence before wiring.

## Compatibility and reversibility

Existing definitions and record formats remain the source. A derived view
can be deleted and rebuilt. New schema names or public output shapes must
join the register and JSON guide when they actually ship. Pre-alpha
changes can simplify formats without compatibility scaffolding.

## Alternatives

Keeping concepts only in separate guides preserves current behavior but
does not answer cross-concept questions. Reauthoring built-ins as domain
assets duplicates authority. Introducing a general RDF runtime is
unnecessary for a finite view of relationships the product already reads.
The normalized view can later feed the standards projection or #273's
PROV export without making either a runtime dependency.

## Evidence and tests

Use golden views and semantic comparisons with existing verbs over the
same snapshot; add permutations/rebuilds to test stable identity and
ordering. Exercise positive witnesses, ambiguous targets, absent and
unread roots, stale definitions and wrong subjects. The fake worker remains
a fixture, not evidence about a real model's behavior.

For any new decision kernel run extraction, Lean, axiom audit and mutants
before wiring; run quality/unit for implementation. A rendering-only
portion stays tested with an explicit register exclusion if required.

## Rollout

1. #332 (L, Later): inventory, finite normal form and sourced fixture.
2. #332: exact CLI/schema amendment, proofs for new read decisions, passive
   query wiring and docs.
3. #146 (L, Later): validator/profile experiment, then contract consuming
   path and evidence binding; keep declared effects separate.
4. #286: add the cross-concept scenario to the full journey.
5. #273: reuse these identities if its separately named consumer needs
   provenance export.

## Unresolved questions

Before public query wiring: the smallest CLI extension and stable JSON
normal form. Before tool-contract wiring: dialect/subset, consumer,
validator pin and trust boundary. These are engineering decisions supported
by the fixtures; they do not block the existing native domain vocabulary.

## Decision log

- 2026-12-02: drafted after the owner's ontology review. #332 owns the
  derived execution view; #146 retains schemas/effects, and existing
  harness-binding ownership is preserved. No new inspection command or
  tool-validation capability is claimed by this RFC alone.
- 2026-12-02 (triage): kept as a draft in Later; not accepted, so nothing
  is built on it. Reasons: its public surface is not designed yet (the
  first unresolved question), it is the largest of the four follow-ups, and
  it has no consumer until the journey (#286, v0.6.0-dev.58) closes. It is
  next in line after dev.58; its first slice (the inventory, the normal
  form and the fixture against `agent inspect`) can then be accepted on its
  own. #146 stays behind it. See the
  [standards decision](2026-12-02-ontology-standards-decision.md).
- 2026-12-03: proposed owner-review amendment after dev.60; stage 9 is now the named consumer and dev.64 the scheduled first slice. Added internal model constraints and evidence matrix; no acceptance or public API change.
- 2026-12-03 (#332, dev.64): accepted under the standing acceptance of 21
  November 2026, in the text of the owner's amendment (#348), for the first
  slice only: the theorems above, then the inventory, the finite normal form
  and the fixture. Public query wiring and #146 stay out and keep their
  `blocked_on` lines.
