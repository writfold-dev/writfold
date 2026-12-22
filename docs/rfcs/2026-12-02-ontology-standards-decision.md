---
rfc: "2026-12-02-ontology-standards-decision"
title: "Ontology standards: native TOML stays the source, a standard is its published reading, and the language stops growing"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/280"
milestone: "v0.6.0-dev.53"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Ontology standards decision

## Summary

The owner asked on 2 December 2026, after a review of v0.6.0-dev.52: Writfold
now owns a vocabulary language written in TOML; standards for ontologies
exist; why not use them, unless that is expensive? This RFC answers with
measurements taken the same day and decides four things.

1. **The source stays native structural TOML**, one file per name. No
   standard becomes the source, and none becomes a second source.
2. **A standard becomes the published reading of the structural part.**
   `kb export` writes the kinds, fields and counted relations as RDFS and
   SHACL Core, the records as a data graph, and a manifest of what it does
   not carry (#330). It is derived and never read back.
3. **The language stops growing by default.** The vocabulary files and the
   `find --where` expression are closed at their v0.6.0-dev.52 constructs.
   A new construct names the standard term it is the checked reading of, or
   says why no standard has one. The third structural constraint added after
   dev.52 reopens this decision for kinds and fields.
4. **Import waits for a named consumer** (#337), as PROV export does (#273).

The owner's concern is right about the direction and wrong about the remedy.
Right: the earlier decision rated the standards from memory, called them
"later projections" and built none, and nothing limited how far the TOML
could grow. Wrong: a standard as the source would replace the part of the
language that is cheapest to own (kinds and fields, about a quarter of the
reader) and none of the part Writfold exists for, and it would give
different answers in exactly the cases law V was written for. Three of
those cases were run today and are below.

## Proof obligations

This RFC adds no decision logic and no kernel.

- **The projection is rendering.** It is tested, not proved, by the
  differential fixture of #329. No theorem says a third-party validator
  agrees with law V; the fixture says so for its cases and no further.
- **The manifest's `whole`** is law U as shipped: each entity of the normal
  form is carried (`Judged`), set out by a named rule of the profile
  (`DeclaredOut`: lifecycles, gated edges, invariants, citations), or left
  over (`Remainder`: unread, unresolved). `account::remainder` and
  `account::whole` decide it over the members the caller classes; they are
  proved and linked to `Calculus.remainder` and `Calculus.whole`. The
  classing is tested.
- **Referent:** the declarations of one vocabulary identity and the records
  of one snapshot. **Universe:** the entities of `kb vocab --json` and the
  inventory records; the remainder is printed in the manifest and counted in
  the trailer. **Site:** export. It admits and refuses nothing.
- **The price of a standard as source, recorded so it is not rediscovered.**
  Reading shapes as the source is elaboration, and elaboration is tested
  here, as the TOML readers are. What would need Lean is the claim that the
  reading *means what SHACL means*: a model of the chosen components over a
  finite graph (targets through `rdfs:subClassOf`, count, datatype, range,
  `sh:in`, `sh:class`) and a theorem that it equals law V's `placed` on
  whole inputs. Estimated at the size of `proofs/Calculus/Ontology.lean`
  (665 lines); an estimate, not a measurement. It would prove our model, not
  any engine. Without it Writfold would read SHACL files with a meaning that
  is not SHACL's on partial input, and a user running a real validator on
  the same file would get another answer.

## What Writfold owns today

Counted at `main` `7a0305ec` (v0.6.0-dev.52).

| Layer | What it is | Size | Could a standard take it? |
|---|---|---|---|
| Concrete syntax | A strict subset of TOML 1.0 with its own reader, shared by every definition file under `.writfold/` (gates, plans, tools, skills, agent profiles, guard rules), not only the vocabulary | 4,120 lines in `crates/writfold-kb/src/defs/` | Not by changing the vocabulary alone: gates, plans, tools and skills would stay TOML, so a second syntax is added, none removed |
| Declarations | Three file schemas: kind (`is_a`, `required`, `[field.*]`), relation (`from`, `to`, `each_from`), lifecycle (`states`, `edges`, `past`, `final`, `[needs]`, `[invariants]`) | 5,162 lines in `crates/writfold-kb/src/vocab/`, readers and semantic passes included | Kinds and fields: yes. Relations: partly. Lifecycles: no |
| Meaning | Law V (`free`, `fits`, `misfit`, `untyped`; conforms only when whole), law T (transitions), law U (remainders); 1,939 lines of Lean in five of the `proofs/Calculus` files (`Ontology`, `OntologyCases`, `Vocabulary`, `Query`, `Life`) | proved | No. No standard has a third answer |
| Queries | `find --where`: eight atoms, conjunction and negation | `crates/writfold-kb/src/matching/` | SPARQL, with an engine |

Every file the reader accepts is meant to be valid TOML 1.0 since dev.44
(#290 closed the four known deviations; #336 tests it against a reference
parser), so any TOML tool reads a vocabulary. The names of the keys were
taken from JSON Schema (`type`, `minimum`, `maximum`, `enum`) and LinkML
(`is_a`, `required`).

## Evidence

Everything in this section was run on 2 December 2026 unless marked *from
memory*. The files were scratch files; #329 checks the cases in as a fixture.

### What each standard covers

| Writfold construct | RDFS and SHACL Core | LinkML | JSON Schema |
|---|---|---|---|
| kind, `is_a` | `rdfs:Class`, `rdfs:subClassOf`; a SHACL class target takes subclass instances | class, `is_a` | none (no instance-of) |
| `required` | `sh:minCount 1` | `required` | `required` |
| field `type`, `minimum`, `maximum`, `enum` | `sh:datatype`, `sh:minInclusive`, `sh:maxInclusive`, `sh:in` | `range`, `minimum_value`, `maximum_value`, enums | `type`, `minimum`, `maximum`, `enum` |
| relation `from`, `to` | `sh:class` at the ends (`rdfs:domain` and `rdfs:range` infer a type, they do not check one) | slot `domain`, `range` | none |
| `each_from` | `sh:minCount`, `sh:maxCount` over a direct edge; over relationship *records* Core counts records, not distinct targets (run `l2` below) | `required`, `multivalued` on a slot; not over link records | none |
| a relationship record with `status` and `evidence` | a node with predicates of our own | a class | an object |
| an undeclared kind is a misfit | no: an untargeted node conforms (run `c09`) | no | no |
| `unknown`, `untyped`, whole | no: two answers, on the supplied graph (runs `c04`, `c05`) | no | no |
| lifecycle states | `sh:in` | enum | `enum` |
| lifecycle changes (`edges`, `past`, `final`) | no: one graph, no before and after | no | no |
| `[needs]`: a gate on a change, and whether its receipt is current | no | no | no |
| `[invariants]` | expressible as path constraints over a lifecycle vocabulary we would have to invent | no | no |
| `kind=vocab` citations with a `def` digest | no | no | no |
| `find --where` | SPARQL | no | no |
| a diagnostic at file, line and column | a result names the focus node, the path and the component; no source position | instance path | instance path |

Sources: [SHACL](https://www.w3.org/TR/shacl/), W3C Recommendation of 20
July 2017: terminology in 1.1 (SHACL subclass, SHACL class instance), class
targets in 2.1.3.2 and 2.1.3.3, the data graph in 3.2, the validation report
in 3.6 ("each validation result has exactly one value for the property
`sh:focusNode`"), cardinality in 4.2, qualified shapes in 4.7.3, `sh:closed`
in 4.8.1, `sh:in` in 4.8.3; and 3.4.3: "the validation with recursive shapes
is not defined in SHACL". [RDFS 1.1](https://www.w3.org/TR/rdf-schema/),
Recommendation of 25 February 2014: "`rdfs:domain` … is used to state that
any resource that has a given property is an instance of one or more
classes". [SHACL Advanced Features](https://www.w3.org/TR/shacl-af/) (rules)
is a Working Group Note of 8 June 2017, not a Recommendation.
[SHACL 1.2 Core](https://www.w3.org/TR/shacl12-core/) is a Working Draft
dated 26 November 2026: the standard is itself moving. All four pages were
fetched today. LinkML was installed and run (below). *From memory:* OWL 2
has no unique-name assumption and reasons over an open world; SKOS `broader`
is not class inheritance; SCXML (W3C, 2015) is the one standard for state
machines and has no RDF or TOML form; JSON Schema 2020-12 is published by
its own project and is not an IETF RFC; LinkML is a community modelling
framework, not a W3C or ISO standard.

### The same cases, both ways

One vocabulary (the harbor estate of the journey recipe: `workload`,
`service`, `database`, `postgres-database`, `org/team`, `owned-by` with
`each_from = "one"`), written natively and as RDFS with SHACL Core by hand.
Native: `writfold kb vocab check`, a debug build of 0.6.0-dev.49 (the one
at hand; not the dev.52 release). Standard: pySHACL 0.40.2 on rdflib 7.6.0,
no inference, the vocabulary supplied as the ontology graph. All thirteen
cases were run both ways. In `c04` the unreadable relationship file is a
truncated JSON file on the native side and an absent edge in the graph,
which is what a projection of that KB would hold.

| Case | pySHACL | Writfold |
|---|---|---|
| `c01` one owner | conforms | `conforms` |
| `c02` no owner | `MinCount` on `owned-by` | `misfit`: "owned-by takes one per service; api has none", at `relations/owned-by.toml:6` |
| `c03` two owners | `MaxCount` | `misfit`: "api has 2: payments, platform", same line |
| `c06` a subkind inherits `required` from two levels up | `MinCount` on `owner` | `misfit`: "requires owner, from kind workload", at `kinds/workload.toml:2` |
| `c07` `pg_version` is the text `"14"` | `Datatype`, and two range results for the same value | `misfit`: "takes an integer from 12 to 17, and this asset has "14"", at `kinds/postgres-database.toml:7` |
| `c08`, `c10`, `c11` out of range, owner is not a team, bad enum | `MinInclusive`, `Class`, `In` | `misfit` each, at the declaring line (`postgres-database.toml:7`, `owned-by.toml:5`, `service.toml:10`) |
| **`c04` two owners, one relationship file unreadable** | **conforms** (the graph holds one edge) | **`unknown`**, `coverage=partial`, `untyped`: "api cannot be told: a relationship file did not read" |
| **`c05` no record at all** | **conforms** (an empty data graph) | **`unknown`**, `judged=0`. With one team and no workload both sides conform: neither asks for an instance of each kind |
| **`c09` a record of a kind nothing declares** | **conforms** (nothing targets it) | **`misfit`**: "kind "lambda" is not declared" |
| `l1` one live link and one `closed`, as relationship records | conforms, with `sh:qualifiedValueShape` and `sh:not` | `conforms` |
| **`l2` two relationship records to the same team** | **`QualifiedMaxCount`**: Core counts the records | **`conforms`**: one distinct owner |

So for a complete, declared, non-empty graph SHACL Core says what law V
says, case for case, and the earlier claim that the RDF family is a poor fit
for the structural part was too strong. The three bold divergences are not
gaps a profile can close: they are SHACL's defined behaviour on the graph it
is given. The fourth (`l2`) closes only with a derived direct edge, which
Writfold computes before the validator sees it, or with SHACL-SPARQL.

### What it would cost at run time

| | Crates (normal dependencies) | Notes |
|---|---|---|
| `writfold` today | 94 | `cargo tree -e normal -p writfold` |
| A Turtle reader: `oxttl` 0.2.5, `oxrdf` 0.3.5 | 19 | Built for `x86_64-unknown-linux-musl`: a 554 KB static binary that parses and counts triples. Maintained (updated October 2026). Its public API reports a position for a syntax error and none for a parsed triple (read of the 0.2.5 source). `rio_turtle` is marked unmaintained in favour of it |
| A SHACL validator: `shacl` 0.3.42 (rudof) | 234 (223 without default features) | Both closures hold `oxigraph`, a SPARQL evaluator, `reqwest`, `hyper`, `tokio` and `ring`. The host build stopped at `ring` for want of a musl C compiler; the product's build image has one, so this is not evidence that it cannot be built. Other validators exist on crates.io (`purrdf-shapes`, `oxirs-shacl`, `shacl-rust`) and were not evaluated |
| LinkML 1.12.1 | 90 Python packages, 159 MB | No Rust implementation with users: the two crates found (`panschema-model`, `neverblink-linkml`) have under 400 downloads each. `gen-shacl` and `gen-json-schema` ran on the harbor kinds; the generated shapes are `sh:closed true`, where a Writfold kind leaves an undeclared key free |

Parsing a standard is cheap. Deciding with one is not: the validator's
closure alone is two and a half times the product's whole closure today,
and it brings an async runtime and an HTTP client into a binary whose rule
is no server and no companion.

## The options

| Option | Verdict | Main reason |
|---|---|---|
| A. Native TOML and nothing else | rejected | Keeps the parity claims untested and gives a team no way to take its model elsewhere |
| **B. Native TOML, with a derived standards projection** | **chosen** | One authority; the standard checks our answers from outside; no dependency |
| C. B, and a one-shot importer that writes native files | deferred (#337) | Sound, costs 19 crates or a reader of our own, and nobody has a model to import yet |
| D. Author in a standard subset, compile to the core model | declined | Covers kinds and fields only; adds a second syntax and a profile to own; differs from the standard on partial input |
| E. Two co-equal sources | rejected | Two authorities drift; law R names one file per name |
| F. A standard and its engine in place of law V | rejected | A decision made by an unproved engine; no third answer; no source positions; 234 crates |

**D in full, since it is what the owner asked about.** With Turtle and SHACL,
or with LinkML YAML, a team would write kinds, fields and relation ends in a
language it may know and that other tools read. Writfold would still own:
which constructs of the standard it reads and the refusal of the rest (a
profile is a custom language with a larger manual); every lifecycle, gated
edge and invariant, as TOML beside the shapes or as predicates of our own
inside them; the reading of relationship records; and law V. It would gain a
reader dependency (for YAML, `saphyr` 0.4.1; `serde_yaml` is deprecated),
lose the line and column on a semantic fault unless the
reader is rewritten to keep them, and lose "the file's stem is the name",
which is what lets two agents add two kinds without a merge conflict. The
part of the language D replaces is about 1,200 of the 5,162 lines (the kind
and relation readers and their semantic passes); the estimate is from the
module sizes.

**What would reopen D.** Any one of: a named team whose shapes or LinkML
model is authoritative elsewhere and must not be forked, where the importer
of #337 has been tried and the round trip costs them; a maintained SHACL
Core validator in Rust with no network or async runtime in its closure and
source positions on its results; or the growth rule tripping (decision 3),
which would mean Writfold is rebuilding SHACL one key at a time.

## The growth rule

Recorded in the grammar reference by #329 and applied from v0.6.0-dev.53.

- The three vocabulary files and the `find --where` expression are closed
  at what v0.6.0-dev.52 reads. A release that adds a key, a table, a value
  form or a query atom does it through an RFC that carries one of two
  lines: **"the checked reading of"** a named term of RDFS, SHACL Core or
  JSON Schema, with its row in the standards map and its triple in the
  projection; or **"Writfold only"**, with the reason no standard has it,
  as lifecycles, gated edges, remainders and citations are today.
- `find --where` gains no path expressions, joins or aggregates. A question
  it cannot state is asked of the exported graph with SPARQL tooling
  outside Writfold, and that answer is not a Writfold verdict.
- **The trip-wire.** The third "checked reading of" addition after dev.52
  reopens option D for kinds and fields. Three such keys would mean the
  structural part is converging on SHACL, and then reading SHACL is cheaper
  than imitating it.

This does not freeze the product: gates, plans, premises and the proofs are
outside it.

## What we give up, and what we keep

Given up by staying native:

- **No inbound reuse.** An existing ontology (schema.org terms, a team's
  shapes) is retyped by hand until #337 is built.
- **Priors.** Agents and people who know SHACL or LinkML read our keys from
  the guide. The borrowed key names and the semantic passes soften this;
  they do not remove it.
- **The upkeep is ours.** The reader, the grammar page, the corpus and the
  semantic passes have no upstream. #331 is the honest counterpart: if we
  keep the language, its well-formedness check is a proved kernel, not 28
  compared cases.
- **Standing with ontology practitioners.** "Exports SHACL" is weaker than
  "is SHACL", and the export says in its manifest what it left behind.

Kept: every decision stays a proved kernel; a fault cites file, line and
column; the binary stays at 94 crates; one syntax for every definition file; one file
per name in Git.

Gained by the projection: a team can run any SHACL validator or SPARQL
endpoint on its own estate; the fixture checks law V against an independent
implementation on shared cases, which no amount of our own tests does; and
the three divergences become a documented, replayable property instead of a
paragraph in an RFC.

## Corrections to the record

- The scorecard in the
  [expressiveness RFC](2026-12-01-vocabulary-expressiveness.md) rated the
  RDF family "poor" on laws, proof, binary and errors from memory. Measured:
  the structural laws agree on complete input, a reader is 19 crates, and
  the real costs are the engine, the missing third answer and the missing
  source positions. Its "OWL infers two owners are one" is about OWL, not
  SHACL, as #282 already said.
- "A surface with its own semantics needs that semantics formalised in Lean
  before a lowering can be proved" is true and was used as if it settled the
  matter. A lowering may be tested, as the TOML readers are. The proof is
  the price of the word "SHACL", not of reading a file.
- The reviewing agent's [standards profile RFC](2026-12-02-vocabulary-standards-profile.md)
  is right on direction and on separating structural validity from scope,
  currency and admission. It asked for too much before deciding (an
  experiment as a gate on a decision the measurements above already
  support) and for seven Lean theorems about a renderer, one of which
  (`structural_projection_iff`) needs the model of SHACL priced above. Those
  are withdrawn; the fixture stays, as a regression test.

## The four RFCs of PR #334

| RFC | Disposition |
|---|---|
| [Vocabulary standards profile](2026-12-02-vocabulary-standards-profile.md) | Kept and amended as the design of #329 and #330 under this decision: accepted, proof table replaced by the law U link, the CLI fixed, milestones dev.53 and dev.54 |
| [Vocabulary assurance](2026-12-02-vocabulary-assurance-boundary.md) | Kept as written and accepted. It is independent of the standards question and is what the Lean-first rule already asks. Split into #331 (kernel and proofs) and #336 (wiring); dev.55 |
| [Knowledge journey completion](2026-12-02-knowledge-journey-completion.md) | Kept and accepted for #326, #327 and #286; no longer blocked on #329. dev.56 and dev.57; its first stage is #335 in dev.53 |
| [Execution vocabulary](2026-12-02-execution-vocabulary-view.md) | Kept as a draft in Later. It needs its CLI and JSON amendment and has no consumer yet; nothing is built on it. Next in line after dev.57 |

## Compatibility and reversibility

Nothing a KB holds changes. The projection can be deleted without touching a
record, a receipt or a citation. Because `def` digests are taken over the
normal form and not over the TOML text, a later change of source syntax
would not move a `kind=vocab` pin; that keeps option D reversible in both
directions.

## Rollout

| Milestone | Issues, in order | Kernel work |
|---|---|---|
| v0.6.0-dev.53 | #328, #333, #329, #335 | none expected; a resolver rule first if #328 needs one |
| v0.6.0-dev.54 | #330 | none; law U's shipped kernel; a `[[sort]]` row if the manifest gets a schema name |
| v0.6.0-dev.56 | #331, then #336 | the well-formedness checker, proved before wiring |
| v0.6.0-dev.57 | #326 | premise currency of a receipt, proved before wiring |
| v0.6.0-dev.58 | #327, then #286 | premise adoption, proved before wiring |
| Later | #332, #146, #337, #273 | named in each issue |

## Unresolved questions

For the owner, each with the default work proceeds on (also in #320):

1. **The decision itself.** Default: option B and the growth rule. If the
   owner wants a standard as the source in spite of the costs above, the
   cheapest honest form is D for kinds and fields only, in LinkML-named YAML
   or Turtle, with lifecycles left in TOML; say so and dev.54 becomes that
   RFC instead.
2. **The namespace of exported names.** Default: `urn:writfold:` and a
   `--base` flag, so nothing is minted under a web domain. A dereferenceable
   namespace at writfold.dev is a public commitment and is the owner's.

## Decision log

- 2026-12-02: written at the owner's request as the triage of PR #334 and
  issues #329 to #333, with the measurements above taken the same day.
  Accepted under the standing acceptance of 21 November 2026; the owner
  reviews and amends afterwards. Decided: native TOML stays the only source;
  RDFS and SHACL Core are a derived projection with a manifest (#330); the
  language is closed at dev.52 with a growth rule; import and further
  targets wait for a named consumer (#337). The profile, assurance and
  journey RFCs of PR #334 are accepted with the amendments listed; the
  execution vocabulary RFC stays a draft. Milestones v0.6.0-dev.53 to dev.57
  were created the same day.
- 2026-12-02 (#329, #333): implementation marked `partial`. Decision 3
  (the growth rule) is recorded in the grammar reference and applies from
  dev.53; the thirteen cases of the evidence are checked in, with the rest
  of the matrix, as `fixtures/vocabulary-interop/` and replayed on the
  v0.6.0-dev.52 release. Open: decision 2, the derived projection (#330),
  and decision 4, import on a named consumer (#337).
- 2026-12-02 (a later look, same day): the owner asked for a wider
  evaluation, of what everything lowers to and not of syntax. It is the
  draft [semantic-core RFC](2026-12-02-semantic-core.md). Nothing here is
  reversed or superseded: the Lean calculus is the core, native TOML stays
  the only source, the projection of #330 goes ahead, the growth rule
  applies. One correction to this record. "SHACL Core says what law V says,
  case for case" was measured for `kb vocab check`. The standards map's rows
  for the `--where` atoms were not measured, and two are not true of
  v0.6.0-dev.53: `out:R` counts a closed link where `each_from` does not,
  and `has:K` does not use the presence rule of `required` (#340). The
  thirteen cases and the four divergences are unaffected.
- 2026-12-02 (#330): decision 2 built: `kb export --shapes|--graph|
  --manifest`, derived and never read back, with no new crate (see the
  [profile RFC's as-built notes](2026-12-02-vocabulary-standards-profile.md#as-built-330-v060-dev54)).
  Open: decision 4 (#337).
- 2026-12-02 (after dev.54): #340 (the readers' three disagreements, found by the [semantic-core audit](2026-12-02-semantic-core.md)) takes v0.6.0-dev.55; the rollout above moves one release later: #331 and #336 in dev.56, #326 in dev.57, #327 and #286 in dev.58.
- 2026-12-18: The derived RDFS and SHACL Core projection is removed ([#488](https://github.com/writfold-dev/writfold/issues/488), [simplification RFC](2026-12-18-simplification.md)); native structural TOML stays the only source, and nothing is exported in a standards form.
- 2026-12-22 (#934): the trip-wire fired. The
  [vocabulary from adoption](2026-12-22-vocabulary-from-adoption.md) RFC
  adds five "checked reading of" keys (`nullable`, `format`, `list`, `ref`,
  `pairs`), reopened option D and declined it again: the projection was
  removed (#488), import waits for a consumer nobody has named (#337), and
  the adopter brought no shapes graph. The growth rule loses "and its triple
  in the projection", and the count restarts from that RFC. For the owner to
  confirm.
