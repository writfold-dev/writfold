---
rfc: "2026-12-02-vocabulary-assurance-boundary"
title: "Vocabulary assurance: an executable well-formedness checker and explicit trust boundaries"
status: accepted
implementation: not-started
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-02
issue: "https://github.com/writfold-dev/writfold/issues/331"
milestone: "v0.6.0-dev.56"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Vocabulary assurance

## Summary

Connect an executable, pure well-formedness checker over normalized
vocabulary declarations to the existing Lean definition of
`Calculus.Ontology.WF`. Preserve the existing decision kernels and the
current distinction between errors and warnings. Expand tests across the
remaining parser and elaboration boundary, and describe those tests as
tests.

This extends the assurance scope of the
[grammar and well-formedness RFC](2026-12-02-vocabulary-grammar-and-well-formedness.md).
It does not retrospectively claim that the current Rust semantic checker
is proved, or that a proof about normalized inputs verifies file IO.

## Proof obligations

Proposed module: `crates/writfold-core/src/ontology.rs`, or bounded child
modules if the repository's size budget requires them. The implementation
specifies extraction-friendly representations before coding: arrays/slices
and indices for names, explicit bounds, enums for shape and resolution,
and tagged faults. Existing `vocab`, `life` and `invariant` operations
are reused.

Conceptual signature: `check(&NormalizedVocabulary) -> Vec<Fault>`.
A list of unsupported/unread inputs accompanies normalization; it must not
be confused with the empty, successfully read vocabulary. The exact Rust
layout is an implementation detail recorded before extraction.

| Proposed theorem | Statement |
|---|---|
| `wf_check_implements` | The extracted checker's fault set equals `Calculus.Ontology.check` on the represented vocabulary |
| `wf_check_sound` | An empty fault set implies the represented vocabulary satisfies the existing `WF` |
| `wf_check_complete` | A vocabulary satisfying `WF` produces no error faults |
| `wf_fault_witness` | Every reported fault witnesses the specific violated `WF` clause |
| `wf_check_total` | Checking any finite representable input terminates without panic |
| `wf_alpha_invariant` | Consistent bijective renaming/interning of names preserves the well-formedness result |
| `normalization_not_empty_success` | Any unsuccessful required normalization input keeps its result non-successful |

Fault order and source rendering are not part of set equality unless a
user-visible first-error choice depends on that order. If they do, specify
and prove that ordering separately rather than letting a set proof stand
for it. The normalization-result roll-up reuses laws R/U and `Fit`/fact
operations where possible.

Proposed mutants: omit a parent-exists check; stop cycle detection one
node early; ignore a duplicate name; accept an inverted bound; lose an
inherited lifecycle conflict; accept an edge from a final state; ignore a
`needs` edge not in the table; collapse normalization failure into an
empty success. Each is tied to a theorem or boundary test.

**Existing coverage:** lifecycle reachability/invariant kernels and the
`is_a`, `typed`, `counted`, query and transition kernels already have
proof work. This RFC does not rebuild them.

**Referent:** the finite normalized declarations supplied to the checker.
**Universe:** each declaration plus its declared references; unresolved or
unread inputs have a separate remainder. **Site:** vocabulary diagnostics
first. Admission continues to use its existing kernels; changing whether
a diagnostic blocks a write requires a separate explicit amendment.

Register the checker as implementing `Calculus.Ontology.check` and its
`WF` laws. Add the required sorts/word coverage only for actual new product
schemas or verdict words. Translation drift, Lean build, axiom audit and
the named mutants must pass before wiring the checker.

## Motivation and current evidence

At `7a0305ecc2ca`, the [assurance guide](../guide/assurance.md)
states that 28 small vocabularies compare Rust semantic checking with Lean.
The existing [Lean model](../../proofs/Calculus/Ontology.lean)
has soundness/completeness statements. The relation between that larger
checker and the shipped Rust semantic passes is tested parity.

This is a useful boundary, not evidence of a known admission bug. The
reason to strengthen it is the owner's formalisation goal and the planned
growth of the language. A pure checker can remove duplicated semantic
decisions while leaving spans and messages in the IO/application layer.

## Behaviour

For existing inputs, preserve diagnostic codes and severity. Keep parser
errors, cross-file semantic errors, invariant findings and advisory
warnings distinguishable. No new public CLI or record schema is needed
for the first slice.

A conflicting inherited field range is currently a warning under #320.
Do not convert it into a `WF` error merely to simplify this proof.
Likewise, checking a vocabulary's well-formedness is separate from judging
whether particular records conform to it.

## Design

| Stage | Authority / assurance after this work |
|---|---|
| File discovery and reading | Tested IO; enumerate unread inputs |
| TOML bytes to spanned syntax | Tested against the documented subset and a reference parser |
| Schema decoding and name interning | Tested; source identity and failed resolution retained |
| Pure well-formedness decision | Extracted Rust with refinement to the Lean checker |
| Record fit and transition judgment | Existing proved kernels |
| Diagnostic rendering and CLI wiring | Golden, property and bypass tests |
| SQLite persistence and refresh | Existing protocol tests/models and rebuild comparison |

First inventory every clause of `WF` and its Rust counterpart. Distinguish
clauses guaranteed by a file layout from clauses decided dynamically.
Duplicate-name examples that cannot occur through current file naming
still belong in the pure model and its tests; do not pretend a file-level
test exercised them.

Return semantic fault tags plus declaration/field indices. Attach path,
line and suggested fixes after the kernel returns. Keep warnings in their
own pass unless a later RFC adds them to the formal well-formedness
predicate.

Do not introduce a second independently maintained production vocabulary
model. Reuse or factor the existing normalized declarations and specify
their decoding into the Lean model. A generated JSON normal form is useful
for comparison but remains derived.

## Compatibility and reversibility

This is initially an internal substitution with the same externally
visible error decisions. A shadow comparison can run in tests before
switching the production semantic pass. Differences become minimal
fixtures and are resolved against the written semantics; neither
implementation automatically defines correctness.

The owner permits pre-alpha format changes, but none is required here.
A rollback restores the old diagnostic implementation without changing
the source vocabulary or historical receipts.

## Alternatives

Keeping the 28 fixtures alone is cheaper but leaves the whole-checker
refinement unproved. Proving the parser, filesystem, SQLite and all
rendering would expand far beyond this bounded decision and is not
required. Replacing the checker with an external standards engine would
create a different trust boundary and would still require the input and
scope accounting described here.

## Evidence and tests

- Generate small valid and invalid vocabularies with bounded state/kind
  counts, then shrink disagreements to stable fixtures.
- Compare the pure Rust checker and executable Lean checker on the same
  normalized cases; test concrete TOML round trips separately.
- Cover namespace collisions, bad parent chains, unknown references,
  field type/bounds/enums, lifecycle conflicts, table edges and
  `needs` references. Include incomplete declaration inventories.
- Compare accepted TOML-subset documents with a pinned conforming parser.
  Legitimate TOML outside the subset must retain an intentional diagnostic;
  accepting more syntax is not required.
- Feed malformed/truncated files and IO failures through the actual CLI.
  Verify they cannot turn into a successful empty vocabulary.
- Bypass a required call in a test mutant and require the relevant
  integration test to fail.
- Regenerate the grammar corpus, law register and assurance page as
  applicable. Run the repository quality/unit gates and
  `scripts/release claims` for product kernel changes.

These tests do not replace the refinement theorem, and that theorem does
not replace the tests of construction and wiring.

## Rollout

Milestone v0.6.0-dev.56, in two issues, law first:

1. #331 (L): inventory the clauses of `WF` against the Rust passes, then
   the pure representation and checker in `writfold-core`, its theorems and
   mutants, and one claims run. Nothing is wired.
2. #336 (M), only after that claims run is on `main`: compare old and new
   diagnostics, wire the proved checker, add the generated parity cases and
   the TOML subset comparison, and update the assurance guide. No file
   under `crates/writfold-core/` or `proofs/` changes.
3. The same normalized cases feed the fixture of #329 where its structural
   profile overlaps. Neither project depends on a new parser language.

## Unresolved questions

Before wiring: the finite representation best supported by the current
Charon/Aeneas pins, and any fault-order requirement exposed by current
diagnostics. Settle these with extraction and parity evidence; they do
not require an owner to choose a new syntax.

## Decision log

- 2026-12-02: drafted at the owner's request. Scope is the existing
  well-formedness decisions and their refinement, with parser/IO testing
  kept explicit. No new proof or generated test run is claimed by this
  drafting change.
- 2026-12-02 (triage): accepted under the standing acceptance of 21
  November 2026, unchanged in design. It is independent of the
  [standards decision](2026-12-02-ontology-standards-decision.md) and is
  the counterpart of keeping a language of our own: its well-formedness
  check becomes a proved kernel. Split into #331 (kernel and proofs) and
  #336 (wiring and tests) and scheduled as v0.6.0-dev.55. The two
  unresolved questions are the implementer's and are recorded as built.
