---
rfc: "2026-11-30-project-ontology"
title: "Versioned project ontology over Git records"
status: draft
implementation: not-started
authors:
  - tknawara
  - codex
created: 2026-11-30
updated: 2026-11-30
issue: "https://github.com/writfold-dev/writfold/issues/255"
milestone: "Later"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Versioned project ontology over Git records

## Proof obligations

Proposed boundary: a small ontology module in writfold-core. A declaration
closure contains exact definition revisions; validation receives resolved
entity types, relation endpoints and an accounted input universe. It returns
Conforms, Violates with witnesses, or Unknown with a remainder.

Before wiring, state the operation's laws in proofs/Calculus with doc comments,
link the Aeneas-translated kernel in proofs/laws.toml, and regenerate laws.md.
Names below are proposed obligations, not existing theorems.

- ontology_same_inputs_same_result: the same declaration closure, record
  snapshot and explicit limits give the same judgment and diagnostics.
- ontology_complete_conformance: Conforms requires all applicable declared
  constraints to be judged and no unresolved input or work remainder.
- ontology_violation_has_witness: Violates identifies the constraint revision,
  entity or edge, and observed mismatch; a missing input alone is not a
  witnessed violation.
- ontology_unknown_never_admits: Unknown cannot meet a configured ontology
  conformance gate.
- ontology_identity_is_explicit: lexical similarity, an alias collision or a
  relation path cannot establish entity identity.
- ontology_projection_preserves_origin: index derivation cannot upgrade a
  mention or candidate relation to a reviewed assertion.
- ontology_order_independent: file enumeration order does not choose between
  conflicting declarations or identity mappings.

Mutants: ignore a missing declaration; accept an incompatible endpoint type;
choose the first alias collision; promote a mention; hide the work remainder;
reuse a conformance result after its declaration closure changes.

Tested and unproved: TOML/JSON readers, snapshot capture, index projection,
canonicalization, rendering, Git/file IO and agreement between parsed facts
and kernel inputs. Conformance does not prove the domain model describes the
world correctly.

Referent: one entity/edge revision under one exact ontology closure and KB
snapshot, resolved by stable IDs and existing asset identity rules.
Universe: every declaration, import and record/edge within the declared
validation scope; list unsupported, unreadable and unvisited inputs.
Site: lint reports; an explicitly configured gate may require conformance.
Passive reads do not invoke models, producers or arbitrary validators.

## Summary

Make a small project ontology explicit in Git while retaining Markdown/JSON
records and the derived SQLite index. Definitions describe entity kinds,
properties, relation meaning and structural constraints. Start with the
vocabulary needed by one package-identity example.

Expose existing runs, steps, gates, skills and tools through their canonical
identities and pinned definitions. Do not create a second set of operational
definitions inside the ontology.

## Motivation

The reviewed main snapshot, 611cc1b4c8ac4e524dfb4e6158d75a710b59e179, already
has assets, relationships, aliases, provenance and bounded graph reads.
The index stores relation names; the impact reader follows edges according
to origin/status. That is a useful graph foundation, but it does not supply
a project-authored contract for the meaning and allowed endpoints of each
relation.

The owner's 30 November discussion asks for knowledge that informs plans
and improves later work. A new graph backend would not itself establish
these semantics. See the [grooming map](2026-11-30-knowledge-cycle/grooming.md).

## Behaviour

Proposed declaration location: .writfold/ontology/. The first slice defines
namespaced entity/relation IDs, descriptions, allowed endpoint kinds and
required properties. A bundled vocabulary represents existing Writfold
concepts; project definitions extend it without redefining operational
gate or plan behavior.

A proposed declaration, not a supported format today:

<!-- planned -->
~~~toml
schema = "writfold-ontology/1"
id = "build:implements"
kind = "relation"
description = "A package implements a declared contract."
from = ["build:Package"]
to = ["build:Contract"]
~~~

An explicit validation request reports the declaration and record locations
for a type mismatch. An unavailable import reports Unknown and its missing
ID. Unknown declarations can remain readable as raw documents but cannot
satisfy a conformance requirement. Ordinary KB reading remains available
without an ontology.

Extend the existing lint/index/check surfaces after grooming their exact
flags and JSON envelope. Proposed result vocabulary: conforms, violates,
unknown, with subject/ontology pins and coverage. Follow the existing
command-specific exit conventions; finalize and document the exact mapping
before implementation. Conformance never assigns accepted/verified state
to a record.

## Design

1. Resolve a declaration closure at a KB snapshot. Imports are local tracked
   definitions at exact revisions; no automatic network fetch. Reject cycles,
   duplicate IDs and incompatible redefinitions with locations.
2. Resolve stable entities through existing asset/repository identity.
   Names and aliases aid lookup. Cross-system identity requires a reviewed,
   scoped mapping; ambiguous mappings remain explicit.
3. Validate the declared input universe. A required field missing from a
   completely read record is a witnessed constraint violation; an unreadable
   record or unknown target identity is unresolved.
4. Materialize the result and semantic edges in SQLite. The index remains a
   projection, with schema/extractor/ontology closure fingerprints. Rebuild
   equality is equality of canonical semantic rows, not database file bytes.
5. Bind cached judgments to all their inputs. A definition change invalidates
   affected judgments; conservative wider invalidation is acceptable initially.

Keep containment, dependency, evidence, contradiction, replacement and identity
relations distinct. Graph reachability alone establishes none of implication,
causation, transitivity or authorization. The first slice introduces no generic
inference engine. Later rule-derived claims must retain rule and premise
revisions and define invalidation under the claims RFC.

The core vocabulary can refer to Asset, Claim, Evidence, Decision, Task,
Step, Outcome and Lesson without requiring eight new record formats.
The first domain extension needs only Package and Contract. Optional code
producers remain #140; their imported assertions do not gain authority from
passing structural validation.

Reuse the current KB write and index-publication protocols. If declaration
installation becomes an atomic multi-file operation, extend KbWrite and its
crash/restart tests before introducing that operation. Ordinary Git editing
and explicit validation need no new background service.

## Compatibility and reversibility

This is a proposal for an optional format. It does not change existing citation
tokens or rewrite user records. An unsupported declaration is diagnosed, never
interpreted as successful evidence. A KB without it continues to work.

Writfold is pre-alpha (#105/#107); grooming may choose a simpler representation,
but that does not authorize deleting history or silently reinterpreting data.
Removing the feature leaves the tracked declarations reviewable and the
existing record readers usable. A different index backend must implement the
same projection contract.

## Alternatives

- Keep relation names and conventions only: least work, but meaning and
  constraints continue to be reconstructed by every agent.
- Adopt a full RDF/OWL stack immediately: offers interoperability and existing
  reasoning tools, but adds a language/runtime commitment before one daily
  question requires it. SHACL's explicit graph constraints are useful prior
  art; import/export may be a later adapter.
- Restore Omnigraph: does not determine entity identity, relation meaning or
  evidence policy. Revisit only for a demonstrated query/scale need.
- Model the entire organization now: increases maintenance before usefulness
  has been shown. Add concepts from exercised questions.

## Evidence and tests

Extend existing record linting and index rebuild-oracle fixtures. Cover valid
and invalid endpoint kinds, unresolved identity, colliding aliases/imports,
changed declarations, unsupported versions and bounded validation. Check
text/JSON agreement and unchanged ordinary reads without ontology files.

Implementation needs the relevant proofs, unit and quality gates. This draft
adds no kernel and makes no proof or performance claim.

## Rollout

All proposed work is in Later, pending owner grooming:
1. Agree the minimum vocabulary on the synthetic reference journey.
2. Prove validation/identity admission and add explicit diagnostics.
3. Add the index projection and rebuild/refresh parity.
4. Expose the selected semantic paths to #138 and the plan-premise RFC.

No step requires embeddings, a server, automatic extraction or a general
reasoner.

## Unresolved questions

- Owner: is Package/Contract the right first domain, or should daily adoption
  start with a service investigation?
- Should the small bundled vocabulary be compiled in or shipped as pinned
  text with the binary? Either must expose its exact revision.
- Which structural constraints beyond required fields and endpoint kinds
  earn inclusion in the first slice?
- Final lint/check command and JSON/exit mapping.

## Decision log

- 2026-11-30: Drafted at the owner's request for RFCs/issues to groom after
  work. This request keeps the design draft/not-started despite the usual
  default-acceptance process. No implementation or publication is authorized
  by this planning document.
