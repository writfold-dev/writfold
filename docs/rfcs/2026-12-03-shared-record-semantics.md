---
rfc: "2026-12-03-shared-record-semantics"
title: "One typed record interpretation: extend the semantic core beyond individual decisions"
status: accepted
implementation: not-started
authors:
  - chatgpt
created: 2026-12-03
updated: 2026-12-03
issue: "https://github.com/writfold-dev/writfold/issues/345"
milestone: "v0.6.0-dev.66"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One typed record interpretation

## Summary

Keep the native structural TOML source and derived standards profile selected on 2 December. The real language is the Lean calculus; TOML is an authoring representation. Continue the semantic-core report's recommendations after #340, #343 and #341 shipped. A verified decision over facts is not a proof that a reader assembled the right facts. Prefer a measured, incremental common interpretation of the same captured records to another syntax debate or a new graph runtime.

## Proof obligations (before wiring)

Reuse Calculus.Instance, Where, Ontology, Entity and existing R/U/V/T/P laws. First inventory existing definitions and kernels; proposed names below are obligations, not promises of new APIs. Only new or changed pure decisions belong in writfold-core; no new law if an existing one suffices.

| Operation | Proposed theorem / obligation | Mutant |
|---|---|---|
| Resolve record and relationship ends | Positive referent has unique correct-sort source witness; exact ID precedence; ambiguity stays unknown | choose first alias; ignore ID precedence |
| Interpret status/presence/fit over one typed record | Instance and Where agree on identical inputs; live links only; counted places included | count closed link; accept invalid empty value; drop counted place |
| Account for record universe | Known absence requires complete relevant universe; read/parse failure cannot turn into empty successful normalization | drop unread/invalid member; mark partial whole |
| Consume the interpreted facts at a site | query, conformance, guard and admission reuse same facts/decisions; positive witness traced to source; no promotion of reported evidence | use stale revision; use wrong subject; alternate SQL predicate |
| Normalize identities | deterministic on equivalent source ordering, with stable revision and source identity | collapse two roots or two instances |

Specify inputs, outputs and the exact Lean statement, Aeneas-extracted kernel, link theorem and failing mutants for each new decision before implementation. Register claims, sorts if needed, and gate proofs before wiring. Totality and fault handling are explicit. Parsers, Git/file IO, SQL retrieval and source-span attachment remain tested/trusted; tests cannot establish universal parser correctness. Referent is a record or definition at one captured snapshot; universe is the relevant declared sources and inventory with explicit remainder; site is the existing query, lint, gate or admission with its existing posture.

## Evidence and problem

At dev.53 the vocabulary checker and query engine disagreed on a closed link, field presence and counted fit. #340 and #343 fixed the particular decisions and alias resolution. The [dev.60 replay](../../fixtures/instance-replay/results/v0.6.0-dev.60.md) used seeds 0..999 (6,940 records): dev.58 differed on 11 KBs; dev.60 on zero. Four planted faults were detected in the branch harness. This is bounded differential testing, not a verified reader, general correctness claim or proof that every caller shares interpretation. The semantic-core audit measured 115,634 lines in writfold-kb at dev.53; decisions can escape the proved kernel in per-verb assembly. #104 is the existing crate-boundary owner.

## Design

1. **Inventory before moving.** For each query atom, relationship count, fit, transition, gate and guard input, map source -> parser -> resolver -> typed facts -> kernel -> diagnostic/receipt. Record existing duplicated decisions, law links, trust boundary, universe/remainder and callers. Measure current module sizes, Tauten findings and dependency directions. Coordinate #104, not a competing crate reorganization.
2. **Pilot a shared semantic input boundary.** A minimal typed snapshot for a record family: source-root and revision-qualified identities, typed records/relationships, resolved/unresolved/ambiguous endpoints, live status and typed field presence, provenance and explicit coverage. Raw bytes/SQL remain at the edge; preserve invalid and unread membership. The input is derived; no new authoritative store, no mandatory companion, no wholesale IR rewrite. Reuse current normal form/typed IDs rather than duplicating them.
3. **One fact, multiple consumers.** Start with the shipped ownership/fit example. The checker, query, count, guard and write admission use the same interpretation at the same snapshot. Decisions about scope, revision and current evidence are not hidden inside SQL. Avoid recomputing expensive facts per row; measure overhead against current baseline, do not optimize away correctness. Gate status still reflects existing subject/site policy.
4. **Extend #341 as a developer assurance lane.** Preserve existing seeds, add independently held-out seeds, minimized counterexamples and generated malformed inputs, partial inventories, alias collisions, invalid values, lifecycle status, multi-root identity and revision drift. Compare named binary outputs with the executable Lean model for applicable fit/link/query results and guard expectations; test incremental vs rebuilt SQLite and equivalent order. Compare meaningful judgments, not incidental output formatting. Plant defects in both sides independently to ensure the harness detects them. Document coverage, runtime and trust boundaries; no new product dependencies. Keep recorded failures.
5. **Roll out only after pilot.** Adopt shared inputs in one consumer pair at a time, prove any new decision before wiring, retain cross-consumer fixtures, assess residual seams. #332 consumes shared identity, source and remainder abstractions but its first read-only slice need not wait for a wholesale refactor.

## Future expressiveness (not implementation scope)

Datalog-inspired named predicates, joins and recursion may be useful once a real user query cannot be expressed by the existing vocabulary. Keep the standards growth rule, including its structural trip-wire. A later research slice must start with named consumer queries, compare composition through existing commands/export, safe finite typed predicates and a Datalog-style surface, state termination/stratification and three-valued incomplete-scope semantics in Lean, and assess proof/diagnostic costs. Never treat missing facts as negated facts by default. No new syntax, arbitrary rule engine or dependency approved here.

## Compatibility and boundaries

Git remains authoritative and SQLite rebuildable. TOML and its normalized identities unchanged. No change to public schema/CLI until specified; preserve current AGENTS.md authority. No duplicate facts, graph server, importer or general inference runtime. Standard exports remain projections, not independent verdict authority.

## Rollout and acceptance

- #345 inventory and pilot; split further slices only after measured evidence.
- #104 owns crate boundaries; coordinate the pure/IO split with the pilot.
- #332 owns execution view; #116 checker input currency; #146 actual tool contract checks; #108 reviewed lesson reuse. Do not make all these depend on a single big-bang refactor.
- Acceptance includes proof links and mutants for new decision logic, gate/unit results, source-backed cross-consumer parity, published generated replay with counterexamples, performance/maintenance measurements and explicit residual trust boundary. No release commitment.

## Decision log

- 2026-12-03: owner requested RFCs/issues after dev.60 review. Draft proposal for grooming; no language decision reopened and no implementation accepted by this PR.

- 2026-12-03: accepted for slice 1 by the standing rule (#359 grooming): the decision-site inventory, the kernel signature and exact Lean statements (`interpret_end_unique`, `interpret_agrees`, `interpret_absence_needs_whole`, `interpret_order_free`, one `consume_same_facts` link per wired consumer) are written into this RFC before any decision logic is wired (#345, v0.6.0-dev.66). The pilot (#357, dev.67) is accepted when that amendment lands.