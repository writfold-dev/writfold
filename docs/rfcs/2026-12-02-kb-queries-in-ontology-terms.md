---
rfc: "2026-12-02-kb-queries-in-ontology-terms"
title: "The KB speaks the ontology: queries, paths and next steps in vocabulary terms"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-03
issue: "https://github.com/writfold-dev/writfold/issues/309"
milestone: "v0.6.0-dev.49"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The KB speaks the ontology

Rung 3 of the [ontology ladder](2026-12-02-ontology-ladder.md). A team can
declare that a `postgres-database` is a `database` and that every service
has one owner
([vocabulary expressiveness](2026-12-01-vocabulary-expressiveness.md)).
It cannot yet ask the KB in those words: "which databases", "who owns
this", "what depends on it and is still in service", "what may I do with
this record next". This RFC adds a listing mode to `find`, a relation
filter to the graph verbs, a path verb and a next-step verb, each honest
in the way a place is: a shown row is a witness, and "none" needs the
whole.

## Proof obligations (calculus first)

The Lean is a sketch, not compiled.

- **Calculus** (`proofs/Calculus/Query.lean`,
  [#309](https://github.com/writfold-dev/writfold/issues/309)):

  ```lean
  def Tri.not : Tri → Tri | .yes => .no | .no => .yes | .unknown => .unknown
  inductive Op | eq | le | ge | lt | gt        -- Op.on i j: the comparison, on integers
  inductive Lit | int (i : Int) | text
  /-- `same`: for a text literal, whether the value's text equals it (the caller compares). -/
  def holds (seen : Seen) (op : Op) (lit : Lit) (same : Bool) : Tri :=
    match seen, lit with
    | .unread, _ => .unknown
    | .int i, .int j => if op.on i j then .yes else .no
    | .text, .text => match op with | .eq => (if same then .yes else .no) | _ => .no
    | _, _ => .no
  def matched (clauses : List Tri) : Tri := Tri.all clauses
  structure Scan where (rows undecided : Nat) (whole : Bool)
  def Scan.any (s : Scan) : Tri := search (s.whole && s.undecided == 0) (s.rows != 0)

  inductive Chain {α} (E : α → α → Prop) : α → List α → α → Prop
    | nil (a) : Chain E a [] a
    | cons {a b c ps} : E a b → Chain E b ps c → Chain E a (b :: ps) c

  def Life.next (l : Life S) (states : List S) (s : S) : List (S × Way) :=
    (states.filter (fun t => l.way s t ≠ .none)).map fun t => (t, l.way s t)
  ```

  `Seen` is #292's classification of a raw JSON value. `search`, `Tri.all`,
  `Life` and `Way` are shipped.
- **Theorems:**
  - `shown_is_witness`: `matched cs = .yes → ∀ c ∈ cs, c = .yes` (from the
    shipped `Tri.all_eq_yes`).
  - `none_needs_whole`: `s.any = .no → s.whole = true ∧ s.undecided = 0`.
  - `not_keeps_unknown`: `t.not = .unknown ↔ t = .unknown`.
  - `lacks_needs_whole`: `(search w f).not = .yes → w = true`. A negated
    search is an absence.
  - `holds_no_coercion`: `holds .text .le (.int j) s = .no` and
    `holds (.int i) .eq .text s = .no`.
  - `holds_unread_unknown`: `holds .unread op lit s = .unknown`.
  - `listing_complete`: with `s.whole = true` and `s.undecided = 0`, a
    record is shown exactly when `matched` of its clauses is `.yes`.
  - `chain_spec`: `chain es a ps b = true ↔ Chain (fun x y => (x, y) ∈ es) a ps b`.
  - `unreachable_needs_complete`: "no path" is `search complete found =
    .no`, so `complete = true`. It is the shipped `absence_needs_whole`
    said of a walk.
  - `next_complete`: for `t ∈ states`,
    `(t, w) ∈ l.next states s ↔ l.way s t = w ∧ w ≠ .none`.
  - `next_final_empty`: `l.final s = true → l.next states s = []`.
- **Kernels** ([#310](https://github.com/writfold-dev/writfold/issues/310)),
  each with its link theorem in `proofs/laws.toml` in the same commit:

  | Kernel | Implements | Link |
  |---|---|---|
  | `query::holds(seen: &Seen, op: Op, lit: &Lit, same: bool) -> Fact` | `holds` | `holds_implements` |
  | `query::matched(clauses: &[Fact]) -> Fact` | `matched` | `matched_implements` |
  | `query::any(rows: usize, undecided: usize, whole: bool) -> Fact` | `Scan.any` | `any_implements` |
  | `walk::chain(edges: &[(usize, usize)], from: usize, path: &[usize], to: usize) -> bool` | `chain` | `chain_implements` |
  | `life::takes(way: Way) -> bool` | membership in `Life.next` | `takes_implements` |

  `query.rs` is new in `crates/writfold-core`. The design report named no
  kernel for "next"; `life::takes` is added so that which steps are listed
  is not decided in a verb.
- **Mutants:** `unknown-is-no` breaks `holds_unread_unknown`;
  `partial-is-none` breaks `none_needs_whole`; `coerce-text` breaks
  `holds_no_coercion`; `gap-in-chain` breaks `chain_spec`; `final-takes`
  breaks `next_final_empty`. Core mutants for #309: `not-flips-unknown`,
  `any-ignores-undecided`, `chain-skips-hop`, `next-from-final`.
- **Laws it is subject to:** law U (`search`: a witness needs nothing, an
  absence needs the whole), law V for `is:`, `fit:` and typed fields (the
  shipped `placed`, and `isA` and `typed` of #292), law R for the ends of
  a relation, law T for `next`.
- **Tested and unproved:** parsing `EXPR`; the SQL; classifying raw JSON;
  Git reads for `delta`; rendering. The breadth-first search stays
  property-tested against an independent level-set search, as `walk.rs`
  is today; every printed path first passes the proved `chain`. Removing
  each kernel call fails a test.
- **Referent:** each row is a record, and its `via:` line cites the
  declaration or the relationship record that made it match. A name in an
  expression is resolved by `resolve::scoped` at the root namespace.
- **Universe:** the asset and relationship records, and the vocabulary.
  The remainder is printed as `undecided=N` and makes coverage partial; a
  walk prints `frontier=`, `skipped=` and `truncated`.
- **Site:** the read verb. What it cannot decide is `answer=unknown`, exit
  2, never `none`.

## Amendment (#340): what `out:`, `in:`, `has:` and `fit:` read

Added 2 December 2026 for [#340](https://github.com/writfold-dev/writfold/issues/340),
found by the audit of the [semantic-core report](2026-12-02-semantic-core.md#three-places-where-they-differ-on-the-shipped-binary).
On v0.6.0-dev.53 `kb vocab check` and `find --where` gave different
answers about the same record in three cases: a closed link was no link to
a count and a link to `out:` (D1); `fit:misfit` left out the counted
places `vocab check` judges (D2); and `has:` read `[]`, an object and `true`
as present where `required` read them absent (D3). Each reader was right
about the facts it was handed; nothing said the facts once.

**Proof obligations, first.** Law V and law U as they stand; no new law.
`live` (a link that counts) and `present` (a key that is there) are each
defined once in `proofs/Calculus/Instance.lean` and read by the count
(`endsOf`), by a `required` place and by the atoms, which
`proofs/Calculus/Where.lean` states over the same record model (`KB`,
`Asset`, `Link`):

| Theorem | Says |
|---|---|
| `live_closed_never_counts` | a link whose status is `closed` or `retired` never counts, told or not |
| `live_unknown_when_lifecycle_unread` | with the relation's lifecycle unread, a link that is not closed is not told |
| `live_final_never_counts`, `live_told_known`, `live_yes_iff` | a final state never counts; with the lifecycle told, liveness is always told |
| `out_is_count` | `out:R` is `atLeastOne` over the ends the count of `R` finds, with the same account of what was read |
| `out_iff_live_end`, `out_agrees_with_count` | `out:R` holds exactly when the count finds an end; `!out:R` holds exactly when `each_from` asking for some end finds none |
| `out_no_needs_whole`, `in_no_needs_whole` | on a partial input neither is told no |
| `out_closed_never_counts` | a closed link is never a witness of `out:` |
| `in_iff_live_end` | `in:R` holds exactly when a live link of `R` resolved to the record |
| `present_never_empty`, `present_bool_iff_typed` | `null`, blank text, an object and an empty list are never present; a boolean is present exactly when a field declares the key |
| `has_iff_present`, `has_no_iff_required_misfit` | `has:K` holds exactly when a `required` `K`'s place fits; with the raw JSON read, `!has:K` holds exactly when it is a misfit |
| `fit_atom_eq_fit`, `fit_is_iff`, `count_misfit_matches` | the `fit:` atom is `Instance.fit`, counted places included; an untyped record is refused no word |

**Kernels**, each linked in `proofs/laws.toml`: `vocab::live(closed, told,
last) -> Fact` (`Calculus.Instance.live`, `live_implements`; the caller
says whether the status is a closed word and whether it is a final state),
`vocab::present(Held, typed) -> bool` (`Calculus.Instance.Held.present`,
`present_implements`; `vocab::Held` is a word, `heldOf`) and
`vocab::fit_is(fit, word) -> Fact` (`Calculus.Instance.fitIs`,
`fit_is_implements`). Mutants: a `live` that ignores the status, that
counts a link under an unread lifecycle or a final state; a `present` that
takes an empty list or any boolean; a `fit:` that refuses an untyped
record; and on the calculus, an `out:` or `in:` over any link, a `has:`
over any value, a `fit:` without the counted places. Each breaks a theorem
above.

**Tested, not proved:** the SQL that finds a record's relationship records
and edges, reading a status and a raw JSON value (`vocab/live.rs`), and the
lifecycle a relation names. The words that close a link are `closedWords`
in Lean and `CLOSED` in `vocab/live.rs`; a unit test holds the second to the
first.

**Decisions** (the owner's questions 15 to 17 in
[#320](https://github.com/writfold-dev/writfold/issues/320), taken at their
defaults):

- `out:R` and `in:R` count live links only, as `each_from` does: a status
  of `closed`, `retired` or a final state of the relation's lifecycle is no
  link; a link whose relation names a lifecycle that did not read is
  undecided. No atom for "any link, closed or not" is added until someone
  needs one.
- `has:K` takes the presence of `required`: a non-blank string, any number
  or a list with a string in it, and `false` or `true` only for a key a
  field of the record's kind chain declares. `null`, `[]`, an object and an
  undeclared boolean are absent. A record whose raw JSON did not parse is
  undecided, as before.
- The `fit:` atom includes the counted relations when it is used: an
  expression with `fit:` reads every relationship record once. A row
  printed without the atom stays as cheap as before.

Referent, universe and site are unchanged: "none" still needs the whole.

## Amendment (#343): a link's end

Added 3 December 2026 for [#343](https://github.com/writfold-dev/writfold/issues/343),
found while fixing #340. The count resolved a relationship's `from` through
the asset's other names (`aliases`, `locator`); `out:` and `in:` matched
the `from` as written. A link written from another name counted for
`vocab check` and `fit:` and was missed by `out:`: the seam #340 closed,
one fact further on.

**Proof obligations, first.** Law R, as it stands, said of a link's end.
`Calculus.Instance.KB.endOf` resolves a written end once: an asset's ID
decides alone; else another name of exactly one asset; another name of two
is ambiguous; text nothing answers to names no asset. `KB.fromIs` reads it,
and the count (`endsOf`), `outAtom` and `inAtom` all take a link's `from`
from it, so `out_is_count` and `out_agrees_with_count` are unchanged in
statement and now hold when `from` is another name.

| Theorem | Says |
|---|---|
| `endOf_id`, `endOf_no_id` | an asset's ID names it whatever another name says; with no such ID, the other names decide |
| `endOf_name`, `endOf_two_names` | another name of one asset is that asset; of two, ambiguous |
| `fromIs_ambiguous` | an ambiguous `from` that may be an asset is unknown for it, never yes or no |
| `ends_alias_counted`, `out_alias_witness` | a live, resolved link written from another name is counted, and is a witness of `out:` |
| `ends_ambiguous_not_whole`, `out_ambiguous_never_no`, `in_ambiguous_never_no`, `count_ambiguous_never_missing` | while such a link is live or untold, neither the count nor `!out:R` nor `!in:R=S` is told no |
| `out_ambiguous_no_witness` | and it is never a witness |

**Kernel**, linked in `proofs/laws.toml`: `vocab::link_end(id, named) ->
End` (`Calculus.Instance.KB.endOf`, `link_end_implements`; the caller says
whether a record has the text as its ID and how many distinct records it
is another name of). The decision was SQL in `vocab/counted.rs`
(`COALESCE` of a unique alias and the text, which also put another name
before an ID); it moved into the kernel before the reader was wired.
Mutants: an alias before an ID and an ambiguity resolved as a name, on the
kernel; on the calculus, the count or `out:` reading the `from` as
written, an ambiguous `from` ignored by the count, `out:` or `in:`, an
ambiguous `from` read as a miss, the ID step after the name step, and
another name read for its first asset only.

**Tested, not proved:** the reader `vocab/link_end.rs` (the two SQL
lookups, the edges an atom reads and the unresolved links), and
`vocab/count_ends.rs`, the count's relationship records. Both readers
take a link's `from` only from `link_end::resolve`.

**Decisions** (no owner question; taken under the standing acceptance):

- An ambiguous `from` is a doubt for every asset it may name, while the
  link is live or untold: `undecided=`, exit 2 under `--expect`. A closed
  one says nothing.
- `in:R=S` reads the link's `from` the same way: a link from another name
  of `S` is a link from `S`.
- `record link --from NAME` judges the count of the record `NAME`
  resolves to.
- The link's `to` end is still resolved by the index (`PHASE_B_EDGES`,
  the same order: ID, then one other name); the model takes it as data.

## Motivation

What a cold session can ask today, at `main` `0e069a97`: `find TEXT`;
`find --kind K` listing by **record** kind (`asset`, `decision`);
`context ID [--depth N]`; `impact ID [--depth N] [--direction
in|out|both]`; `uses TARGET`; `delta --since REV`; `kb vocab` and
`kb vocab check [--since REV]`. None takes a vocabulary word. "Which
assets are databases" is `find --kind asset` and reading every row; "who
owns harbor-api" is `context harbor-api` and reading its neighbours; "may
this record be retired" is reading the lifecycle file.

The guide lists "listing assets by kind in `find`" as not built. Subkinds
make it necessary: once `postgres-database is_a database`, no text search
finds "the databases".

## Behaviour

**Planned; none of this is built.** Outputs are illustrative shapes.

### `kb find --where EXPR`

A listing mode, like the shipped `find --kind` listing. `--kind` already
means the record kind, so the vocabulary kind is spelt inside the
expression. The grammar `Where` is on the
[reference page](../writfold/vocabulary-grammar.md#queries).

| Question | Written | Honest by | Reads |
|---|---|---|---|
| by kind, with subkinds | `find --where 'is:database'` | `isA_witness`, `isA_no_needs_whole` | records and vocabulary |
| by field value or range | `'criticality=high latency_budget_ms<=250'` | `holds`: no coercion, unread is unknown | raw JSON (`records.extra`) |
| by state | `'state:deprecated'` | law V's state place | records |
| neighbours, either way | `'out:depends-on=harbor-db'`, `'in:depends-on=harbor-api'` | each row carries its relationship record | `edges` |
| who owns X | `'in:owned-by=X'`; the trailer adds `count=one\|none\|excess` | `excess_is_witness`, `missing_needs_whole` (#293) | `edges` |
| missing a required relation | `'is:service !out:owned-by'` | `lacks_needs_whole` | `edges`, every relationship file parsed |
| by fit | `'fit:misfit'` | law V | records and vocabulary |

`out:R=T` matches a record `s` with a link `s -R-> T`; `in:R=T` matches a
record `t` with a link `T -R-> t`. A comparison against a boolean value is
not built; `has:KEY` says whether a key is there.

```text
$ writfold kb find --where 'is:database'
asset harbor-db [active] Harbor ledger database @inventory/assets/harbor-db.json:6
  via: postgres-database is a database @.writfold/vocabulary/kinds/postgres-database.toml:4
# coverage=complete records=7/7 matched=1 undecided=0 …

$ writfold kb find --where 'is:service !out:owned-by'        # one relationship file is broken
# note: 1 relationship file did not read, so "no owner" cannot be told for 2 services
# coverage=partial matched=0 undecided=2 answer=unknown reason=undecided …        (exit 2)
```

- Rows are record rows, each ending `@path:line`, with one `via:` line.
- The trailer gains `matched=N undecided=N`, and `answer=none|unknown`
  when no row prints.
- A record with an unknown clause is never shown as a match and never
  dropped silently: it is counted in `undecided`, and coverage is then
  partial (exit 2).

### Traversal

- `context ID --rel R[,R] [--direction in|out|both]` and
  `impact ID --rel R[,R]` follow only those relation types. `--depth` and
  `impact --direction` are shipped; `--rel`, and `--direction` on
  `context`, are new.
- `kb path A B [--rel R,…] [--direction …] [--depth N]` prints a shortest
  path (the first the breadth-first walk finds, in key order) as `hop`
  rows, each citing its relationship record:

  ```text
  $ writfold kb path quay-worker harbor-db --rel depends-on
  hop quay-worker depends-on harbor-api @inventory/relationships/depends-on__quay-worker__harbor-api.json:2
  hop harbor-api depends-on harbor-db @inventory/relationships/depends-on__harbor-api__harbor-db.json:2
  # coverage=complete hops=2 frontier=0 skipped=0 …
  ```

- "No path" is said only when the walk is complete within its limits
  (the shipped `complete_within_iff`, `truncated_never_complete`).
  Otherwise the answer is `unknown`, and a walk stopped by the work limit
  (100,000 edges, `WRITFOLD_KB_WORK`) says `truncated`.
- `kb uses kind:service` and `kb context kind:service` are in the
  [citations RFC](2026-12-02-ontology-citations.md).
- `kb delta --since REV --where EXPR` narrows the shipped `delta` to the
  records that match now. A REV that is not in this clone is `unknown`, as
  shipped.

### What may I do next

`kb vocab next ID` prints one `step` row for each edge out of the record's
state, `clean`, `on-record` or `either`, with a `needs:` line for each
requirement and a `next:` command.

```text
$ writfold kb vocab next harbor-api
step harbor-api deprecated -> retired [clean] @.writfold/vocabulary/lifecycles/service.toml:9
  needs: gate:decommission [open] for harbor-api
  next: writfold kb gate run decommission --record harbor-api
```

A record in a final state prints no step and says so. A record whose kind
names no lifecycle, or whose lifecycle did not read, answers `unknown`,
never an empty list. Every step printed is one `status --set` then takes,
and no other is taken (`next_complete`).

### The normal form

`kb vocab --json` gains the envelope key `vocabulary` with the schema
`writfold-vocabulary/1`
([#296](https://github.com/writfold-dev/writfold/issues/296)): the whole
vocabulary as one derived document, every name qualified, each kind with
its chain and its inherited keys marked with the kind they come from, and
a `def` digest per declaration. The JSON Schema is on the
[reference page](../writfold/vocabulary-grammar.md#the-normal-form). It is
never read back as a source, and a test checks that reading what was
printed gives the same core. Its `[[sort]]` row (`Calculus.Thing.index`)
goes in the commit that introduces the literal: rule 7 refuses a row that
no source under `crates/` holds.

An agent traverses with four verbs: `kb vocab` lists; `kb vocab --json`
gives the whole; `context ID` and `context kind:NAME` show one thing and
its neighbours; `kb vocab next ID` says what may be done.

### What an existing setup can notice

New flags and two new verbs; nothing shipped changes meaning. `find TEXT`
without `--where` prints what it prints today. Each goes in `changes.md`
when it ships.

## Design

- **Evaluation.** `is:`, `kind:`, `state:`, `has:` and field atoms scan
  the asset rows and classify `records.extra`. `out:` and `in:` read the
  `edges` table by its key prefix and by the `edges_dst` index
  (`index/schema.rs`); no new index is needed for them.
- **Negation** is `Tri.not` of a clause. `!out:owned-by` is yes only when
  the search for a link said no, which needs every relationship file
  parsed and every end resolved.
- **Paths.** The search returns a candidate; the verb prints it only after
  `walk::chain` accepts it against the edges read.
- **Latency.** `find TEXT` does nothing new. With no vocabulary directory
  a read costs one `stat` (`vocab/load.rs`, `present`). The session-start
  path never evaluates `--where`, a count, a gate standing or a Git read;
  its deadline stays 20 s
  ([session-start RFC](2026-11-21-session-start-deadline.md)). A derived
  `asset_facts(id, kind, state)` table is added only if a fixture with a
  200-file vocabulary shows the need against the budgets of
  `scripts/kb_timing.py`. Cite edges to vocabulary nodes need the
  extractor version bump of the citations RFC.
- **No protocol changes**, so no TLA+ model.

## Compatibility and reversibility

Additive: flags and verbs an older binary refuses as usage errors. The
normal form is derived and stored nowhere. Reverting removes the flags;
no file a user wrote changes.

## Alternatives

- **A query language** (SPARQL, Datalog, a pipeline syntax). Negation as
  failure over a partial fact base answers "none" where law U says
  unknown, and a general language needs its semantics formalised before
  any honesty theorem can be stated. A conjunction of atoms covers the
  questions above and is `Tri.all`.
- **Flags per atom** (`--is`, `--state`, `--out`). Eight flags on `find`,
  and no place for negation.
- **Reuse `--kind`.** It means the record kind in `find` and
  `find --each`; overloading it would change shipped behaviour.
- **SQL over the index.** The index is derived and its schema is not a
  contract; and SQL would answer "none" from a partial index.
- **Do nothing.** Then the vocabulary constrains records and cannot be
  asked about them, and the guardrails RFC has nothing to name.

## Evidence and tests

`scripts/release claims` for #309 and #310. For
[#311](https://github.com/writfold-dev/writfold/issues/311): `is:database`
shows a subkind with its chain; an unreadable relationship file makes
`!out:` unknown, exit 2; `"250"` does not match `<=250`; the latency
fixture. For [#312](https://github.com/writfold-dev/writfold/issues/312):
a printed path fails the test when the `chain` check is removed. For
[#313](https://github.com/writfold-dev/writfold/issues/313): every step
printed is taken by `status --set`, and no other.

## Rollout

| Milestone | Issue | Ships |
|---|---|---|
| dev.47 | #296 | the normal form |
| dev.49 | [#309](https://github.com/writfold-dev/writfold/issues/309), [#310](https://github.com/writfold-dev/writfold/issues/310) | `Query.lean` and the kernels, one claims run |
| dev.49 | [#311](https://github.com/writfold-dev/writfold/issues/311) | `kb find --where` |
| dev.49 | [#312](https://github.com/writfold-dev/writfold/issues/312) | `context --rel`, `impact --rel`, `kb path` |
| dev.49 | [#313](https://github.com/writfold-dev/writfold/issues/313), [#314](https://github.com/writfold-dev/writfold/issues/314) | `kb vocab next`; `delta --where` |
| dev.49 | [#315](https://github.com/writfold-dev/writfold/issues/315) | docs, the claims register and `changes.md` |

## Unresolved questions

None before acceptance. For the owner to amend: question 6 in
[#320](https://github.com/writfold-dev/writfold/issues/320) (the surface:
`find --where`, `kb path`, `kb vocab next`).

## Decision log

- 2026-12-02: drafted at the owner's request to write the ontology ladder
  into RFCs and formal reference documents. Accepted under the standing
  acceptance of 21 November 2026. Against the design report: `impact
  --direction` and `--depth` are shipped, so only `--rel` is new there;
  `life::takes` is added as the kernel behind `vocab next`; and
  `holds_unread_unknown` is named as its own theorem.
- 2026-12-02: #309 and #310 landed on the branch. Against the sketch:
  `takes_implements` already names `bind::takes`, so the link theorem is
  `life_takes_implements`; `query::negate` is added (a kernel for
  `Tri.not`, so a verb never negates a clause itself) with
  `negate_implements`; `Scan.ofRows`, `shown` and `undecidedIn` model a
  listing, so `listing_complete` and `none_means_no_row_matches` are
  stated over records; `walk::has_edge` is the helper `chain` is built
  from; `unreachable_needs_complete` and `listing_complete` are laws with
  no kernel of their own (the walk's `complete_within` and the verb's
  counts are what they bind).
- 2026-12-02 (#333): implementation marked `complete`, checked against
  `main` at `0877962c` (v0.6.0-dev.52). #309 to #315 shipped in dev.49.
  Exercised by `crates/writfold-kb/tests/find_where.rs` (`find --where`
  and `delta --where`), `walk_rel.rs` (`--rel` and `kb path`) and
  `vocab_next.rs`, by `matching/expr_tests.rs`, and by the witnesses stage
  of `docs/guide/recipes/ontology-journey.sh`.
- 2026-12-02 (#340): amended with what `out:`, `in:`, `has:` and `fit:`
  read, after the semantic-core audit found three cases where `kb vocab
  check` and `find --where` disagreed on one record. The owner's
  questions 15 to 17 in #320 are taken at their defaults (live links only;
  `required`'s presence; `fit:` with its counts). `live`, `present` and
  `fitIs` are said once in `Calculus.Instance` and linked to the kernels
  `vocab::live`, `vocab::present` and `vocab::fit_is` before any verb reads
  them. Implementation stays `complete`: the amendment ships with #340.
- 2026-12-03 (#343): amended with a link's end. The count, `out:` and
  `in:` read a link's `from` through one resolution,
  `Calculus.Instance.KB.endOf`, linked to the new kernel
  `vocab::link_end` before the shared reader `vocab/link_end.rs` was
  wired; the resolution had been SQL in `counted.rs`, which also put
  another name before an ID. An ambiguous `from` is undecided for each
  asset it may name. Implementation stays `complete`: the amendment ships
  with #343 in v0.6.0-dev.60.
