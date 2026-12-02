---
rfc: "2026-12-01-vocabulary-expressiveness"
title: "Vocabulary expressiveness: subkinds, typed fields, counted relations, gates on an edge and namespaces, in structural TOML"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-01
updated: 2026-12-02
issue: "https://github.com/writfold-dev/writfold/issues/289"
milestone: "v0.6.0-dev.43"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Vocabulary expressiveness

The [user vocabulary](2026-11-30-user-vocabulary.md) lets a team declare
kinds, relations and lifecycles and says what is flagged and refused. It
left five things out on purpose: subkinds, field types, cardinality,
requirements on a lifecycle edge, and names that can collide. This RFC adds
them. It replaces the closed, unmerged draft #287, which was blocked on a
language question the owner has since answered: the source stays TOML, in
keys and tables, with no grammar inside a string. Standards (LinkML, SHACL,
OWL, JSON Schema) are later projections of the same core, never a source.

Each addition fits inside laws V, U, T, L and R as shipped, with five small
definitions and no new schema name. A KB with no new key behaves as it does
on v0.6.0-dev.42, byte for byte.

## The laws (calculus first)

These are obligations, not proofs supplied by this document. The Lean is a
sketch, not compiled; the names are what the claims run must produce. Every
kernel is extracted with Charon/Aeneas, linked in `proofs/laws.toml` in the
same commit, and passes `scripts/release claims` before any wiring. New
words get `[[word]]` or `[[local]]` rows. No new schema name, so no
`[[sort]]` row; user state words stay data, so rule 8 adds nothing.

| Operation | Law | Lean | Kernel in `writfold-core` | `laws.toml` link |
|---|---|---|---|---|
| Subkind search | V, built on U's `search` | `Calculus.climb`, `Calculus.isA` | `vocab::is_a` | `is_a_implements` |
| A typed value | V | `Calculus.typed` | `vocab::typed` | `typed_implements` |
| A counted relation | V, with R's `resolve` | `Calculus.counted` | `vocab::counted` | `counted_implements` |
| A gated edge | T over L's `pass` | `Life.gated`, `Calculus.owed` | `passage::pass_named` | `pass_named_implements` |
| A scoped name | R | `Calculus.scoped` | `resolve::scoped` | `scoped_implements` |

### Law V over a chain: `climb` and `isA`

Law V's `listed` becomes a search up a chain of declared parents. It
follows `Life.ofTable`: safety is built in, and the user is asked for no
acyclicity proof. A chain that runs out of fuel is not whole.

```lean
inductive Up (K : Type) | root | parent (k : K) | unread
def climb (up : K → Up K) : Nat → K → List K × Bool
  | 0, k => ([k], false)
  | n+1, k => match up k with
    | .root => ([k], true) | .unread => ([k], false)
    | .parent p => let r := climb up n p; (k :: r.1, r.2)
def isA (up : K → Up K) (fuel : Nat) (listed : K → Bool) (k : K) : Tri :=
  let r := climb up fuel k; search r.2 (r.1.any listed)
```

- `isA_flat`: `up k = .root → isA up (n+1) listed k = search true (listed k)`.
  With no `is_a`, dev.42 is unchanged.
- `isA_witness`: `isA … = .yes → ∃ a, Reaches up k a ∧ listed a`.
- `isA_no_needs_whole`: `isA … = .no → (climb up fuel k).2 = true`, from
  `absence_needs_whole`.
- `isA_complete`: a whole chain, `Reaches up k a` and `listed a` give `.yes`.
- `cycle_never_no`: a chain that never reaches a root is never `.no`.

**Kernel:** `vocab::is_a(up: &[Up], listed: &[bool], kind: usize) -> Fact`,
fuel `up.len()`. It replaces `w.words.contains(kind)` at
`crates/writfold-kb/src/vocab/places_rel.rs:104`. Ancestors' `required` and
field places are appended to a record's places. `Fit.all` conjoins them, so
`Fit.misfit_is_witness` already says a child cannot drop a parent's
requirement; no new theorem for inheritance.

**Mutants:** `parent-only` (the immediate parent, no climb), `unread-is-root`,
`fuel-out-is-no`.

### Law V over a value: `typed`

One more source for `listed`. The value is read from the raw JSON, not from
`Rec::field`, which drops booleans and null.

```lean
inductive Seen | text | int (i : Int) | bool | null | other | unread
inductive Shape | text | int (lo hi : Option Int) | bool | oneOf
def typed : Shape → Seen → (among : Bool) → Tri
```

- `typed_no_coercion`: text or bool against `.int` is `.no`; an int against
  `.text` is `.no`.
- `typed_range`: `typed (.int (some lo) (some hi)) (.int i) _ = .yes ↔ lo ≤ i ∧ i ≤ hi`.
- `typed_enum`: `typed .oneOf .text among = .yes ↔ among = true`.
- `unread_value_untyped`: `typed s .unread a = .unknown`.

The place is `placed .yes (typed …)`, so every law V theorem applies. An
absent key yields no place; absence stays the job of `required`. Conflicting
bounds from two ancestors need no decision: every value misfits, and
`kb lint` warns.

**Kernel:** `vocab::typed(&Shape, &Seen, among: bool) -> Fact`.
**Mutants:** `string-is-int`, `bool-is-int`, `bound-open`.

### Law V over a count: `counted`

Two searches over the resolved targets of a subject's links of one relation.
`w` means every relationship file parsed and every matching end resolved.

```lean
def differ [DecidableEq ρ] : List ρ → Bool | [] => false | a :: r => r.any (· ≠ a)
def atLeastOne (w : Bool) (es : List ρ) : Tri := search w (!es.isEmpty)
def atMostOne (w : Bool) (es : List ρ) : Tri :=
  match search w (differ es) with | .yes => .no | .no => .yes | .unknown => .unknown
inductive Ask | some | atMostOne | one
def counted : Ask → Bool → List ρ → Tri   -- .one = (atLeastOne w es).and (atMostOne w es)
```

- `excess_is_witness`: `a ∈ es → b ∈ es → a ≠ b → atMostOne w es = .no`, for any `w`.
- `missing_needs_whole`: `atLeastOne w es = .no → w = true`.
- `single_needs_whole`: `atMostOne w es = .yes → w = true`.
- `repeat_counts_once`: `(∀ x ∈ es, x = a) → differ es = false`.
- `counted_order_free`: a permutation of `es` gives the same answer.
- `one_is_resolve`: `counted .one true es = .yes ↔ ∃ r, resolve (es.map (⟨0, some ·⟩)) = .one r`,
  which ties it to law R.

The place is `placed .yes (counted ask w es)` on the subject asset, so
`Fit.all` and `conforms` are untouched. An excess is a witness, so
`record link` may refuse a second owner. A missing owner needs the whole, so
`vocab check` flags it and `record asset` never refuses it.

**Kernel:** `vocab::counted(ask, whole, ends: &[usize]) -> Fact`; it takes
the list of ends, not a caller's count.
**Mutants:** `count-rows`, `partial-is-one`, `unread-is-zero`,
`unknown-hides-excess`.

### Law T over law L's policy: `Life.gated` and `owed`

An edge may name requirements. They are judged by the shipped gate
machinery (`gate_fact`, `gate::judge`) and composed by `pass`.

```lean
def Life.gated (l : Life S) (policy : Option (List Tri)) (s t : S) (past reasoned : Bool) :=
  l.change s t (pass policy past reasoned)
def owed (names : Nat) (facts : List Tri) : Option (List Tri) :=
  if names = 0 then none else if facts.length = names then some facts else some [.unknown]
```

- `gated_clean_iff`: clean ↔ the way is `clean` or `either`, `past = false`,
  and every requirement is `.yes`.
- `asking_only_withholds`: clean under `some reqs` implies clean under `none`
  (mirrors `declaring_only_withholds`).
- `clean_edge_unmet_refused`: on a `.clean` edge with a requirement not
  `.yes`, the answer is `.refused` for every `past` and `reasoned`.
- `gated_final_stays`: `final_stays` restated.
- `owed_none_iff`: `owed n fs = none ↔ n = 0`.
- `miscounted_never_clean`: `n ≠ 0 → fs.length ≠ n → pass (owed n fs) false r ≠ .clean`.
  The one genuinely new law: `pass(true, &[], false, false)` is `Clean` today
  (`passage.rs`), so a requirement list that lost its facts must not pass.

`Life` and `Way` do not change. **Kernel:** `passage::pass_named(names, facts,
past, reasoned)`, linked to `pass (owed …)`. It is called at
`write/lifecycle.rs:152` and replaces the unchecked `zip` at
`write/close.rs:50-53`.
**Mutants:** `short-is-clean`, `named-is-unasked`.

### Law R, scoped: `scoped`

A subdirectory is a namespace. A short name resolves by `resolve`, with the
asker's own namespace one level above the rest, so there is still no
fall-back and no first-listed winner.

```lean
def scoped [DecidableEq ρ] (own : Ns) (cs : List (Ns × Option ρ)) : Resolution ρ :=
  resolve (cs.map fun (n, r) => ⟨if n = own then 1 else 0, r⟩)
```

- `scoped_own_first`: if the candidates in `own` are `[(own, some r)]`,
  then `scoped own cs = .one r`, whatever the other namespaces hold.
- `scoped_ambiguous_never_one`: two distinct referents at the deciding level
  give `.ambiguous`, never `.one`.
- `scoped_flat`: with one namespace, `scoped = resolve`.

**Kernel:** `resolve::scoped(own, &[(ns, Option<usize>)]) -> Resolution`.
**Mutants:** `first-listed-wins`, `own-ignored`, `fallback-on-ambiguity`.

### Reused as they are

`Fit.all`, `Fit.misfit_is_witness`, `conforms_needs_whole`,
`untyped_never_misfit`, `silent_never_conforms`, `Life.ofTable_final`,
`clean_edge_never_past`, `past_never_clean`, `gate::bound`, `about` and
`judge`. #287 named several of these as new theorems
(`transition_final_stays_final`, `inherited_constraints_conjoin`,
`relation_conforms_needs_whole`); they already exist.

### Tested only

Reading the new keys and tables, interning names to indices, classifying raw
JSON (an integer outside i64 reads as `other`), enumerating links and
resolving ends, the witness path in output, `kb lint` diagnostics, sema's
positions and fixes, the `writfold_change` receipts list, `--since` output.

## Behaviour

The source is structural TOML: keys and tables, one file per name, as
shipped. A table is used where a declaration has more than two parts. The
arrow string stays for edges only. Names come from standards where they fit:
`type`, `minimum`, `maximum`, `enum` from JSON Schema; `is_a` from LinkML;
`one` and `some` from Alloy.

### Subkinds and fields (#283)

```toml
# .writfold/vocabulary/kinds/postgres-database.toml
schema = "writfold-asset-kind/1"
kind = "postgres-database"
description = "A PostgreSQL database"
is_a = "database"
```

```toml
# .writfold/vocabulary/kinds/service.toml
schema = "writfold-asset-kind/1"
kind = "service"
description = "A deployed process with an owner and an API"
is_a = "workload"
lifecycle = "service"
required = ["owner", "latency_budget_ms", "criticality"]

[field.latency_budget_ms]
type = "integer"
minimum = 0

[field.criticality]
enum = ["low", "medium", "high"]
```

`is_a` names one declared parent; there is no multiple inheritance. A relation
that expects `database` accepts a `postgres-database`. An instance keeps its
authored kind; the parent membership is derived and `kb vocab` names the
path. A child inherits its ancestors' `required` and `[field.*]`; it cannot
remove one. Cycles and unknown parents are `kb lint` findings; at read time
an unread parent leaves the place untyped, never a misfit.

`type` is `string`, `integer` or `boolean`; `minimum` and `maximum` are
inclusive integers; `enum` lists strings. No string-to-number coercion:
`"250"` is not an integer. Integers outside i64 are refused, never rounded.
A present `null` or a value of the wrong type is a misfit. `required` keeps
its shipped meaning (a non-empty value); `0` and `false` count as present
for a field with a `type`, which changes today's behaviour only for keys
that now have one, and is noted in `changes.md`. Floats, durations and
nested fields are not built.

### A counted relation (#284)

```toml
# .writfold/vocabulary/relations/owned-by.toml
schema = "writfold-relation/1"
relation = "owned-by"
description = "The team answerable for a service"
from = ["service"]
to = ["team"]
each_from = "one"   # one | some | at-most-one
```

`each_from` says how many distinct resolved targets a subject of the `from`
kinds has over this relation: `some` at least one, `at-most-one` at most
one, `one` both. Two links to the same team are one owner. Counts above one
(`min`/`max N`), incoming direction and a `statuses` filter are not built.
Judged by `kb vocab check` and `kb context ID`, not on `find` rows, to keep
the session-start latency fixture.

### Gates on an edge (#285)

```toml
# .writfold/vocabulary/lifecycles/service.toml
schema = "writfold-lifecycle/1"
lifecycle = "service"
states = ["planned", "active", "deprecated", "retired"]
edges = ["planned -> active", "active -> deprecated", "deprecated -> retired"]
past = ["active -> retired"]
final = ["retired"]

[needs]
"deprecated -> retired" = ["gate:decommission"]
```

The `[needs]` key is the edge exactly as `edges` or `past` spells it; its
values are requirement names guard rules already take. One declaration per
edge, in this file; no policy files elsewhere. An edge in `[needs]` that is
not in `edges` or `past` is a `kb lint` error. `status --set retired` then
judges each named gate through the shipped gate verbs; an unmet, stale,
unbound or unknown one refuses a clean edge. A `past` edge still needs its
reason, stays on record, and the receipts it passed over go in
`writfold_change`. A note alone does not create a way past, and a gate never
reopens a final state. A clean-only edge with an unmet requirement is a
usage error, as shipped. A gate is selected by the same run rules as every
other gate verb, with the usual fallback.

### Why not SHACL: where the answers differ

Law V answers the cases SHACL cannot, because SHACL has no remainder. It
certifies on a partial scan and condemns on an unread ancestor.

| Case | SHACL on the supplied graph | Law V | Theorem |
|---|---|---|---|
| Inventory scope incomplete | conforms | unknown | `conforms_needs_whole` |
| Parent declaration unread | violation | untyped | `untyped_never_misfit` |
| No instance of the kind | conforms, vacuously | unknown | `silent_never_conforms` |
| Kind never declared | not targeted, conforms | misfit once `kinds/` has a file | user-vocabulary RFC |

The first two rows are from #287's pySHACL run. The last two are not in
#287 and were not run; they follow from SHACL's targeting rules. The entity
RFC's "SPARQL cannot say none" is better put: it says "none" of the supplied
dataset without accounting for whether the dataset is whole.

## Sema passes (#291)

One reading pass over all definition files, before any decision, reports the
mistakes that are obvious without asking the vocabulary: an unknown kind in
`is_a`, `from` or `to`; a `[needs]` edge that is not an edge; a `[field]`
whose bounds are inverted; a name that two files declare; a reference that
resolves to more than one name. Each is reported at `file:line:col`, across
files, with a fix in the shipped diagnostic form (`code`, span, `help`).
Sema reports; it never decides a record's fit, so it is tested-only. An
ambiguous reference lists every candidate and is never guessed (law R).

## Namespaces (#298)

A subdirectory is a namespace: `.writfold/vocabulary/kinds/platform/service.toml`
declares `service` in namespace `platform`; a file at the top is in the
root namespace. The file name is still the name, so there is one declaration
per name within a namespace and a Git conflict if two collide there. A
reference writes a short name (`service`) or a qualified one
(`platform/service`). A short name resolves with `scoped`: the reference's
own namespace first, then the root namespace; a name in neither is not
found, and a short name that matches two declarations at the same step is a
listed ambiguity. Another namespace's name is reached only qualified.
Imports from other repositories come later. A KB with no subdirectory has
one namespace, and `scoped_flat` says it reads as before.

## Gates whose subject is a KB record (#295)

A gate's subject is a repository or a candidate today; none is a KB record
(`gate::bound`, `about`, `judge` in `crates/writfold-core/src/gate.rs`). So
the machinery #287 named for "this asset and edge" does not exist, and a
pass taken for one service could authorize retiring another. Law P is not
the law: it binds a checklist item's cited references.

A receipt gains a subject naming a KB record. Its content digest includes
the record's bytes, so a receipt taken in another state, or for another
asset, is not `current`. The edge is bound by the lifecycle file naming the
gate on it. This adds no binding kernel; the third subject is a case of the
shipped `bound`. The form is `gate run NAME --record ID`. The owner has said
record formats may break ("we are pre-alpha, we can break things however we
need to"), so the key need not be additive; if the receipt shape needs it,
its schema version moves and old receipts read as bound to nothing.

## Design

**Reader tables (#290).** The definition reader is 229 hand-written lines and
refuses tables (`crates/writfold-kb/src/defs/toml.rs:134`). It gains
`[a.b]` tables and quoted keys for the three vocabulary schemas; the other
schemas keep refusing them. Golden diagnostics test it. Parsing is not
decision logic.

**Compatibility.** A file with a table, or an unknown key on an existing
`/1` file, is unread by an older binary (`unknown_keys`,
`vocab/decl.rs:119`): places go untyped and `status --set` refuses. That
fails closed, and it is why the three existing schema names are kept. New
directories would fail open (an older binary writes a gated edge ungated),
so none is added. Removing a key changes the vocabulary `identity=` and
invalidates what pinned it; it erases no earlier judgment.

**Read and write.** Reads flag; writes refuse a witness (a wrong type, a
second owner) and never an absence. Run close already judges gates, then
writes (`write/close.rs:31-83`); the `KbWrite.tla` model is not extended in
this RFC.

**Explicit core.** `kb vocab --json` prints the normalised vocabulary: a
derived view, never read back as a source, with a round-trip test (#296,
later). LinkML is the best single export target, since its generators
produce SHACL, OWL and JSON Schema; nothing is emitted until a consumer is
named.

## Alternatives

#287 (closed unmerged) compared native TOML with an RDFS/SKOS and SHACL
frontend and left the choice open. The owner chose TOML on 2 December. The
scorecard below, from the triage of that PR and a judgement on merit, rates
eleven options against eight criteria. External toolchain claims are from
memory, not checked.

| Candidate | laws | proof | binary | authoring | git | errors | interop | headroom |
|---|---|---|---|---|---|---|---|---|
| Structural TOML (chosen) | good | good, none added | good | good | good | good | fair, by export | fair |
| TOML with micro-syntax strings | good | good | good | fair | good | fair | fair | poor |
| Dedicated DSL | good | good | good | fair | fair | good | fair | good |
| Lean as source | good | good | poor | poor | fair | poor | poor | good |
| RDFS/SKOS/OWL + SHACL/ShEx | poor | poor | poor | fair | fair | poor | good | fair |
| LinkML | fair | poor | poor | fair | good | fair | good | fair |
| Dhall / CUE / Nickel | fair | poor | poor | fair | good | poor | poor | fair |
| KDL | good | good | fair | fair | good | good | fair | fair |
| JSON Schema | fair | fair | fair | good | good | fair | good | poor |
| Datalog rules | poor | poor | fair | fair | good | fair | poor | good |
| Structured Markdown | good | good | good | fair | poor | fair | fair | poor |

> **Note, 2 December 2026** ([#329](https://github.com/writfold-dev/writfold/issues/329)): the RDF-family row was rated from memory. It has since been measured: the [standards decision](2026-12-02-ontology-standards-decision.md#evidence) ran thirteen cases through pySHACL and `kb vocab check`, and the [vocabulary standards fixture](../../fixtures/vocabulary-interop/README.md) replays them with the rest of the profile's matrix, 31 cases on the v0.6.0-dev.52 release ([results](../../fixtures/vocabulary-interop/results/v0.6.0-dev.52.md)). On complete, declared, non-empty input SHACL Core agreed with law V case for case; the differences are the four the decision names (an unread file, no record, an undeclared kind, two records to one target) and differences of scope and admission. The scorecard's text is kept as the record of the choice.

The deciding point: laws V, T, U, L and R are stated over a core model.
A surface with no semantics of its own lowers into that core by parsing
alone, so it adds no proof. A surface with its own (SHACL, OWL, Datalog,
Lean, CUE) needs that semantics formalised in Lean before a lowering can be
proved.

- **Micro-syntax strings** (`fields = ["x: int >= 0"]`, `needs = ["a -> b: gate:x"]`).
  Each key grows its own grammar and parser, and errors cite the whole
  string, not the broken part (`decl_life.rs:58-62`). Right only for a true
  pair such as `a -> b`.
- **Dedicated DSL.** Reads best and has headroom; costs a language to own,
  agents have no prior for it, and several declarations per file lose "the
  file name is the name" and so law R's conflict rule.
- **Lean as source.** Needs the Lean toolchain wherever a vocabulary is
  edited, and a generated artifact is a second source that can drift.
  `Life.ofTable` exists so no proof is asked of the user.
- **RDF family.** OWL has no unique-name assumption, so "exactly one owner"
  infers that two owners are one; SHACL has no transitions, so lifecycles
  need a second language; and a Writfold relationship is a record with a
  status and evidence, which a direct triple flattens. A Turtle parser and a
  SHACL engine are a new runtime dependency in a static musl binary. Any
  command can already be a gate, so an external SHACL check needs no recipe
  from us.
- **LinkML.** Closest standard for kinds and fields; no transitions, a Python
  toolchain, a YAML reader. Best export target, not a source.
- **Dhall / CUE / Nickel.** They evaluate; the reviewed text is a program,
  and errors cite evaluated values.
- **KDL.** Same law fit as TOML; a second syntax beside 23 TOML definition
  schemas, for nothing tables cannot do.
- **JSON Schema.** Fields only. Take its names; export to it.
- **Datalog.** Negation as failure over a partial fact base answers "no"
  where law U says unknown. A positive-only fragment fits, and `isA` is
  already one such rule.
- **Structured Markdown.** A table as data diffs badly; a generated page is
  the right use.

**What would change our mind:**

- Toward a DSL: derived relations or rules become accepted work, so one
  statement must relate several names; three or more keys end up carrying
  their own grammar; or session records show agents often failing `kb lint`
  on vocabulary files. The DSL would lower into the same core and TOML would
  stay valid.
- Toward a standard as input: a named team must bring an existing ontology
  in. Then a one-shot `kb vocab import` that writes TOML and refuses what it
  cannot express, not a live frontend.
- Toward Datalog: derived relations are accepted. Use the positive-only
  fragment, with absence left to `counted` and `universal`.
- Toward Lean as source: users need proofs that a decidable check cannot
  give. A lifecycle invariant such as "nothing leaves `retired` for
  `active`" is decidable over law T's `Along`, and is the next law to offer
  (#297).

Also rejected, from #287: three new schemas and directories (`fields/`,
`constraints/`, `transitions/`); policies in several files with "every
matching policy conjoins"; `--run` with no fallback; min/max N, `direction`
and `statuses`; a kernel-returned witness path; the `KbWrite.tla` extension;
floats, durations and nested fields.

## What changed from #287

- **Base.** It was cut from dev.39, 60 commits behind main; #275 to #278 are
  closed and released in dev.42.
- **Status.** It was a draft blocked on #282. The owner decided #282; this is
  accepted.
- **Examples.** `required = true` does not parse in Writfold's reader, which
  has strings, integers and arrays only (`defs/doc.rs:37-42`). Booleans are
  avoided in the TOML.
- **Result types.** `kind_member` and `relation_bounds` returned `Fact`
  beside `Fit`, a second roll-up. Here `isA`, `typed` and `counted` feed
  `placed`, so `Fit.all` and `conforms` stay the only roll-up.
- **Wrong law.** It cited law P for binding. Law P binds a checklist item's
  cited references; receipts are bound by `gate::bound`.
- **Fail-open directories.** Three new directories would let an older binary
  write a gated edge ungated. Keys on the existing `/1` files fail closed.
- **`false` as present.** It changed shipped behaviour (`Rec::field` returns
  `None` for booleans and null) without saying so. Here it is stated, and
  limited to keys with a `type`.
- **Clean-only edge.** It said "refused"; shipped, it is a usage error.
- **`--run`.** Dropped; every gate verb has a fallback.
- **Duplicate theorems.** Four of its theorems already exist (see above).
- **Counts.** `relation_bounds` took a caller's count; `counted` takes the
  list of ends, which answers #284's "not only over a caller-supplied count".
- **Reproducibility.** The SHACL run had no fixture, so it is not an input
  here; the table above keeps its two rows and adds two more.

Carried over: the five motivating cases below and the mutant list.

## Motivation

On 1 December the owner reviewed the grooming, agreed that expressive power
had been narrowed too far and asked for the cases below to be met. Syntax
alone is not the need: each declaration must reach an exercised checker.

1. `postgres-database` is a kind of `database`; a relation expecting a
   database should accept it without listing every descendant.
2. A service's `latency_budget_ms` is a non-negative integer, not an
   arbitrary non-empty value; `criticality` is one of a declared set.
3. Every service has exactly one owning team within the declared inventory.
4. Moving a service from deprecated to retired requires current evidence
   from its decommission gate, for that service.
5. A plan uses these records, notices their revisions changing, and keeps
   a reflection that can propose a reviewed vocabulary or policy change
   (#286, later).

## Evidence and tests

For each kernel, a test that fails when the call is removed from its wiring
site. Fixtures with no new key give byte-identical output. Adverse cases:
empty and partial universes, duplicate targets, conflicting inherited
bounds, a cycle, an unread parent, a wrong-type value, a value outside i64,
a receipt for another record, a stale receipt, a miscounted fact list, two
namespaces with one short name, and an older binary reading each new file.
The gates are quality, unit and `scripts/release claims`.

## Rollout

Each milestone runs calculus and kernel (one claims run), then wiring, then
docs and `changes.md`.

| Milestone | Issues | Ships |
|---|---|---|
| dev.43 | #289, #282, #288, #188 | This RFC accepted; #282 closed as native TOML; the user-vocabulary RFC marked complete; #288 and #188 as filed |
| dev.44 | #290, #291, #292, #298, #283 | Reader tables; sema; `climb` and `isA`, `typed`; `scoped` and namespaces; `is_a` and `[field.*]` wired |
| dev.45 | #293, #284 | `counted`; `each_from` wired in `vocab check`, `context` and the `record link` refusal |
| dev.46 | #294, #295, #285 | `Life.gated`, `owed`, `pass_named`; gates on a KB record; `[needs]` wired in `status --set` |
| Later | #296, #297, #286, #280 | `kb vocab --json`; lifecycle invariants; the worked journey; the parent issue |

The Later row was rescheduled on 2 December by the
[ontology ladder](2026-12-02-ontology-ladder.md): #296 is in dev.47, and
#297 and #286 are in dev.50. #280 stays in Later.

For #288, route the `--since` verdict at `vocab/since.rs:37` through
`life::change`, or declare it out with a reason: "a `past` edge with no
`writfold_change` is off-table" is decided in wiring today.

## Unresolved questions

None before acceptance. For the owner to amend: namespaces nest to any depth
(default: yes, joined with `/`); the flag name `--record` on `gate run`.

## Decision log

- 2026-12-01: drafted as #287 on the owner's request, with the language
  question open.
- 2026-12-02: superseded #287 (closed unmerged) with this revision, cut from
  main at v0.6.0-dev.42 and led by the laws. Accepted under the standing
  acceptance of 21 November, with the owner's decisions of the same day:
  1. The source is structural TOML: `[field.<key>]` with `type`, `minimum`,
     `maximum`, `enum`; `is_a`; `each_from = "one"|"some"|"at-most-one"`;
     and a lifecycle `[needs]` table keyed by the edge `"a -> b"`, whose
     value is a list of requirement names. LinkML, SHACL, OWL and JSON
     Schema are later projections only (#296). Closes #282.
  2. Record formats may break ("we are pre-alpha, we can break things
     however we need to"). Gate receipts gain a KB-record subject (#295).
  3. Sema passes (#291) report obvious mistakes at file:line:col with a fix,
     across files.
  4. A subdirectory is a namespace (#298). Short names resolve by law R
     (`Calculus.resolve`); an ambiguity is listed, never guessed. A reference
     prefers its own namespace first, proved as `Calculus.scoped` with
     `scoped_own_first` and `scoped_ambiguous_never_one`. Imports from other
     repositories come later.
  5. Milestones: dev.43 (#289, #282, #288, #188); dev.44 (#290, #291, #292,
     #298, #283); dev.45 (#293, #284); dev.46 (#294, #295, #285); Later
     (#296, #297, #286, #280).
- 2026-12-02: extended, not changed, by the
  [ontology ladder](2026-12-02-ontology-ladder.md) and its four RFCs
  (#299), written at the owner's request the same day. They add a grammar,
  a core model with well-formedness, vocabulary citations, queries and
  guardrails, in dev.47 to dev.50, and move #296 to dev.47 and #297 and
  #286 to dev.50. Points they raise for this RFC's issues are comments on
  #290, #291, #298 and #283, and owner questions in #320: the `scoped`
  sketch above predates the root-only fall-back; whether a child inherits
  a `lifecycle`; how a `[needs]` key is matched; and that `0` already
  counts as present for a required key, so only booleans change.
- 2026-12-02 (#333): implementation marked `complete`, checked against
  `main` at `0877962c` (v0.6.0-dev.52). Every row of the rollout shipped:
  dev.43 to dev.46 as listed (#282, #283 to #285, #288, #290 to #295, #298,
  all closed), and the Later row as rescheduled by the ontology ladder
  (#296 in dev.47, #297 in dev.50). Exercised by
  `crates/writfold-kb/tests/vocab_subkinds.rs`, `vocab_counted.rs`,
  `vocab_gated.rs` and `vocab_decl_tables.rs`, and by the recipes
  `docs/guide/recipes/vocabulary-gate.sh` and `ontology-journey.sh`. What
  stays open is tracked elsewhere: the journey's remaining stages (#286) by
  the [journey RFC](2026-12-02-knowledge-journey-completion.md), the
  standards question (#280) by the
  [standards decision](2026-12-02-ontology-standards-decision.md).
