---
rfc: "2026-12-02-ontology-guardrails"
title: "Guardrails over the ontology: a query with an expectation, run as a gate bound to a record"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-02
issue: "https://github.com/writfold-dev/writfold/issues/316"
milestone: "v0.6.0-dev.50"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Guardrails over the ontology

Rung 4 of the [ontology ladder](2026-12-02-ontology-ladder.md). A team
wants rules in its own words: "a tier-1 service must have an owner", "no
deploy while a dependency is deprecated", "retiring a service needs the
decommission gate". Writfold already has the two enforcement points, gates
and guard rules, and
[vocabulary expressiveness](2026-12-01-vocabulary-expressiveness.md) adds
a gate on a lifecycle edge. This RFC adds the one missing piece, so that
no second policy engine is needed: a query in vocabulary terms
([queries RFC](2026-12-02-kb-queries-in-ontology-terms.md)) with an
expectation, whose exit a mechanical gate can take.

**Every ontology guardrail is a named query with an expectation, run as a
mechanical gate with a scope and a record subject, then named from a
lifecycle edge, a guard rule or a plan step.**

## Proof obligations (calculus first)

The Lean is a sketch, not compiled.

- **Calculus** (`proofs/Calculus/Query.lean`,
  [#316](https://github.com/writfold-dev/writfold/issues/316)), over the
  `Scan` and `Scan.any` of the queries RFC:

  ```lean
  inductive Expect | none | some
  def expect (e : Expect) (s : Scan) : Tri :=
    match e with
    | .none => s.any.not
    | .some => s.any
  ```

- **Theorems:**
  - `expect_none_needs_whole`:
    `expect .none s = .yes → s.whole = true ∧ s.undecided = 0 ∧ s.rows = 0`.
  - `expect_none_refuted_by_witness`: `s.rows ≠ 0 → expect .none s = .no`,
    whatever is unread.
  - `expect_some_is_witness`: `expect .some s = .yes ↔ s.rows ≠ 0`.
  - `expect_unknown_never_passes`:
    `expect e s = .unknown → (expect e s).admits = false`. The exit is 0
    only when the word admits.
- **Kernel:** `query::expect(expect: Expect, rows: usize, undecided: usize,
  whole: bool) -> Fact` in `crates/writfold-core/src/query.rs`. Link
  theorem `expect_implements`, in `proofs/laws.toml` in the same commit.
- **Mutants:** `partial-holds` (a partial scan with no row holds `none`)
  breaks `expect_none_needs_whole`; `unknown-is-zero` breaks
  `expect_unknown_never_passes`.
- **Reused as they are:** guard `decide` with `unknown_never_passes`;
  `gate::judge`, `gate::current` and `gate::bound(same_run, same_subject,
  intact)` with the record case of
  [#295](https://github.com/writfold-dev/writfold/issues/295);
  `Life.gated` and `passage::pass_named` of
  [#294](https://github.com/writfold-dev/writfold/issues/294). This RFC
  adds no binding kernel and no policy kernel.
- **Laws it is subject to:** law U (none needs the whole; a match is a
  witness); law V for `is:` and fields; law R for ends; law T over law L
  for an edge; law P where a checklist row cites a declaration, since a
  moved declaration no longer grounds
  ([citations RFC](2026-12-02-ontology-citations.md)).
- **Tested and unproved:** the `--expect` flag and its exit; substituting
  `@record` from the run's subject; the argv of a gate; the sema passes of
  [#318](https://github.com/writfold-dev/writfold/issues/318) (a golden
  diagnostic each). A test fails when the `expect` call is removed.
- **Referent:** the record a gate run is bound to (`--record ID`, #295),
  which `@record` stands for; and the gate a `[needs]` line or a `require`
  names, by its ID.
- **Universe:** the scan of the query. Its remainder is `undecided=` in
  the trailer, kept in the gate's captured output.
- **Site:** the gate run. A query it cannot decide exits 2, so the gate
  fails; the guard rule or the edge that names the gate then withholds.

## Motivation

Shipped, at `main` `0e069a97`: gates with a `scope` that makes a receipt
stale when what it covers moves; guard rules with `require =
["gate:<id>"]`; and the vocabulary gate recipe (`kb vocab check` as a
mechanical gate, [guide](../guide/vocabulary.md#keeping-the-kb-conforming-a-gate)).
That recipe says one thing: every record fits. It cannot say "no service
of criticality high lacks an owner", and it is about the whole KB, never
one record.

In flight: gates on a lifecycle edge
([#285](https://github.com/writfold-dev/writfold/issues/285)) and a gate
whose subject is a record (#295). Those give a rule somewhere to attach.
They do not give it anything to say in vocabulary terms.

## Behaviour

**Planned; none of this is built.** Outputs are illustrative shapes.

### Three rules, and what each lowers to

| Rule | Written as | Lowers to | New here |
|---|---|---|---|
| "Retiring a service needs `gate:decommission`" | `[needs]` on the edge (accepted) | law T `Life.gated` over law L `pass (owed …)`; facts from `gate::judge`; the subject by #295 | nothing |
| "A tier-1 service must have an owner" | a mechanical gate: `kb find --where 'is:service criticality=high !out:owned-by' --expect none`, `scope = [".writfold/vocabulary/**", "inventory/**"]` | law U: none needs the whole, a match is a witness | `--expect`, `query::expect` |
| "No deploy while a dependency is deprecated" | a gate bound to a record: `kb find --where 'in:depends-on=@record state:deprecated' --expect none`; a guard rule with `commands = ["deploy"]`, `require = ["gate:deps-live"]` | guard `decide` (shipped); the gate as above; the scope makes the receipt stale when the inventory moves | `@record` |

How a rule names ontology things: through the atoms of the query, and
through `[needs]`. There is no rule grammar inside a guard file.

### `--expect`

`kb find --where EXPR --expect none|some`:

| The scan | `--expect none` | `--expect some` | Exit |
|---|---|---|---|
| a row matched | `expect=violated`, the rows printed as witnesses | `expect=holds` | 2; 0 |
| no row, whole, nothing undecided | `expect=holds` | `expect=violated` | 0; 2 |
| no row, and partial or something undecided | `expect=unknown` | `expect=unknown` | 2 |

Violated and unknown both exit 2, as the read verbs do today; the trailer
word tells them apart, and a gate fails on either.

### `@record`

Inside a gate run started with `--record ID`, the target `@record` in an
expression is that record. Outside one it is a usage error. So one gate
definition serves every record, and a receipt is about one of them:

```toml
# .writfold/gates/decommission.toml        (planned; the subject key is #295's to name)
schema = "writfold-gate/1"
id = "decommission"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["writfold", "kb", "find", "--where", "out:depends-on=@record !state:retired", "--expect", "none"]
scope = [".writfold/vocabulary/**", "inventory/**"]
description = "nothing that is still in service depends on this record"
```

```text
$ writfold kb gate run decommission --record harbor-api
gate decommission [failed] mechanical fail exit=2 record=harbor-api … !failed
  asset quay-worker [active] Quay worker @inventory/assets/quay-worker.json:6
    via: quay-worker depends-on harbor-api @inventory/relationships/depends-on__quay-worker__harbor-api.json:2

$ writfold kb gate run decommission --record harbor-db      # a pass for another record
$ writfold kb status harbor-api --set retired               # still refused: that receipt is not about harbor-api
```

### What `kb lint` checks

- A gate named in a lifecycle's `[needs]` has a definition
  (`ref.undefined`, with a suggestion).
- A gate named in `[needs]` whose subject is not a record gets a warning,
  `policy.unbound-subject`: a pass for one record would let another
  through. The code is new and its name is a suggestion.
- The kinds, relations and states named inside a gate's `find --where`
  argv are checked against the vocabulary (`ref.undefined`).

A warning fails `kb lint` only with `--deny-warnings`.

### Lifecycle invariants and the worked journey

Two existing issues move into this rung:

- **[#297](https://github.com/writfold-dev/writfold/issues/297), lifecycle
  invariants.** "Nothing leaves `retired` for `active`" and "every state
  reaches a final one" are decidable over the shipped `Along` and the
  `Life.next` of the queries RFC. Its theorems and its RFC section are due
  before any code; this RFC only places it.
- **[#286](https://github.com/writfold-dev/writfold/issues/286), the
  worked journey.** The example of the
  [umbrella RFC](2026-12-02-ontology-ladder.md#a-worked-example) becomes
  `fixtures/kb/ontology-ladder/`, replayed on the release binary.

### What an existing setup can notice

One new flag and one new target word. An existing gate, rule and
vocabulary read as before.

## Design

- **A guardrail is a gate.** Its freshness is the gate's scope digest; its
  subject is the gate's subject; its standing is `gate status`. Nothing
  about a guardrail is stored anywhere a gate does not already store it.
- **Substitution.** `gate run --record ID` hands the ID to the command;
  `find` replaces `@record` before parsing targets. How it is handed over
  (an environment variable or an argv placeholder) is #295's to settle,
  with the receipt's subject key.
- **Order of reads.** The gate runs the query against the work tree, as
  every mechanical gate does; the receipt's scope digest is over the same
  files. No protocol changes, so no TLA+ model.

## Compatibility and reversibility

An older binary refuses the unknown flag, so a gate that uses `--expect`
fails closed there. A receipt for such a gate is an ordinary gate receipt.
Reverting removes the flag; gate definitions that use it then fail, which
is closed.

## Alternatives

- **A rule language in guard files** (`when kind = service and … then
  deny`). A second evaluator beside the gate machinery, with its own
  freshness and binding to prove, for rules a query gate already says.
- **SHACL or OPA as the policy engine.** Each answers on the data it is
  given and has no remainder, so each certifies on a partial scan; see the
  table in the expressiveness RFC. Any command can already be a gate, so
  an external check needs nothing from this RFC.
- **A different exit for unknown.** A gate could then list it in
  `unknown_exit` and read `unknown`, not `fail`. Both withhold, and the
  read verbs use 2 for both today; this can be added later without
  breaking a gate.
- **Do nothing.** Then a rule in vocabulary terms is a shell script around
  `kb context`, which reads "no rows" from a partial index as a pass.

## Evidence and tests

`scripts/release claims` for #316. For
[#317](https://github.com/writfold-dev/writfold/issues/317): a pass taken
for one record does not let another through; a relationship file that
does not parse makes `--expect none` unknown and the gate fails; the
receipt reads `stale` when the inventory or the vocabulary moves; a recipe
under `docs/guide/recipes/` run by a test, as the vocabulary gate recipe
is. For #318: a golden diagnostic per message.

## Rollout

| Milestone | Issue | Ships |
|---|---|---|
| dev.46 | #294, #295, #285 | gates on an edge, bound to a record (the expressiveness RFC) |
| dev.49 | #309 to #311 | the query this rung runs |
| dev.50 | [#316](https://github.com/writfold-dev/writfold/issues/316) | `expect` and `query::expect`, one claims run |
| dev.50 | [#317](https://github.com/writfold-dev/writfold/issues/317) | `--expect`, `@record`, the recipe |
| dev.50 | [#318](https://github.com/writfold-dev/writfold/issues/318) | sema over guardrails |
| dev.50 | [#297](https://github.com/writfold-dev/writfold/issues/297), [#286](https://github.com/writfold-dev/writfold/issues/286) | lifecycle invariants; the worked journey |
| dev.50 | [#319](https://github.com/writfold-dev/writfold/issues/319) | docs, the claims register and `changes.md` |

## Unresolved questions

None before acceptance. For the owner to amend: questions 2 and 4 in
[#320](https://github.com/writfold-dev/writfold/issues/320) (how a
`[needs]` key matches an edge; which requirement names `[needs]` takes).
The gate definition key that says "the subject is a record" is #295's.

## Decision log

- 2026-12-02: drafted at the owner's request to write the ontology ladder
  into RFCs and formal reference documents. Accepted under the standing
  acceptance of 21 November 2026. Against the design report:
  `expect_unknown_never_passes` is stated over `Tri.admits`, not over an
  exit status, and `expect_some_is_witness` is added.
- 2026-12-02 (#333): implementation marked `partial`, checked against
  `main` at `0877962c` (v0.6.0-dev.52). #316 to #319 and #297 shipped in
  dev.50, with #322 and #324; exercised by
  `crates/writfold-kb/tests/guardrails.rs`, `vocab_invariants.rs` and the
  recipe `docs/guide/recipes/guardrail-gate.sh`
  (`crates/writfold/tests/kb_guardrail_gate_recipe.rs`). Open: #286, the
  worked journey of the dev.50 row, which exercises guarded retirement
  today and stays open for its remaining stages (dev.57).
