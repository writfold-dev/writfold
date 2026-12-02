---
rfc: "2026-11-30-user-vocabulary"
title: "Law V, vocabulary, and law T said of a user's table: kinds, relations and lifecycles a team declares in TOML, and what Writfold then flags and refuses"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-11-30
updated: 2026-12-02
issue: "https://github.com/writfold-dev/writfold/issues/259"
milestone: "v0.6.0-dev.42"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A user's vocabulary

The [entity specification](2026-11-30-entity-specification-and-lifecycles.md)
says what Writfold's own records are. It leaves a team's own things where
they were: an asset's `kind` is a string nothing checks, a relationship's
`type` is one of ten built-in words or a hand-written file, and an
asset's `lifecycle` is a word Writfold never writes. #255 asked for a way
to declare them and was declined for its means (RDF, SHACL). This RFC is
that need met with what Writfold has: TOML definitions under `.writfold/`,
one new law built on law U, and law T run over a table that is data.

It lands in five slices (#275 to #279) in v0.6.0-dev.42. The first changes
no verb. A KB with no file under `.writfold/vocabulary/` behaves as it
does today after all five.

## The laws (calculus first)

### Law V, vocabulary: new, in `proofs/Calculus/Vocabulary.lean`, built on law U

A record has **places** where a word is written: an asset's kind, a
relationship's type, the kind of the asset at each of its two ends, a
state word, a key a kind requires. A vocabulary says something of a
place or says nothing. The calculus has no word for the second case. Law
U has the parts: a member is judged, declared out or left over, and
"none" needs the whole universe (`search`). Law V puts them together
once, for every place.

```lean
import Calculus.Account
namespace Calculus

/-- What a vocabulary says of a word, or of a record. -/
inductive Fit where
  | free      -- no declaration speaks of it
  | fits
  | misfit    -- a declaration speaks of it and does not list it
  | untyped   -- it could not be told
  deriving DecidableEq, Repr

/-- A fit as a member of law U's universe, with its answer. -/
def Fit.account : Fit → Member × Tri
  | .free => (.declaredOut, .yes)
  | .fits => (.judged, .yes)
  | .misfit => (.judged, .no)
  | .untyped => (.remainder, .unknown)

def Fit.tri : Fit → Tri
  | .free => .yes | .fits => .yes | .misfit => .no | .untyped => .unknown

/-- Law V: one word in one place. `declared`: does any declaration speak
of this place. `listed`: is the word among those it lists. Each is a
word of law U's `search`, so "nothing declares it" and "it is not
listed" each need every declaration read. -/
def placed (declared listed : Tri) : Fit :=
  match declared, listed with
  | .no, _ => .free
  | .unknown, _ => .untyped
  | .yes, .yes => .fits
  | .yes, .no => .misfit
  | .yes, .unknown => .untyped

/-- A record's fit from its places: one misfit decides; else one untyped
place; else it fits if any place was judged; else it is free. -/
def Fit.all (ps : List Fit) : Fit :=
  if .misfit ∈ ps then .misfit
  else if .untyped ∈ ps then .untyped
  else if .fits ∈ ps then .fits
  else .free

/-- A write of a record is admitted when nothing declared refuses it. -/
def Fit.admits : Fit → Bool
  | .free => true | .fits => true | _ => false

/-- "The KB conforms": said of every asset and relationship, and never
of a KB in which nothing was judged. -/
def conforms (rs : List Fit) : Tri := universal false (rs.map Fit.account)
```

| Law | Doc comment | Kind |
|---|---|---|
| `Calculus.silence_is_free` | Where nothing is declared, a word is free whatever it is. | new |
| `Calculus.free_needs_whole` | A place reads free only when every declaration was read and none speaks of it. | derived from `absence_needs_whole` |
| `Calculus.untyped_never_misfit` | A word that could not be read, or a list that could not be read whole, is never a misfit. | mirrors `unresolved_unknown` |
| `Calculus.misfit_needs_declared` | A misfit names a declaration: its place is declared and its word was read and is not listed. | new |
| `Calculus.Fit.all_is_universal` | A record's fit is law U said of its places. | ties law V to law U |
| `Calculus.Fit.misfit_is_witness` | One misfit place and the record does not fit, whatever else is free or unread. | derived from `universal_no_of_witness` |
| `Calculus.Fit.free_iff_silent` | A record is free exactly when every place of it is. | new |
| `Calculus.declaring_only_withholds` | A declaration takes admissions away; it never makes one. | mirrors `posture_only_narrows`, `settle_only_withholds` |
| `Calculus.silent_admits_all` | With nothing declared, every write is admitted. | new; the opt-in |
| `Calculus.silent_never_conforms` | With nothing declared, nothing is said to conform. | derived from `empty_never_yes` |
| `Calculus.conforms_needs_whole` | The KB conforms only when no record is untyped. | derived from `remainder_never_whole` |
| `Calculus.misfit_never_conforms` | One misfit record and the KB does not conform, whatever was left unread. | derived from `universal_no_of_witness` |

Statements of the four that carry the design:

```lean
theorem free_needs_whole (w f : Bool) (l : Tri)
    (h : placed (search w f) l = .free) : w = true ∧ f = false

theorem Fit.all_is_universal (ps : List Fit) :
    (Fit.all ps).tri = universal true (ps.map Fit.account)

theorem declaring_only_withholds (l : Tri) (ps : List Fit)
    (h : (Fit.all (placed .yes l :: ps)).admits = true) :
    (Fit.all (placed .no l :: ps)).admits = true

theorem silent_admits_all (ps : List Fit) (h : ∀ p ∈ ps, p = .free) :
    (Fit.all ps).admits = true
```

A write is law U with the empty universe allowed (a free record is
written); `conforms` is law U with it refused. That is the only
difference between the two uses.

### Law T, said of a user's table: one definition added to `proofs/Calculus/Life.lean`

Law T (#269) is stated over `Life S`: a table `way` and a `final` with a
proof that nothing leaves a final state. Its instances are Writfold's
own. A user's table arrives as a file, so the proof cannot be asked of
the user. It is built in:

```lean
/-- A lifecycle from a table of data: the edges a file lists, those it
lists as taken only on the record, and the states it calls final. A
final state has no edge out and no state has an edge to itself, whatever
the file lists. -/
def Life.ofTable [DecidableEq S] (listed past : S → S → Bool) (final : S → Bool) : Life S where
  way s t :=
    if final s || s == t then .none
    else match listed s t, past s t with
      | true, true => .either
      | true, false => .clean
      | false, true => .past
      | false, false => .none
  final := final
  final_absorbs := by intro s t h; simp [h]
```

| Law | Doc comment | Kind |
|---|---|---|
| `Calculus.Life.ofTable_unlisted` | An edge a table does not list is never written. | new |
| `Calculus.Life.ofTable_final` | Whatever a table lists, nothing leaves a state it calls final. | `final_stays` at `ofTable` |
| `Calculus.Life.ofTable_same` | A change to the state a record has is not a change. | new |
| `Calculus.Life.ofTable_past` | An edge a table lists only as on the record is never clean. | `past_edge_never_clean` at `ofTable` |

Every law of #269 then holds of every table a file can hold, read or
misread: `off_table_refused`, `final_stays`, `kept_along`,
`past_edge_never_clean`, `clean_edge_never_past`. `ofTable` follows the
shape of `Life` and `Way` as #269 lands them.

Two theorems of `Entity.lean` are touched, with #268 and #269 on main:

- `definition_has_no_life` covers the three new definition schemas: an
  edited vocabulary file is a moved pin, never a transition.
- The asset sort's keeping becomes `rewritten` where its kind names a
  lifecycle, and `rewritten_has_table` is met by `Life.ofTable` over
  that file. Where no lifecycle is named it stays `authored`, declared
  free, as #268 registers it.

### Laws said again, with no change

- **Law R** (`Calculus.about`, `unresolved_unknown`): the kind at a
  relationship's end is a fact about a referent. An end that is not an
  asset in this KB, or an asset with no `kind`, gives `listed = unknown`.
- **Law R, one answer or a conflict:** a name has one declaration
  because the file's name is the name. Two branches that add the same
  file meet as a Git conflict. No `resolve` kernel is called; none is
  needed.
- **Law L** (`passage.pass`, #241): a `past` edge is the way past, asked
  for by naming its target state, and needs a reason.
- **3.1:** a definition is bound by its digest. Nothing here stores a
  judgment that could go stale; see "Pins".

### Kernels linked (`proofs/laws.toml`)

| Function | Implements | Link theorem | Laws |
|---|---|---|---|
| `vocab.placed` (new module `writfold_core::vocab`) | `Calculus.placed` | `placed_implements` | `silence_is_free`, `free_needs_whole`, `untyped_never_misfit`, `misfit_needs_declared` |
| `vocab.all` | `Calculus.Fit.all` | `fit_all_implements` | `Fit.all_is_universal`, `Fit.misfit_is_witness`, `Fit.free_iff_silent` |
| `vocab.admits` | `Calculus.Fit.admits` | `fit_admits_implements` | `declaring_only_withholds`, `silent_admits_all` |
| `vocab.conforms` | `Calculus.conforms` | `conforms_implements` | `silent_never_conforms`, `conforms_needs_whole`, `misfit_never_conforms` |
| `life.way_of` (in #270's `writfold_core::life`) | `Calculus.Life.ofTable` | `way_of_implements` | `ofTable_unlisted`, `ofTable_final`, `ofTable_same`, `ofTable_past` |

`vocab.Fit` is a `[[word]]` onto `Calculus.Fit` (`fitOf`, `fitOf_onto`).
Reused with no change: `account.search` (both inputs of `placed`),
`passage.pass` (#241), `life.change` (#270). `LAW_COVERAGE` gains five
judged and keeps a remainder of zero. One `[[sort]]` row is added under
`Calculus.Sort.definition` for the three schema names, with their
constants in `writfold-kb`, so `SORT_COVERAGE` keeps a remainder of
zero and no later slice touches `proofs/`.

## Proof obligations

### Kernels (#275)

```rust
// writfold_core::vocab
pub enum Fit { Free, Fits, Misfit, Untyped }
/// Law V: one word in one place.
pub fn placed(declared: Fact, listed: Fact) -> Fit;
/// A record's fit from its places.
pub fn all(places: &[Fit]) -> Fit;
/// Whether a write of a record with this fit is admitted.
pub fn admits(fit: &Fit) -> bool;
/// "Conforms", from the counts of the records judged.
pub fn conforms(fits: usize, misfits: usize, untyped: usize) -> Fact;

// writfold_core::life
/// The way of one edge of a table that is data.
pub fn way_of(final_from: bool, same: bool, listed: bool, past: bool) -> Way;
```

`Fact` is `guard::Fact` (met, unmet, unknown), the word `account::search`
returns.

`placed`:

| `declared` | `listed` | Fit |
|---|---|---|
| unmet | any | `Free` |
| unknown | any | `Untyped` |
| met | met | `Fits` |
| met | unmet | `Misfit` |
| met | unknown | `Untyped` |

`all`: `Misfit` if any place is; else `Untyped` if any is; else `Fits`
if any is; else `Free` (so the empty list is `Free`).

`conforms`: any misfit is unmet; else any untyped is unknown; else no
fit is unknown; else met.

`way_of`, first row that applies:

| `final_from` | `same` | `listed` | `past` | Way |
|---|---|---|---|---|
| true | any | any | any | `None` |
| false | true | any | any | `None` |
| false | false | true | true | `Either` |
| false | false | true | false | `Clean` |
| false | false | false | true | `Past` |
| false | false | false | false | `None` |

### Theorems

`proofs/Calculus/Vocabulary.lean` and the additions to `Life.lean`: the
laws above, each with its doc comment.

`proofs/Writfold/Conform/`: the five link theorems.

`proofs/Writfold/Vocab.lean`: `placed_spec`, `all_spec`, `admits_spec`,
`conforms_spec` (the tables); `free_only_when_undeclared` (`placed d l =
Free` gives `d = Unmet`); `misfit_never_admitted`;
`untyped_never_admitted`; `empty_never_conforms` (`conforms 0 0 0 ≠
Met`). `proofs/Writfold/Life.lean` gains `way_of_spec`,
`final_never_leaves` (`way_of true s l p = None`) and
`unlisted_unwritten`.

### Mutants

| Mutant | Breaks |
|---|---|
| `silence-closes`: `placed(Unmet, Unmet) = Misfit` | `placed_spec`, `placed_implements` |
| `unread-frees`: `placed(Unknown, _) = Free` | `free_only_when_undeclared`, `placed_implements` |
| `untyped-is-misfit`: `placed(Met, Unknown) = Misfit` | `placed_spec`, `placed_implements` |
| `untyped-fits`: `placed(Met, Unknown) = Fits` | `placed_spec`, `placed_implements` |
| `all-first-wins`: `all` returns its first place | `all_spec`, `fit_all_implements` |
| `all-untyped-beats-misfit`: an untyped place hides a misfit | `all_spec`, `fit_all_implements` |
| `untyped-admits`: `admits(Untyped) = true` | `untyped_never_admitted`, `fit_admits_implements` |
| `empty-conforms`: `conforms(0, 0, 0) = Met` | `empty_never_conforms`, `conforms_implements` |
| `conforms-ignores-untyped` | `conforms_spec`, `conforms_implements` |
| `final-leaves`: `way_of(true, false, true, false) = Clean` | `final_never_leaves`, `way_of_implements` |
| `unlisted-clean`: `way_of(false, false, false, false) = Clean` | `unlisted_unwritten`, `way_of_implements` |
| `same-written`: `way_of(false, true, true, false) = Clean` | `way_of_spec`, `way_of_implements` |

### Model

None. There is no new protocol:

- The definitions are files that are read.
- `record link` and `record asset` are create-new writes, which
  `spec/KbWrite.tla` models (`CreateNewNeverOverwrites`).
- `status --set` on an asset is a replace of one file against an
  expected digest. #270 confirms `KbWrite.tla` covers that path, or adds
  the action; this RFC depends on that and adds none.
- Two clones that set one asset's word differently meet as a Git
  conflict on one line of one file.

### Tested and unproved

- Reading the three schemas with the shared TOML subset reader
  (`defs::Check`): golden diagnostics per fault, and every `toml` block
  of the guide parsed by `guide_toml.rs`.
- The `a -> b` micro-syntax of `edges` and `past`.
- Finding a place's two words: listing a directory, string membership,
  the index lookup of an end's kind. A property test: `placed` is given
  `search(whole, found)` for both words and nothing else.
- The built-in lists as data: the three constants that exist today
  (`verbs/mod.rs:37`, `write/record.rs:23`, `:35`) passed to the same
  kernel. Every existing fixture is byte-identical.
- The edit of one JSON value in place (every other byte kept), and the
  `writfold_change` key.
- Git reads for `--since REV`.
- Rows, the `vocab:` line, the trailer, the `identity=` digest, JSON.
- "Removing this check fails a test" for each call of `vocab::placed`,
  `vocab::all`, `vocab::admits`, `vocab::conforms`, `life::way_of`.

### Referents, universes, sites

| Word | Referent (chosen by) | Universe | Remainder printed as |
|---|---|---|---|
| `!vocab=misfit` | one record's places against the declaration each names (the file whose name is the word; one file per name) | the record's places | `!vocab=untyped` on the row |
| `conforms` | the assets and relationships of the KB as the session reads them (the verb) | every asset and relationship record | `untyped=N` on the trailer; a record that does not parse counts as untyped and is listed as unreadable, as today |
| no flag (free) | the listing of one vocabulary directory | every `.toml` file there | a file that does not read makes the place `untyped`, with `kb lint` named |
| `!vocab=off-table` | the record's state word at REV and now (REV in this clone, law R) | every asset and relationship whose word differs | `untyped (history-not-local)` |
| `kind=` at an end | the asset the relationship's `from` or `to` names (`query::record`) | that record's `kind` | `!vocab=untyped`, the end named |

Sites: `record link`, `record asset`, `status --set` and the catalog
plan. Each refuses on `misfit` and on `untyped`. With no vocabulary each
is open by the declared exemption (`silent_admits_all`), as law L's "no
policy" is.

## Summary

1. **Three definition schemas** under `.writfold/vocabulary/`: an asset
   kind, a relation, a lifecycle. Flat TOML, one file per name.
2. **Law V.** A word in a declared place fits or is a misfit; in an
   undeclared place it is free; when it cannot be told it is untyped.
   One kernel for kinds, relation types, the kinds at a relation's ends,
   state words and required keys.
3. **Law T over data.** `Life.ofTable` makes every table a file can hold
   a lifecycle. `status --set` writes an asset's or a relationship's
   word along it, through the kernels of #241 and #270.
4. **Reads flag, writes refuse.** `find`, `context` and the rest show
   and flag. `record link`, `record asset`, `status --set` and a catalog
   patch refuse.
5. **Opt-in.** No file, no change: a theorem and a byte-identical test.

What does not change: the asset and relationship formats (one optional
namespaced key is added by one verb), every citation token, every
existing schema name, the catalog kernel and its proofs, and the rule
that a decision is a kernel linked to a law. No standard's machinery is
adopted.

## Motivation

Checked on `main@c28e904a`:

- An asset's `kind` is read by nothing. `parse/json.rs` keeps it in
  `extra`; `context` prints it.
- `record link` takes ten types (`write/record.rs:23`) and refuses the
  rest. A team that has `hosts` or `owns-contract` writes the JSON by
  hand, and no verb then checks it. Reads take any type and flag none.
- An asset's `lifecycle` and a relationship's `status` have built-in
  lists (`verbs/mod.rs:37`). A word outside one is flagged
  `vocab=unknown`. That flag and `record link`'s refusal are decisions
  made in `writfold-kb`, outside the kernel.
- `status --set` refuses an asset ("does not write asset records in
  v1"). #268 registers the word as authored, with no table.
- A catalog copies `kind` and `lifecycle` from a team's JSON with no
  check (`catalog/decl.rs:15`).
- There is no `record asset`. An agent that finds a new service writes
  JSON by hand.
- #255 asked for user-defined kinds and relation types with endpoint
  checks, and was closed for proposing RDF and SHACL. Its first three
  acceptance lines are met here: define a kind and a relationship,
  author instances, reject a missing property or a wrong endpoint type.

## Behaviour

Output below is illustrative; the wiring issues fix the bytes.

### The files

```toml
# .writfold/vocabulary/kinds/service.toml
schema = "writfold-asset-kind/1"
kind = "service"
description = "A deployed process with an owner and an API"
lifecycle = "service"
required = ["owner", "locator"]
```

```toml
# .writfold/vocabulary/relations/hosts.toml
schema = "writfold-relation/1"
relation = "hosts"
description = "The cluster a service or a database runs on"
from = ["cluster"]
to = ["service", "database"]
```

```toml
# .writfold/vocabulary/lifecycles/service.toml
schema = "writfold-lifecycle/1"
lifecycle = "service"
states = ["planned", "active", "deprecated", "retired"]
edges = ["planned -> active", "active -> deprecated", "deprecated -> active", "deprecated -> retired"]
past = ["active -> retired"]
final = ["retired"]
```

| Schema | Keys | Faults `kb lint` reports |
|---|---|---|
| `writfold-asset-kind/1` | `kind` (the file's name, a slug), `description`, optional `lifecycle`, optional `required` | an unknown key; `kind` that is not the file's name; a `lifecycle` with no file; a `required` key twice |
| `writfold-relation/1` | `relation` (the file's name), `description`, optional `from`, `to`, optional `lifecycle` | a `from` or `to` kind with no file; an empty list (write no key for "any") |
| `writfold-lifecycle/1` | `lifecycle` (the file's name), `states`, `edges`, optional `past`, `final` | a state twice; an edge that names no state, or the same state twice; an edge out of a final state (`life.final-leaves`: the kernel would never take it) |

Rules:

- **KB root only.** A code repository's `.writfold/` is not read for a
  vocabulary, as for `.writfold/sources/`.
- **A place is closed by its first declaration.** One file under
  `kinds/` and every asset's kind is judged. One file under `relations/`
  and every relationship's type is judged against the declared types
  and the ten built-in ones, which stay listed with any kind at either
  end. A file named for a built-in type types that type.
- **State words.** A kind or a relation that names a lifecycle takes its
  `states`. One that does not keeps the built-in words.
- **`required`** is presence of a non-empty value. No types.
- **An edge in both `edges` and `past`** is taken either way (law T's
  `either`).

### Reading

```text
$ writfold kb context harbor-db
asset harbor-db [active] Harbor ledger database @inventory/assets/harbor-db.json:8
  field: kind=database
relationship rel:hosts__harbor-db__harbor-api [explicit] harbor-db hosts harbor-api @inventory/relationships/hosts__harbor-db__harbor-api.json:3 !vocab=misfit
  vocab: from harbor-db is a database; hosts takes from = cluster @.writfold/vocabulary/relations/hosts.toml:4
…
```

- Flags: `vocab=misfit`, `vocab=untyped`. `vocab=unknown` keeps its
  spelling and its meaning (a state word outside its list) and now reads
  the declared lifecycle's states when the kind names one.
- A flagged row carries one `vocab:` line per place that is not `fits`,
  citing the declaration's file and line. With `--json`, the row's
  `vocab` key holds `fit`, `place`, `word`, `path`, `line`.
- No row is added, dropped or reordered. No exit code changes. Ranks and
  `find --eval` do not change.

```text
$ writfold kb vocab
kind service [declared] A deployed process with an owner and an API assets=12 lifecycle=service required=owner,locator @.writfold/vocabulary/kinds/service.toml:2
kind cluster [declared] Where things run assets=2 @.writfold/vocabulary/kinds/cluster.toml:2
relation hosts [declared] cluster -> service|database links=9 @.writfold/vocabulary/relations/hosts.toml:2
relation depends-on [built-in] any -> any links=21
lifecycle service [declared] 4 states, 5 changes, final: retired @.writfold/vocabulary/lifecycles/service.toml:2
# coverage=complete kinds=4 relations=1+10 lifecycles=1 identity=3f9c1a2b77e0 kb=4ba5227faf95
$ writfold kb vocab check
asset tide-dashboard [active] Tide dashboard @inventory/assets/tide-dashboard.json:3 !vocab=misfit
  vocab: kind "dashboard" is not declared (cluster, database, service, team) @.writfold/vocabulary/kinds
relationship rel:owned-by__quay-worker__team-quay [explicit] quay-worker owned-by team-quay @inventory/relationships/owned-by__quay-worker__team-quay.json:3 !vocab=untyped
  vocab: to team-quay is not an asset in this KB, so its kind cannot be told @.writfold/vocabulary/relations/owned-by.toml:5
# vocabulary=misfit judged=40 fits=39 misfit=1 untyped=1 free=0 identity=3f9c1a2b77e0 kb=4ba5227faf95
```

- `kb vocab`: exit 0. With no vocabulary: `answer=unknown
  reason=no-vocabulary`, exit 2, as `kb policy` answers with no policy.
- `kb vocab check`: `vocabulary=conforms` exit 0; `misfit` or `unknown`
  exit 2; a definition that does not read, exit 3 naming the file. It
  lists every record that is not `fits` or `free`.
- `kb check` gains a `check vocabulary` row when a vocabulary is
  declared. A KB without one reads as before.

### Writing

```text
$ writfold kb record link hosts harbor-db harbor-api
writfold kb: refused: hosts takes from = cluster, and harbor-db is a database (.writfold/vocabulary/relations/hosts.toml:4)
$ writfold kb record link hosts dock-1 harbor-api
relationship rel:hosts__dock-1__harbor-api [explicit] dock-1 hosts harbor-api @inventory/relationships/hosts__dock-1__harbor-api.json:3
$ writfold kb record asset dock-2 --kind cluster --name "Dock 2"
asset dock-2 [active] Dock 2 @inventory/assets/dock-2.json:5
$ writfold kb record asset tide-2 --kind dashboard --name "Tide 2"
writfold kb: refused: kind "dashboard" is not declared (cluster, database, service, team); add .writfold/vocabulary/kinds/dashboard.toml or use a declared kind
```

- `record link TYPE`: the list is the built-in types and the declared
  ones. An end whose kind is not listed, or cannot be told, is refused
  (exit 3). `--status` takes the relation's lifecycle states when it
  names one.
- `record asset ID --kind K --name TEXT [--owner] [--lifecycle]
  [--locator] [--projects] [--aliases] [--notes]` (new): one create-new
  `inventory/assets/<id>.json` in the shape the KB's assets have. With
  no `--lifecycle` it writes the first of the lifecycle's `states`, or
  `active` without one. It refuses an undeclared kind, a missing
  required key and a state outside the list.
- `catalog check` and `catalog diff`: each wanted row's kind, required
  keys and state word are judged. A row that does not fit is a fault of
  the input, as a field of the wrong type is today: the plan is invalid,
  exit 3, and no patch is printed.

### Changing a state

```text
$ writfold kb status harbor-api --set retired
writfold kb: refused: active -> retired is taken only on the record: add --note TEXT [--by WHO] (.writfold/vocabulary/lifecycles/service.toml:5)
$ writfold kb status harbor-api --set planned
writfold kb: refused: active -> planned is not a change lifecycle service lists; from active: deprecated, retired (on the record) (.writfold/vocabulary/lifecycles/service.toml:4)
$ writfold kb status harbor-api --set retired --note "the vendor shut the API down" --by tarek
asset harbor-api [retired] Harbor billing API lifecycle: active -> retired on the record: the vendor shut the API down @inventory/assets/harbor-api.json:10
```

- `status ID --set WORD` writes an asset's `lifecycle` or a
  relationship's `status` when its kind or relation names a lifecycle.
  The answer is `life::change(way_of(…), passage::pass(none, past,
  reasoned))`: an `edges` edge is clean; a `past` edge needs `--note`
  and is a change on the record; an edge in both lists is taken either
  way; any other is refused, and the refusal lists the changes the table
  has from the present state.
- `--note` and `--by` go with an edge listed in `past`. On an edge
  listed only in `edges` they are a usage error, as `--commit` is off a
  decision: a clean edge has no way past to give a reason for
  (`clean_edge_never_past`).
- A change on the record writes, beside the word, `"writfold_change":
  {"from", "to", "at", "note", "by"}`. A later clean change leaves that
  key as it is. So the file holds the last change made on the record;
  earlier ones are in Git history.
- `--set` to the word the record has writes nothing: exit 0, `already
  retired`.
- Refused as today: a record whose kind names no lifecycle, and a record
  a catalog manages (its input is its authority).

```text
$ writfold kb vocab check --since origin/main
asset chiller [active] Glycol chiller @inventory/assets/chiller.json:6 !vocab=off-table
  vocab: retired -> active since origin/main; retired is final in lifecycle equipment @.writfold/vocabulary/lifecycles/equipment.toml:6
```

- `--since REV` adds one judgment: for each asset and relationship whose
  state word differs between REV and the work tree, the way of that
  edge. `none` is `!vocab=off-table`. A `past` edge with no
  `writfold_change` for it is `!vocab=off-table` too. A REV that is not
  in this clone makes those rows `untyped`.
- This is how a hand edit or a catalog patch is seen. Neither is ever
  refused.

### What an existing setup can notice

- After #275: nothing. The proofs gate's two coverage lines count five
  more functions and three more schema names.
- After #276 to #279, with no file under `.writfold/vocabulary/`: two new
  verbs exist (`kb vocab`, `record asset`); nothing else differs.
- With a vocabulary: the flags, the `check vocabulary` row, the
  refusals above, and `status --set` writing an asset or a relationship.

## Design

### Where a place's two words come from

| Place | `declared` | `listed` |
|---|---|---|
| asset `kind` | `search(kinds/ read whole, a file is there)` | `search(kinds/ read whole, <kind>.toml read)`; unknown when the asset has no `kind` |
| relationship `type` | `search(relations/ read whole, a file is there)` | met for a built-in type; else `search(…, <type>.toml read)` |
| kind at `from`, `to` | met when the relation's file has the key | met or unmet by membership; unknown when the end is not an asset here or has no `kind` |
| state word | met | membership in the lifecycle's `states`, or in the built-in list; unknown when the named lifecycle does not read |
| required key | met when the kind lists it | met when the record carries a non-empty value |

A directory "read whole" means it was listed and every `.toml` in it
parsed. One broken file under `kinds/` leaves the declared kinds that
did read as `fits` and every other kind `untyped`, not a misfit and not
free.

### The built-in lists are data

`vocabulary(kind)` in `verbs/mod.rs` and `LINK_TYPES`, `LINK_STATES` in
`write/record.rs` stay as constants and become the lists handed to
`vocab::placed` when no declaration replaces them. The asymmetry of
today is kept exactly: with no file under `relations/`, a read judges no
type (the place is undeclared) and `record link` still takes only the
ten (its own list). The acceptance test is byte equality on every
existing fixture.

### One writer per word

| Record | Who writes its state word |
|---|---|
| a hand-written asset or relationship, no lifecycle named | a person |
| the same, lifecycle named | `status --set`, or a person (seen by `--since`) |
| a catalog-managed asset | the catalog's input (seen by `--since`) |

A table is enforced where Writfold writes. `catalog check` judges a
row's words, not the change from the record it would replace: a team's
inventory is that record's authority, and a refused patch would leave no
way to take a `past` edge.

### Pins

- A definition has no life. An edited vocabulary file is a moved pin.
- A fit is derived on every read from files of the commit the trailer
  names (`kb=`). Nothing is stored, so nothing is stale.
- `kb vocab` prints `identity=`: SHA-256 over the sorted
  `<schema>\t<name>\t<file digest>` lines. It joins `kb policy`'s
  `identity=` as one line; a KB without a vocabulary keeps the identity
  it had.
- A judgment that is recorded is a gate receipt. A gate whose command is
  `writfold kb vocab check` and whose `scope` covers
  `.writfold/vocabulary/**` and `inventory/**` reads stale when either
  moves. That is the recipe of #279 and needs nothing new.
- A record a new vocabulary rejects is flagged and counted. It is not
  set aside: `read_never_set_aside` (law U) says a member that was read
  and judged cannot be. The ways out are Git text: fix the record, or
  change the declaration in a reviewed commit.

### The register

```toml
[[sort]]
sort = "Calculus.Sort.definition"
schema = ["writfold-asset-kind/1", "writfold-relation/1", "writfold-lifecycle/1"]
rust = ["writfold_kb::vocab::Kind", "writfold_kb::vocab::Relation", "writfold_kb::vocab::Lifecycle"]
prov = "prov:Plan; a kind is a skos:Concept of the team's scheme"
```

User kinds add no constructor to `Calculus.Sort` and no row: they are
values inside the row that holds the KB kind `asset`. That row's note
gains "its state word is rewritten along `Life.ofTable` where its kind
names a lifecycle".

### Names from standards (a mapping, read by no verb)

| Writfold | Name taken | Not taken |
|---|---|---|
| the files under `.writfold/vocabulary/` | `skos:ConceptScheme` | concept scheme files |
| a kind; its `description` | `skos:Concept`; `skos:definition` | `rdfs:Class` with inference; `skos:broader` (no subkinds) |
| an asset's `name`, `aliases` | `skos:prefLabel`, `skos:altLabel` (#24) | |
| an asset of any kind | `prov:Entity`; a kind a team uses for people is `prov:Agent` in an export only | a second sort |
| a relation's `from`, `to` | the names `rdfs:domain`, `rdfs:range` | their meaning: RDFS infers a type from them, Writfold checks one |
| a relationship record with `evidence` | a qualified relation (`prov:Influence`'s pattern) | |
| `owned-by`; `produces`, `consumes` | `prov:wasAttributedTo`; the inverses of `prov:wasGeneratedBy`, `prov:used` | the other built-in types have no PROV term |
| a lifecycle's states | `skos:Concept`s of a scheme of their own | no standard supplies the transitions (SCXML was declined) |

An export (#273) would read this table. Nothing here waits for it.

### Module shape

`crates/writfold-kb/src/vocab/`: `decl.rs` (three readers on
`defs::Check`), `places.rs` (a record's places as kernel facts),
`check.rs` (`kb vocab`, `vocab check`, `--since`), `render.rs`. Flags
are added in `verbs::record_row`, the one place rows get them. Each
module stays under the 250-line budget.

### Not built, each with the law it would use

| Left out | Law when taken up |
|---|---|
| Subkinds (`is_a`) | membership becomes reachability; needs an acyclicity check per file |
| Cardinality (`at most one owner`) | law R (`resolve`: several that disagree) |
| A required relation (`every service is owned`) | law U (`universal`; absence needs the whole) |
| Field types and enumerations | a validator choice, with #146 |
| Kind aliases, labels in `find` | #24, with SKOS's label names |
| Requirements on an edge (`deprecated -> retired` needs a gate) | law L's `policy`, already an argument of `pass` |
| Listing assets by kind in `find` | none: a filter |
| New record kinds | a constructor of `Calculus.Sort`; not planned |

## Compatibility and reversibility

- **Formats.** Asset and relationship files are unchanged. A
  relationship with a declared type is the file a hand-written one is
  today. `writfold_change` is a namespaced key beside
  `writfold_catalog`; unknown keys are kept and shown. Not checked: the
  private prototype's validator against that key (owner question 2).
- **An older binary** does not read `.writfold/vocabulary/`: it flags
  nothing and `record link` takes its ten types. Expected, not run:
  that an older `kb lint` skips a directory it does not list.
- **A newer binary, no vocabulary:** as today.
- **Adding a key later** (`past` to a `/1` lifecycle, say) is refused by
  a binary that predates it, which makes that file unread and its places
  untyped. Roll the binary out first.
- **Reverting:** delete the directory. Records keep their words;
  `writfold_change` keys stay as unknown keys.

## Alternatives

- **RDF, Turtle and a SHACL checker** (#255, draft PR #260). Declined on
  30 November with reasons in the entity-specification RFC.
- **One file, `[[kind]]` and `[[relation]]` tables.** Reads like a
  schema. It needs tables in the shared reader, a rule for a name given
  twice, and it conflicts on every concurrent append. One file per name
  needs none of the three.
- **`.writfold/kinds/`.** `.writfold/sources/` already declares kinds
  (of citations). One root also gives one meaning to "no vocabulary" and
  one glob for a gate.
- **A law and a kernel per knob** (relation typing, required keys, state
  words). Each is `placed` with other inputs. One law, one function.
- **No new law: call `universal` directly.** Possible for a record's
  fit. It would leave "silence is free" and "an unread declaration
  never frees" as facts about how a caller builds a list, proved
  nowhere. `placed` is where they are stated.
- **Open by default, `strict = true` to close.** A second mode to prove
  and explain. A flag on a read costs nobody anything; closing on the
  first declaration is the one rule.
- **Declared relations replace the built-in ten.** Adding one relation
  would turn every `depends-on` into a misfit.
- **Enforce the table in `catalog check`.** See "One writer per word".
- **Set aside a misfit on the record.** Law U forbids it for a member
  that was read.
- **Store the fit in the index.** A derived value with the vocabulary as
  a second input: a second thing to refresh. It is computed for the rows
  shown.
- **Clean edges only, no `past`.** Smaller: no `writfold_change`. It
  leaves a team one way to take an exception, which is to edit the JSON
  by hand. Owner question 2.
- **Do nothing.** A team's own relation types stay outside every verb.

## Evidence and tests

- Proofs gate: drift, `lake build`, axiom audit, the twelve mutants;
  `LAW_COVERAGE` and `SORT_COVERAGE` at remainder zero; one claims run.
- `fixtures/kb/vocabulary-example/`: the files `kb init --example
  vocabulary` writes, with assets and relationships that fit, that do
  not, and that cannot be told.
- Unit: every fixture without a vocabulary byte-identical for `find`,
  `context`, `brief`, `impact`, `record link`, `status`, `catalog`;
  each fault of each schema; each place's free, fits, misfit and untyped
  case; a broken file under `kinds/` never frees a kind; `record link`
  and `record asset` refusals; the JSON edit keeps every other byte;
  kill tests of the `status --set` write as for every write plan;
  `--since` with a REV that is not local.
- `find`'s latency fixture with and without a vocabulary: no file is
  read for one when the directory is absent.
- Quality and unit gates on `main` before each push.

## Rollout

1. **#275, first.** `Vocabulary.lean`, `Life.ofTable`, `vocab.rs`,
   `life::way_of`, links, mutants, the `[[sort]]` row with the three
   schema-name constants; one claims run. Needs #268, #269, #270 on
   main.
2. **#276.** The three readers, `kb lint`, `kb vocab`, `vocab check`,
   flags on reads, the `kb check` row. No file under
   `crates/writfold-core/` or `proofs/` from here on.
3. **#277.** `record link`, `record asset`, catalogs.
4. **#278.** `status --set` on assets and relationships, `--since REV`.
   Needs #241's `passage.pass`. If it leaves the milestone, `way_of`
   and its link go with it.
5. **#279.** `docs/guide/vocabulary.md`, `kb init --example vocabulary`,
   the gate recipe, `kb-layout.md`, `assets.md`, `catalogs.md`,
   `changes.md`, `json.md`.
6. **Later, #280:** the table under "Not built".

## Unresolved questions

1. **Owner, for review:** a place is closed by its first declaration.
   *Default: built so; built-in relation types stay listed.*
2. **Owner, for review:** `past` edges and the `writfold_change` key in
   inventory JSON. *Default: built. The alternative is clean edges only
   and no new key.*
3. **Owner, for review:** `record asset` as a new verb. *Default: built,
   last in #277, droppable.*
4. **Owner, for review:** v0.6.0-dev.42 after dev.41, as children of
   #259 that do not gate stable v0.6.0. *Default: so. The typing half
   needs nothing unlanded and could move ahead of dev.39 at the cost of
   a second claims run.*
5. The verb's name, `kb vocab`. *Default: as written.*
6. Whether the vocabulary joins `kb policy`'s `identity=`. *Default:
   yes, as stores and declared repositories do.*

## Decision log

- 2026-11-30: drafted on the owner's request of the same day ("we need
  to allow users to express entities and relationships; TOML is fine"),
  after the grooming of #259 and the decline of #255, on an inventory of
  `main@c28e904a`. Accepted under the owner's standing acceptance of 21
  November 2026, with these decisions for the owner to amend in #274:
  1. Vocabulary definitions are flat TOML under `.writfold/vocabulary/`,
     one file per name, KB root only. Instances stay asset and
     relationship files.
  2. User kinds are values of an asset's `kind`, not record kinds and
     not sorts. New record kinds are not planned.
  3. One new law, V, built on law U; law T gains `Life.ofTable`. No
     kernel per knob.
  4. Reads flag and writes refuse. A rejected record is never rewritten
     and never set aside.
  5. A table is enforced at `status --set`; hand edits and catalog
     patches are seen by `vocab check --since`.
  6. Not built: subkinds, cardinality, field types, kind aliases,
     requirements on edges, inference of any sort.
- 2026-12-02: implemented, marked complete. #275 to #279 landed and are
  closed, released in v0.6.0-dev.42 (1 December): law V and `Life.ofTable`
  (#275), the three definition schemas, `kb lint`, `kb vocab` and
  `vocab check` (#276), `record link`, `record asset` and catalog rows under
  a vocabulary (#277), `status --set` along a lifecycle with
  `writfold_change` and `vocab check --since` (#278), and the guide, the
  `kb init --example vocabulary` example and a vocabulary gate recipe
  (#279). One kernel was added beyond the spec, `vocab::absent` (a helper of
  `all`, declared out in `proofs/laws.toml`, with a claim for its total
  theorem). Decision 6 is superseded in part by the
  [vocabulary-expressiveness RFC](2026-12-01-vocabulary-expressiveness.md),
  which builds subkinds, field types and cardinality; kind aliases (#24) and
  inference stay unbuilt.
