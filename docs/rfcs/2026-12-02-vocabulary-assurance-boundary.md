---
rfc: "2026-12-02-vocabulary-assurance-boundary"
title: "Vocabulary assurance: an executable well-formedness checker and explicit trust boundaries"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-03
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

## As built (#331, #336, v0.6.0-dev.56)

### The inventory of `WF`

Every clause of `Calculus.Ontology.WF`, the Rust that decided it before
this work, and where its diagnostic is said now. *Reader*: a per-file
check in `decl.rs`, `decl_field.rs` or `decl_life.rs` that refuses the
file, so the declaration never reaches the checker; a file layout or the
TOML subset may make the clause impossible to break at all.

| Clause (`Fault`) | Decided before | Decided now | Diagnostic |
|---|---|---|---|
| `names_unique` (`kindTwice`, `relationTwice`, `lifecycleTwice`) | the layout: one file per qualified name | the checker; the layout still prevents it | `value.twice` at the file (never seen through files) |
| `parents_declared` (`parentUndeclared`) | `sema_kind::parent_ref` | the checker | `ref.undefined` or `ref.ambiguous` at `is_a` |
| `chains_whole` (`chainBroken`) | `sema_kind::looped` | the checker; said as the loop | `ref.cycle` once per loop, in the file of its first name; a chain that ends at an undeclared parent is said as that parent |
| `lives_declared` (`kindLifeUndeclared`, `relationLifeUndeclared`) | `sema::lifecycle_ref` | the checker | `ref.undefined` or `ref.ambiguous` at `lifecycle` |
| `ends_declared`: not empty (`endEmpty`), once (`endTwice`) | reader (`decl::words`) | reader, and the checker | `key.range`, `value.twice` |
| `ends_declared`: declared (`endUndeclared`) | `sema::relation` | the checker | `ref.undefined` or `ref.ambiguous` at the end |
| `fields_sound`: keys distinct (`keyTwice`) | the TOML subset (a table twice) | reader, and the checker | `key.twice` |
| `fields_sound`: bounds in order (`boundsInverted`) | `sema_kind::own` | the checker | `value.conflict` at `minimum` |
| `fields_sound`: enum not empty, no word twice (`enumEmpty`, `enumTwice`) | reader (`decl_field::allowed`) | reader, and the checker | `key.range`, `value.twice` |
| `one_lifecycle` (`lifeConflict`) | `sema_kind::lifecycle_conflict`, nearest named parent only | the checker, every kind in the chain | `value.conflict` at `lifecycle`, once per kind |
| `lives_sound`: states (`statesEmpty`, `stateTwice`), edges (`edgeUndeclared`, `edgeSelf`, `edgeFromFinal`, `edgeTwice`), finals (`finalUndeclared`, `finalTwice`) | reader (`decl_life`) | reader, and the checker | `key.range`, `value.twice`, `ref.undefined`, `value.form`, `value.conflict` |
| `lives_sound`: a `[needs]` key is an edge (`needsNotEdge`) | `sema_life::needs` | the checker | `ref.undefined` at the key |

Outside `WF`, unchanged and tested: the warnings (#320, question 8: an
unreachable state, a dead end, an edge in both lists, `required` naming
no field, `each_from` with no `from`, bounds a parent's bounds leave
empty) and four errors the sema says that `WF` does not state: an `enum`
value not of the field's `type`, `minimum` or `maximum` on a field that is
not an integer (both are faults of decoding a field into a `Shape`), a
subkind's field of another type than its parent's, and a subkind's
`enum` value its parent does not allow. The last two are candidates for a
later clause of `WF`; this RFC does not add them. A short name that two
declarations answer is a resolution fault (`ref.ambiguous`), kept by the
normal form and said in place of the undeclared fault the checker reports
for it. Invariants keep their shipped kernels (`invariant::*`).

### The representation

`crates/writfold-core/src/ontology.rs` (the types, `bad` and the hits),
`ontology/search.rs` (counts, searches, the climb) and
`ontology/candidates.rs` (`check` and the candidate lists). Every name is
an index into one interning: kinds, relations, lifecycles, field keys,
enum words and states share it, as `Calculus.Ontology.Name` is one
`String`. A field is its key, `vocab::Shape` and its words; an edge is a
pair of indices. `check` walks the candidates of `Calculus.Ontology.check`
in its order and keeps each one `bad` holds of, so the list is the Lean
list, not only the same set. Loops are explicit `while` loops, one per
function; a fault is pushed only while the list is shorter than
`usize::MAX`, so `check` never fails.

### The theorems

In `proofs/Writfold/Ontology.lean` (each function is its pure model) and
`proofs/Writfold/Conform/Ontology.lean` (the models through an interning
`σ : Nat → String` that keeps names apart):

| Theorem | Statement as built |
|---|---|
| `wf_check_implements` | `check v`, read through `σ`, is `(Calculus.Ontology.check (absVocab σ v)).take Usize.max`: the calculus's list, in its order, cut only at a length no list in memory reaches |
| `wf_check_sound` | an empty result is `WF (absVocab σ v)` |
| `wf_check_complete` | `WF (absVocab σ v)` gives an empty result |
| `wf_fault_witness` | every fault returned `Holds` of the vocabulary: it is the clause its constructor names |
| `check_total` (`wf_check_total`) | `check` terminates without failure for every vocabulary; no hypothesis |
| `wf_alpha_invariant` | two internings that each keep names apart agree on `WF`; renaming every name by an injective `ρ` is the interning `ρ ∘ σ` |
| `normalization_not_empty_success` | `well_formed false _` is never `Met`: a vocabulary not read whole is never a well-formed empty one |
| `well_formed_implements`, `wf_verdict_yes_iff` | the verdict is `Tri.not (search whole faulty)` (law U's absence needs the whole); it is yes exactly when the vocabulary was read whole and is `WF` |

Fault order: the list is `check`'s order. No user-visible first error
depends on it (`kb lint` sorts its report by place), so no separate
ordering theorem is needed. The mutants of the RFC, each failing exactly
its theorem: `wf-parent-exists-omitted`, `wf-cycle-one-early`,
`wf-duplicate-name-ignored`, `wf-inverted-bound-accepted`,
`wf-inherited-conflict-lost`, `wf-edge-from-final-accepted`,
`wf-needs-not-edge-ignored`, `wf-unread-is-success`; and one more for
every other function of the checker (`proofs/mutants.py`, 44 in all).

### The wiring

`vocab/wf.rs` interns the parsed declarations, resolving each reference
in the namespace of the file that wrote it; a reference that finds no
declaration, or several, gets a name of its own that no declaration has,
and how it failed is kept. A name whose file did not read is kept as
unread, and a fault about it is not said again (the reader said the
file). `vocab/wf_render.rs` says each fault where its declaration wrote
it, with the message the sema gave before. `sema::check` calls the
checker once; the warnings and the four errors outside `WF` stay in their
own passes. `kb vocab check --json` gains the trailer key `well_formed`
(`yes`, `no`, `unknown`): the proved verdict.

### The shadow comparison

Before the old passes were removed, the binary of v0.6.0-dev.55 and the
branch build linted 1,900 random vocabularies (kinds, relations and
lifecycles, some in a namespace, with parents, lifecycles, ends, bounds
and `[needs]` keys that may name nothing, loop or cross) and every
diagnostic was compared in full (code, place, message, label, help,
notes). Four differed, all in one way: the old pass compared a kind's
lifecycle with the nearest kind above it that names one and stopped
there, even when that one agreed or did not resolve, while `WF` says a
kind and *every* kind above it name one lifecycle. Settled against the
written semantics: the checker is right. The minimal case is
`fixtures/vocabulary-wf/life-conflict-far` (with its Lean twin in
`OntologyCases.lean`): `c` is a `b` is an `a`, `b` and `c` name `two`,
`a` names `one`; `c` now has its own `value.conflict` against `a`. Codes
and severities are unchanged everywhere else; the vocabulary was already
an error in each such case.

### The tests

- `crates/writfold-kb/tests/vocab_wf_parity.rs`: 300 generated
  vocabularies through the readers and the sema, each held to the
  checker's faults (an error exactly when a fault was found; the codes of
  the faults; a conflict once per kind and a bound once per field), and
  the `life-conflict-far` case. Replacing the call to the checker with an
  empty list fails it, `vocab_sema` and `vocab_wf_cases`.
- `crates/writfold-kb/tests/toml_subset.rs` with `scripts/toml_subset.py`
  (quality step `toml-subset`): the grammar corpus, the well-formedness
  fixtures, 1,200 random documents of the page's L0 grammar (with and
  without tables) and each document cut short, read by the shipped reader
  and by Python's `tomllib`. Every document the reader accepts is TOML and
  means the same to `tomllib`; every one it refuses has a diagnostic; TOML
  the subset refuses is counted as outside it. The reference parser is the
  interpreter's own, so nothing enters `Cargo.lock`.
- `crates/writfold/tests/kb_vocab_unread.rs`: through the binary, a file
  cut short, a malformed file, a file that is not text and a directory
  that cannot be listed each leave `well_formed` `unknown` (or `no` when
  a declaration names the unread file), never `yes`; a declaration that
  does not read refuses with exit 3.

## Unresolved questions

Before wiring: the finite representation best supported by the current
Charon/Aeneas pins, and any fault-order requirement exposed by current
diagnostics. Settle these with extraction and parity evidence; they do
not require an owner to choose a new syntax. *(Settled as built, above:
indices into one interning, and the list in `check`'s order with no
user-visible first error depending on it.)*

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
- 2026-12-03 (#331, #336): built, both slices on one branch, proofs first.
  The checker `ontology::check` and the verdict `ontology::well_formed`
  are proved (`wf_check_implements` as list equality cut at `Usize.max`,
  sound, complete, witness, total, alpha-invariant over the interning,
  `normalization_not_empty_success`), with the eight named mutants and one
  per other function. Wired into `sema::check` with the same codes and
  messages; the shadow comparison found one difference, settled for the
  written semantics (a lifecycle conflict with any kind above, not only
  the nearest that names one), now the fixture `life-conflict-far`.
  `kb vocab check --json` gains `well_formed`. The TOML subset is compared
  with Python's `tomllib` in the quality gate. `scripts/release claims`
  remains for `main`.
