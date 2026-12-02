---
rfc: "2026-12-02-vocabulary-grammar-and-well-formedness"
title: "The vocabulary's grammar, its well-formedness and what a record means against it"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-02
issue: "https://github.com/writfold-dev/writfold/issues/300"
milestone: "v0.6.0-dev.47"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The vocabulary's grammar, its well-formedness and what a record means against it

Rungs 1 and 2 of the [ontology ladder](2026-12-02-ontology-ladder.md), and
the semantics of rung 3. The
[user vocabulary](2026-11-30-user-vocabulary.md) and
[vocabulary expressiveness](2026-12-01-vocabulary-expressiveness.md) RFCs
say what a team may declare and give each decision a kernel. Neither says
what the whole thing is: there is no grammar of the files, no model of a
whole vocabulary, no statement of when one is well formed, and no single
definition of "this record fits". This RFC adds those four, and no new
verb, key or kernel.

The grammar itself is the reference page
[`docs/writfold/vocabulary-grammar.md`](../writfold/vocabulary-grammar.md);
it is not repeated here. The keys and their laws are in the two RFCs above
and are not restated.

## Proof obligations (calculus first)

These are obligations. The Lean below is a sketch and was not compiled;
the names are what the claims run must produce.

- **Kernel:** none. `WF` and `check` are a specification in
  `proofs/Calculus/`; no function is translated, so no `[[law]]` link in
  `proofs/laws.toml` is due. The Rust sema passes
  ([#291](https://github.com/writfold-dev/writfold/issues/291)) report and
  never decide, so they stay tested, as the expressiveness RFC already
  says. The kernels that do decide (`vocab::placed`, `all`, `conforms`,
  `life::way_of`, and the planned `vocab::is_a`, `typed`, `counted`,
  `resolve::scoped`, `passage::pass_named`) are unchanged.
- **Theorems** ([#300](https://github.com/writfold-dev/writfold/issues/300),
  `proofs/Calculus/Ontology.lean`):
  - `check_sound`: `check v = [] → WF v`.
  - `check_complete`: `WF v → check v = []`.
  - `check_witness`: `f ∈ check v → f.Holds v`; no false positive.
  - `climb_fuel_enough` (stretch): under `names_unique` and
    `parents_declared`, a chain that reaches a root does so within
    `v.kinds.length` steps. `proofs/Calculus/` imports no Mathlib, so the
    pigeonhole argument is by hand.
- **Theorems** ([#301](https://github.com/writfold-dev/writfold/issues/301),
  `proofs/Calculus/Instance.lean`):
  - `Fit.fits_iff`: `Fit.all ps = .fits ↔ .misfit ∉ ps ∧ .untyped ∉ ps ∧ .fits ∈ ps`.
  - `wf_decides`: under `WF v`, with the vocabulary read whole and a
    record that read and is *closed*, `fit v kb a ≠ .untyped`.
  - `subkind_accepted`: under `WF v`, for a declared kind `k`,
    `isA v.up v.kinds.length (· ∈ ks) k.name = .yes ↔ ∃ a ∈ ks, Reaches v.up k.name a`.
  - `ancestor_speaks`: a key an ancestor requires is among the record's
    places.
- **Mutants (core):** `cycle-is-wf`, `undeclared-parent-ok` and
  `final-leaves-ok` break `check_sound`; `extra-fault` breaks
  `check_complete` and `check_witness`; `fits-with-untyped` breaks
  `Fit.fits_iff`; `own-kind-only` breaks `ancestor_speaks`.
- **Tested and unproved:** the reader (golden diagnostics; the grammar
  corpus and differential test of
  [#303](https://github.com/writfold-dev/writfold/issues/303)); the schema
  readers (a golden diagnostic per fault); interning names; the sema
  passes, held to `check` by case parity
  ([#302](https://github.com/writfold-dev/writfold/issues/302)); finding a
  record's words in SQLite and raw JSON.
- **Referent:** a diagnostic is about the span it prints, in the file it
  names. A reference inside a vocabulary file is resolved by
  `resolve::scoped` ([#298](https://github.com/writfold-dev/writfold/issues/298)),
  never by listing order.
- **Universe:** the three vocabulary directories. A file that did not read
  is the remainder, printed by `kb lint` and counted in `kb vocab check`
  (exit 3); it makes a directory not whole, so no "none" is said of it.
- **Site:** `kb lint`. It reports and never changes what a read flags or a
  write refuses. A vocabulary that is not well formed leaves the affected
  places untyped at the deciding sites; it never frees one and never makes
  a misfit.

### Why a tested sema is safe

No kernel assumes `WF`. Each holds for any table:
`untyped_never_misfit`, `Life.ofTable_final`, `Life.ofTable_same`
(shipped), and `cycle_never_no`, `unread_never_no` and
`miscounted_never_clean` (#292, #294). A sema pass that misses a mistake
costs a worse message, not a wrong answer. `WF` buys the converse: with a
well-formed vocabulary, read whole, a closed record is decided
(`wf_decides`).

## Motivation

Three concrete gaps, found by reading the code at `main` `0e069a97`:

1. **The reader claims more than it does.** `defs/toml.rs` says "every
   file in the subset is valid TOML". Four inputs it accepts are not:
   a lone carriage return (`Cursor::space` and `multi_body` in
   `defs/lex.rs`); a control character in a comment (`Cursor::blank`);
   a sign in a unicode escape (`"\u+041"` reads as `A`, since
   `u32::from_str_radix` takes a leading `+`); and a block string closed
   by one or two quotes when the file ends there (`a = """abc"` reads
   as `abc`, since `multi_body` compares at most three characters and
   takes fewer). Each was confirmed by running the reader. Nobody could
   see this without a grammar to compare with.
2. **Well-formedness is spread over three files** (`vocab/decl.rs`,
   `vocab/decl_life.rs`, `defs/lint_vocab.rs`), with no one list of what
   is checked. With subkinds, fields, counts, `[needs]` and
   namespaces arriving in dev.44 to dev.46 the list doubles, and one gap
   is already there: a state twice in `final` is not reported.
3. **"Fits" has no single definition.** The guide says "a record's
   judgment is its worst place"; which places a record has is in
   `vocab/places.rs` and `places_rel.rs` only. Queries, citations and
   guardrails over the vocabulary (the other three RFCs) all need to say
   "the records of kind K" and "this record fits", and need one meaning.

## Behaviour

Nothing a user runs changes in this RFC. What an existing setup can notice
arrives with the issues it cross-references:

- `kb lint` gains diagnostics (#291); the table below fixes their codes.
- If [#290](https://github.com/writfold-dev/writfold/issues/290) refuses
  the four reader inputs above, a file that held one becomes unread. That
  is a `changes.md` entry for #290.
- A state twice in `final` becomes `value.twice`.

## Design

### Concrete syntax

The [reference page](../writfold/vocabulary-grammar.md) gives the grammar
in three layers: L0, the TOML subset; L1, names; L2, the three files; then
the records, the citation and query strings and the normal form. Decisions
recorded here:

- **Notation: W3C EBNF.** It has character classes and `* + ?`, so each
  lexical production is the byte test in the code (`[a-z0-9-]` is
  `is_slug`). ISO 14977 has no classes and would triple the lexical layer.
- **The grammar is checked, not generated.** The reader is hand-written
  with recovery, which a generated parser would lose.
- **Shipped and planned are separate blocks.** A planned block is preceded
  by `<!-- planned -->`, the guide's marker, and the test of #303 requires
  the shipped binary to refuse it.

### The core model

`proofs/Calculus/Ontology.lean`, namespace `Calculus.Ontology`. Built-in
relation types and built-in state lists stay data handed to the same
kernels.

```lean
abbrev Name := String                       -- qualified: "ns/short"; root: "short"
structure FieldDecl where
  key : String
  shape : Shape                             -- Kinds.lean (#292)
  words : List String := []                 -- the enum, for .oneOf
structure KindDecl where
  name : Name
  parent : Option Name := none
  lifecycle : Option Name := none
  required : List String := []
  fields : List FieldDecl := []
structure RelationDecl where
  name : Name
  src dst : Option (List Name) := none      -- from / to; none = any kind
  each : Option Ask := none                 -- #293
  lifecycle : Option Name := none
structure LifeDecl where
  name : Name
  states : List String
  edges : List (String × String)
  past : List (String × String) := []
  final : List String := []
  needs : List ((String × String) × List String) := []
structure Vocabulary where
  kinds : List KindDecl
  relations : List RelationDecl
  lifecycles : List LifeDecl

def Vocabulary.up (v : Vocabulary) (k : Name) : Up Name :=
  match v.kinds.find? (·.name = k) with
  | none => .unread
  | some d => match d.parent with | none => .root | some p => .parent p
def LifeDecl.life (l : LifeDecl) : Life String :=
  Life.ofTable (fun s t => decide ((s, t) ∈ l.edges)) (fun s t => decide ((s, t) ∈ l.past))
    (fun s => decide (s ∈ l.final))
```

A name with no declaration climbs to `.unread`, never to `.root`: an
undeclared parent can leave a place untyped and cannot make a "no".

### Well-formedness

```lean
structure WF (v : Vocabulary) : Prop where
  names_unique     : (v.kinds.map (·.name)).Nodup ∧ (v.relations.map (·.name)).Nodup
                       ∧ (v.lifecycles.map (·.name)).Nodup
  parents_declared : ∀ k ∈ v.kinds, ∀ p, k.parent = some p → p ∈ v.kinds.map (·.name)
  chains_whole     : ∀ k ∈ v.kinds, (climb v.up v.kinds.length k.name).2 = true
  lives_declared   : -- every lifecycle a kind or a relation names is in v.lifecycles
  ends_declared    : -- each given from/to is non-empty, Nodup and names declared kinds
  fields_sound     : -- keys Nodup; .int (some lo) (some hi) → lo ≤ hi; .oneOf → words ≠ [] ∧ Nodup
  one_lifecycle    : -- a kind and its ancestors never name two different lifecycles
  lives_sound      : -- states ≠ [] ∧ Nodup; each edge/past pair joins two distinct states and
                     -- does not leave a final one; no pair twice in a list; final ⊆ states ∧ Nodup;
                     -- each needs key ∈ edges ++ past, with a non-empty list
```

`chains_whole` defines "no cycle" by the fuel-bounded climb, as the
expressiveness RFC does. A chain of `m` parent links needs `m + 1` units of
fuel, and a chain through distinct declared kinds has at most
`kinds.length - 1` links, which is what `climb_fuel_enough` says.

**One code per clause.** Severity is error unless said. Function names are
at `main` `0e069a97`.

| Clause | Code | Where | Status |
|---|---|---|---|
| L0 syntax | `syntax.*` | `defs/toml.rs`, `lex.rs`, `array.rs` | shipped; tables #290 |
| closed keys, their types, required keys | `key.unknown`, `key.type`, `key.missing`, `key.twice`, `key.range` | `decl::kind`, `decl::relation`, `decl_life::lifecycle` | shipped |
| a schema's top-level key written inside a table | `key.not-here` | reader | suggested for #290 |
| the name is a slug and the file's stem | `value.form`, `file.name` | `Check::named`, `defs/closed.rs` | shipped |
| `names_unique` | none: the file name is the name, so two files cannot share one | loader | shipped |
| `parents_declared` | `ref.undefined` | sema | #291 |
| `chains_whole` | `ref.cycle`, naming the loop | sema | #291 |
| `lives_declared` | `ref.undefined` | `lint_vocab::lifecycle` | shipped |
| `ends_declared` | `ref.undefined`; `key.range` (empty); `value.twice` | `lint_vocab::ends`; `decl::words` | shipped |
| a reference with two candidates at one step | `ref.ambiguous` (new) | sema | #291, #298 |
| `fields_sound` | `value.conflict` (bounds inverted; `type` against `enum`); `value.unknown` (`type`) | sema; reader | #291, #283 |
| `each_from` is one of three words | `value.unknown` | reader | #284 |
| `one_lifecycle` | `value.conflict` | sema | new; owner question 3 |
| `lives_sound`: a state twice | `value.twice` | `decl_life::states` | shipped |
| `lives_sound`: not `a -> b` | `value.form` | `decl_life::edges` | shipped |
| `lives_sound`: an edge names no state | `ref.undefined` | `decl_life::edge_faults` | shipped |
| `lives_sound`: an edge from a state to itself | `value.form` | `decl_life::edge_faults` | shipped |
| `lives_sound`: an edge out of a final state | `value.conflict` | `decl_life::edge_faults` | shipped |
| `lives_sound`: an edge twice in one list | `value.twice` | `decl_life::edges` | shipped |
| `lives_sound`: a `final` word that is no state | `ref.undefined` | `decl_life::finals` | shipped |
| `lives_sound`: a state twice in `final` | `value.twice` | `decl_life::finals` | new; not reported today |
| a `[needs]` key that is not an edge | `ref.undefined` | sema | #291 |
| a `[needs]` value that is not a requirement | `value.unknown` | reader | #285 |
| a `[needs]` gate with no definition | `ref.undefined` | sema | [#318](https://github.com/writfold-dev/writfold/issues/318) |

Corrections to what the design report assumed: `file.twice` does not
apply, since a vocabulary is read from the KB root only (`defs/lint.rs`)
and a name is never in two roots; and the warning flag of `kb lint` is
`--deny-warnings`, not `--strict`.

**Warnings are outside `WF`:** an unreachable state, a dead end, an edge
in both lists, `required` naming a key with no `[field]`, a kind nothing
uses (all #291), and a field no value can satisfy once ancestors conjoin
(`value.unmeetable`; the expressiveness RFC says warn). The rule: a
contradiction inside one file is an error; one that appears only when
ancestors conjoin is a warning.

### Soundness and completeness of the checker

```lean
def check (v : Vocabulary) : List Fault
theorem check_sound    (v) : check v = [] → WF v
theorem check_complete (v) : WF v → check v = []
theorem check_witness  (v) (f) : f ∈ check v → f.Holds v
```

- **Proved, in Lean:** all three. `WF` is then decidable.
- **The Rust sema stays tested**, tied to `check` by parity (#302): about
  25 small vocabularies exist twice, as TOML with expected codes and as
  Lean literals with `example : check case = [...] := by decide`; a script
  in the quality gate asserts that the case names and codes agree. This is
  tested parity and is described as that.
- **Not built: an extracted sema kernel.** Beyond `scoped` and `is_a`,
  which are kernels already, its content is spans and suggestions.
- **The ambiguity case.** With one file per name and "own namespace, then
  root only", an ambiguity cannot come from one whole directory listing.
  It arises from an unread candidate, a case-folding file system, or later
  imports, and its fixture is built that way.

### Elaboration

| Step | What | Assurance |
|---|---|---|
| 1 parse | bytes to `Doc`, with spans | tested (corpus, #303) |
| 2 read schema | `Doc` to raw declarations | tested (golden per fault) |
| 3 intern | names to indices; the namespace from the path | tested |
| 4 resolve | qualified: `qualified`; short: `scopedAt ds ns short` | kernel `resolve::scoped`, proved (#298) |
| 5 chain | the `up` table; fuel is the number of kinds | kernel `vocab::is_a`, proved (#292) |
| 6 check | `WF` | tested sema, with Lean `check` parity |
| 7 judge | places, transitions | kernels, proved |

Step 4 is written against `scoped (own root : List (Candidate ρ))`, the
form that matches the root-only decision of commit `42d3be69`. The Lean
sketch in the expressiveness RFC (levels over every namespace) predates
that decision. A record's `kind` and a reference in Markdown sit in no
namespace, so a short name there resolves at the root only (owner question
1).

Three places in the shipped loader assume one flat directory, and #298
changes all three: `group` lists one directory (`vocab/load.rs`); the
identity lines use the stem; and `from`, `to` and `lifecycle` are checked
with `is_slug` (`vocab/decl.rs`), which refuses `/`.

### Instance semantics

The places of an asset `a` of kind `k`:

| Place | The two words handed to `placed` | Status |
|---|---|---|
| kind | `search(kinds.whole, kinds.found)`; `search(kinds.whole, k is declared)`, or unknown with no `kind` key | shipped (`places::kind_place`); resolution #298 |
| each key in `required` of `k` and its ancestors | `yes`; `search(true, present)` | shipped (`places::required`); inheritance #283 |
| each `[field]` of `k` and its ancestors whose key the record has | `yes`; `typed shape seen among` | #292, #283 |
| state, when `k` or an ancestor names a lifecycle | `yes`; `search(true, state ∈ states)`; an unread lifecycle is unknown | shipped (`places_rel::state`); inheritance is owner question 3 |
| count, for each relation with `each_from` whose `from` takes `k` | `yes`; `counted ask whole ends` | #293, #284; `vocab check` and `context` only |

A relationship has a type place (a built-in type is always listed), an end
place for `from` and for `to` (today `words.contains(kind)`,
`places_rel.rs:104`; `isA` over the listed kinds with #292), and a state
place. The record's fit is `Fit.all` of its places; the KB word is
`conforms` over every asset and relationship, an inventory file that did
not parse counting as untyped (`vocab/check.rs`, `unreadable`).

**What "present" means today** (`Rec::field`, `index/query.rs`): a
non-empty string, any number, or an array with at least one string in it.
A boolean, `null`, an object and an array of other things read as absent.
So the expressiveness RFC's "`0` and `false` count as present for a field
with a `type`" changes shipped behaviour for booleans only: `0` is present
already.

**The whole meaning.** A record **fits** iff no place of it is a misfit,
none is untyped, and at least one declaration speaks of one of its places.
It is a **misfit** iff a declaration, read whole, speaks of one place and
does not list the word read there. It is **free** iff no declaration
speaks of any place. Otherwise it is **untyped**. The first is
`Fit.fits_iff`; the others are the shipped `Fit.misfit_is_witness` and
`Fit.free_iff_silent`; for the KB, `conforms_table`,
`conforms_needs_whole` and `silent_never_conforms`.

**`wf_decides` needs closure.** The design report stated it for any record
that read. That is false today: a link to something that is not an asset
in this KB is untyped (`places::end_kind`), and so is an asset with no
`kind` once a kind is declared, whatever the vocabulary says. The theorem
carries the hypothesis that the record is closed: an asset has a `kind`
word; both ends of a link are assets with a kind; and the links of a
counted relation were all read.

A transition is `Life.gated l.life (owed n facts) s t past reasoned`
(#294). A hand edit is judged after the fact by `kb vocab check --since
REV` (shipped).

### Keeping the grammar true

Five checks, all in #303: a golden corpus of accepted and refused files; a
differential test that reads the page's `ebnf` blocks into a recogniser
and compares it with the reader; the page's `toml` examples parsed; the
key sets pinned to the readers' constants; and random sentences of the
grammar read without a fault. `guide_toml.rs` reads `docs/guide/` only, so
the page under `docs/writfold/` needs its own test or a second root there.

## Compatibility and reversibility

This RFC adds Lean, a page and tests. It changes no file format and no
decision. Reverting it removes two files under `proofs/Calculus/`, their
claims and one quality-gate step.

## Alternatives

- **Generate the reader from the grammar.** Loses hand-written recovery
  ("this array is never closed", with the line the next key starts on) and
  adds a parser generator to a static binary. The differential test gets
  the agreement without either.
- **Extract and prove the sema passes.** Their decisions are already
  kernels (`scoped`, `is_a`); what is left is positions and suggestions,
  and a proof of those buys nothing a golden test does not.
- **Leave well-formedness in prose.** Then "the vocabulary is well formed"
  cannot be a hypothesis of any theorem, and `wf_decides` cannot be
  stated.
- **Do nothing.** The four reader faults, the unreported duplicate in
  `final` and the closure gap in `wf_decides` were each found by writing
  this down.

## Evidence and tests

`scripts/release claims` for #300 and #301 (drift, `lake build`, axiom
audit, mutants), with the record committed. The quality gate gains
`wf-cases` (#302). The unit gate gains `vocab_grammar.rs` (#303). No
fixture output of a KB without the new keys changes.

## Rollout

| Milestone | Issues | Ships |
|---|---|---|
| dev.44 to dev.46 | #290, #291, #292, #298, #283, #293, #284, #294, #295, #285 | the keys and kernels this model describes (the expressiveness RFC) |
| dev.47 | [#300](https://github.com/writfold-dev/writfold/issues/300), [#301](https://github.com/writfold-dev/writfold/issues/301) | `Ontology.lean`, `Instance.lean`, one claims run |
| dev.47 | [#302](https://github.com/writfold-dev/writfold/issues/302), [#303](https://github.com/writfold-dev/writfold/issues/303), [#296](https://github.com/writfold-dev/writfold/issues/296) | sema parity; the corpus and grammar test; `kb vocab --json` |
| dev.47 | [#304](https://github.com/writfold-dev/writfold/issues/304) | the guide in four rungs |

## Unresolved questions

None before acceptance. For the owner to amend, each with its default, in
[#320](https://github.com/writfold-dev/writfold/issues/320): questions 1
(a record's short kind), 3 (a lifecycle through `is_a`), 7 (booleans), 8
(an unmeetable field), 9 (the four reader faults), 10 (duplicates in
`final`) and 11 (the stem of a namespaced relationship).

## Decision log

- 2026-12-02: drafted at the owner's request to write the ontology ladder
  into RFCs and formal reference documents, from a design report prepared
  the same day. Accepted under the standing acceptance of 21 November
  2026. Every claim about shipped behaviour was checked against `main` at
  `0e069a97`; where the report was wrong it is corrected here (`file.twice`,
  `--deny-warnings`, what "present" means, the closure hypothesis of
  `wf_decides`, and the third and fourth reader faults, which the report
  did not have). The reader's behaviour on each input named here was run,
  not only read.
- 2026-12-02 (#333): implementation marked `complete`, checked against
  `main` at `0877962c` (v0.6.0-dev.52). Every issue of the rollout shipped
  in dev.47 (#296, #300 to #304, closed). Exercised by
  `crates/writfold-kb/tests/vocab_grammar.rs` (the page against the reader),
  `vocab_normal.rs`, `vocab_wf_cases.rs` and the quality gate's `wf-cases`
  step. The proof is of Lean's `check`; the Rust sema agrees with it on 28
  cases, which is tested parity, not a proof. Connecting an executable
  checker to `WF` is the [assurance RFC](2026-12-02-vocabulary-assurance-boundary.md)'s
  (#331, #336), not this RFC's.
