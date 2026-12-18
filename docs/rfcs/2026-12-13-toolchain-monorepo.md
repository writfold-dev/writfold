---
rfc: "2026-12-13-toolchain-monorepo"
title: "One toolchain, separate applications, shared libraries and proofs"
status: accepted
implementation: complete
authors: [Astra]
created: 2026-12-13
updated: 2026-12-13
issue: https://github.com/writfold-dev/writfold/issues/415
milestone: "Crawl tool (crawl/1)"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One toolchain, separate applications, shared libraries and proofs

## Proof obligations and acceptance tests

No product decision, observable command, record, citation, schema or law changes here.
Build layout, Cargo metadata, packaging and contribution policy are tested, not extracted.
Keep `crates/writfold-core`, `proofs/` and `laws/` together: a second caller uses the
same kernel, translated function, assumptions and link theorem. A caller must still
establish its own input facts. A new decision needs its own proof-first RFC, law,
mutants and proof run **before wiring**, even in an optional program.

- Classify every Cargo member and check placement, binary targets and imports.
  Plant a misplaced package, an extra executable, an outward edge and an
  unreviewed transitive dependency of `writfold`.
- Keep app and tool sources in schema coverage, the ignored-test scan, quality
  scope and the test that justifies excluding the proof record from unit scope.
- Select the published product by name, not by the first package in metadata.
  Keep `cargo build --locked -p writfold` independent of any sibling executable.

## Decision

Use one repository, Cargo workspace, lockfile and proof project. Adopt the
[principle behind Alder's rings](https://github.com/alderlinux/alder/blob/156f081/docs/rfcs/2026-12-11-monorepo-and-app-architecture.md):
an app composes libraries, never another app. Keep Writfold's stricter per-crate
allowlist rather than granting all imports into an inner ring. The checked map
lives in [rings.rs](../../tools/writfold-xtask/src/rings.rs); tauten tiers describe assurance, not ownership.

| Ring | Placement and responsibility |
| --- | --- |
| Kernel | `crates/writfold-core`: pure decisions, no dependencies |
| Domain | `crates/writfold-domain`: shared types and text tables |
| Adapters | `crates/writfold-sources`, `crates/writfold-runtime`: parsing and effects respectively |
| Composition | `crates/writfold-kb`: Git-backed KB, rebuildable index and workflows |
| Presentation | `crates/writfold-app`: the KB CLI adapter, not a common dependency (`crates/writfold-tui`, the watch UI, was removed on 18 December 2026, #487) |
| Application | `apps/writfold`: binary and end-to-end tests. Future `apps/crawl` is a sibling, not a verb |
| Development only | `tools/writfold-xtask`, `tools/crawl-conformance`: workspace checks and a standalone test driver, never a product dependency |

Keep application-specific libraries closed to unrelated consumers. Share a narrow
implementation when two callers need the same semantics, not just similar words.
For example, reuse the span normalizer if the agreed byte vectors match; don't
pull in SQLite to obtain a digest or reuse KB expiry for a different time boundary.
Keep process or network effects behind explicit adapters; a test world supplies facts,
not a second implementation of the decision. Leave the previous removals (#54) intact.

## Adding and releasing an application

1. Open a milestone issue and an RFC. List what the user installs, existing kernels
   and assumptions, new theorems and tests, allowed dependencies and failure modes.
2. Add `apps/<name>/Cargo.toml` as an explicit member. Use workspace lints, a tauten
   tier and layer, a thin entry point and a named package build. Classify each new library
   and edge; keep tool-only dependencies out of products. Add a negative graph test.
3. Check the all-features workspace graph and test all consumers. Cargo can unify
   features across packages. Review changes to the `writfold` closure, not merely
   `Cargo.lock`; do not add HTTP/TLS to that closure. Before admitting a network
   adapter also inspect the actual default, offline and release target builds.
   A package-name check is not proof of absence of socket calls.
4. The existing workspace version, `v…` tags, installer and release script serve
   **writfold**. A separately shipped app declares its own version, tag prefix,
   asset, checksum and conformance evidence before publication. Workspace checks
   still cover it. No second release or mandatory installation is introduced here.

Routine pushes to `main` are not qualification events. No local proof run, local
quality/unit receipts or receipt trailers are required to push. Report checks actually
run. Release qualification, proofs before wiring and a user's KB guard policy are
independent of that choice. Never infer a pass from a push.

## Alternatives and migration

One binary would entangle installation and network effects. Separate repositories
would split atomic changes across library, consumers, laws and proofs. Separate
Cargo workspaces would isolate feature resolution but duplicate locks and checks;
revisit if independent dependencies cannot coexist. Move entry points and xtask
without renaming packages. Earlier RFCs, design history and proof-source comments
may name `crates/writfold/` or `crates/writfold-xtask/`; read those paths as
`apps/writfold/` and `tools/writfold-xtask/` respectively. Reversal is a directory
and manifest change, not a KB migration. Pages remains a publication repository.

## Decision log

- 2026-12-13: Owner chose a toolchain monorepo with shared implementation and
  formalization, separate executables and no local proof prerequisite for pushing
  main. Accepted. See [crawler placement](2026-12-10-fetching-outside-the-binary.md).
- 2026-12-13: Owner requested Tauten ring enforcement. Enable TAU-T004 in
  the already pinned 0.9.1. All nine crates declare their layers. The xtask
  also checks that the workspace opt-in and layer assignments agree with
  the map. Tauten permits same-layer edges; the exact imports remain stricter.
