---
rfc: "2026-12-02-semantic-core"
title: "One core, many surfaces: how far the Lean calculus reaches today, and whether any surface beats the TOML"
status: draft
implementation: n/a
authors:
  - fable
created: 2026-12-02
updated: 2026-12-03
issue: "https://github.com/writfold-dev/writfold/issues/280"
milestone: null
supersedes: []
superseded_by: []
blocked_on:
  - "https://github.com/writfold-dev/writfold/issues/320"
---

# RFC: One core, many surfaces

A learning report, proposed for the owner's review. It decides nothing by
itself. It recommends two pieces of work, each filed as its own issue, and
it adopts no language.

## Summary

The owner asked on 2 December 2026 for a deeper look than the
[standards decision](2026-12-02-ontology-standards-decision.md): not which
syntax replaces the TOML, but what everything in Writfold lowers to, so that
the knowledge base and the guardrails share one meaning. During the work the
owner fixed one point: **the Lean calculus is the core, for everything.** Any
surface, standard or not, is something Writfold lowers into it. What was left
open is whether a surface exists that is easier to write, trips agents less,
or says more, than the TOML.

Three findings.

1. **The calculus is one core for judgments and does not yet reach the
   reading of records.** Every decision word is proved once and 166 kernels
   are linked to it. What each word is *said of* is assembled by hand, per
   verb, in tested code. That is where meanings already differ: on
   v0.6.0-dev.53 the vocabulary and `find --where` give different answers
   about the same record in three reproducible cases (below). Both surfaces
   are Writfold's own TOML and command line. No standard is involved.
2. **No surface beat the TOML on the evidence gathered.** Twelve blind
   authoring attempts over three surfaces (the TOML, Turtle with SHACL, a
   Datalog rule syntax) passed all 172 scored cases on the first try, so the
   trial did not separate them on mistakes. It did separate them on size, on
   what a misspelling costs, and on one point of meaning. Only the TOML reader
   refused a misspelled key, with file, line and a suggestion. The other two
   accepted the same misspelling and gave a wrong answer in silence.
3. **For every candidate, the lowering into the calculus can only be tested
   today, the TOML included.** A lowering is provable when the calculus holds
   the thing lowered to. For records it holds one, `Calculus.Instance`, and no
   kernel is linked to it. For query atoms it holds none.

So the work worth doing is in the core's reach, and it is the same work
whichever surface is written: say the query's words and the vocabulary's
words once, in Lean, over one record model, and prove they agree
([#340](https://github.com/writfold-dev/writfold/issues/340)); then test the
reading code against that model
([#341](https://github.com/writfold-dev/writfold/issues/341)). The standards
decision stands. `kb export`
([#330](https://github.com/writfold-dev/writfold/issues/330)) goes ahead as
designed.

## Proof obligations

None here: this RFC changes no decision logic and adds no kernel.

The first recommended issue does change decision logic (what `out:`, `in:`,
`has:` and `fit:` say of a record) and owes its theorems before any wiring.
They are listed in that issue, law first, and summarised under
[Recommendation](#recommendation). The second is a test harness and decides
nothing.

## The question, as the owner set it

- One core is where soundness comes from. Each pair of surfaces with
  slightly different meanings is a place where a gate and a query can
  disagree about one record.
- "Grounded" need not mean "standard". What Writfold exists for is in no
  standard: freshness against Git revisions, unknown against no on partial
  input, admission, premises.
- Adopting a standard usually means carving a profile of it. A profile is a
  dialect again, owned by us under another name. That cost counts.
- A standard pays when someone reads it. Consumers are named below; today
  there is one, and it is our own fixture.
- More power at the surface is a cost: each construct is one more thing to
  lower and prove. The growth rule exists for that.

## The audit: how far the calculus reaches

Read at `main` `c10dc991` (v0.6.0-dev.53).

| Layer | What is there | Reached by the calculus? |
|---|---|---|
| Decision words | `proofs/Calculus/`, 19 files, 5,204 lines: the three-valued word, law U (a universe and its remainder), R and A (referents), P (evidence), S (sites), L and T (passage, lifecycles), V (vocabulary) | It is the calculus |
| Kernels | `crates/writfold-core`, 14,941 lines. `LAW_COVERAGE judged=166 declared_out=166 remainder=0 of 332`: 166 translated functions linked to 58 operations of the calculus, 166 declared out with a reason | Yes, proved |
| What a record means against a vocabulary | `proofs/Calculus/Instance.lean` (552 lines): the places of an asset and of a link, `fit`, what a well-formed vocabulary buys | Stated in Lean. **No kernel is linked to it**: `proofs/laws.toml` has no link to anything in `Calculus.Instance` or `Calculus.Ontology`. [#331](https://github.com/writfold-dev/writfold/issues/331) will link the vocabulary's well-formedness check; nothing is planned for records |
| What a query atom means | `proofs/Calculus/Query.lean`: a row is `List Tri`, already judged. What `out:` or `has:` reads from a record is not in Lean | No |
| Turning files into the inputs of kernels | `crates/writfold-kb`, 115,634 lines: readers, SQL over the index, raw JSON, one assembly per verb | No, by design: "Tests cover the reading, hashing and writing that turn files into facts" ([calculus](2026-11-25-agent-vocabulary/calculus.md), section 8) |

The first two rows are the property the owner wants to keep, and it holds
for everything in the core: each translated function is linked to an
operation of the calculus or declared out with a reason. It says nothing
about a decision made outside the core, and D3 below is one.

The last three rows are the gap. A kernel is handed Booleans and
three-valued words. Which facts those are is decided upstream, once per
verb. Two verbs that mean the same thing by "has a link" must each arrive at
it separately, and nothing compares them.

### Three places where they differ, on the shipped binary

> **Closed by [#340](https://github.com/writfold-dev/writfold/issues/340)
> (v0.6.0-dev.55).** `live`, `present` and `fitIs` are said once in
> `Calculus.Instance` and proved to agree with `out:`, `in:`, `has:` and
> `fit:` (`proofs/Calculus/Where.lean`); the kernels `vocab::live`,
> `vocab::present` and `vocab::fit_is` are what both readers call, and
> `closedWords` has one definition, with a test holding the Rust list to
> it. Replayed on the #340 build, the three cases below now agree: D1's
> guardrail is `violated` by `api`, `fit:misfit` lists `api`, and D3's
> guardrail is `violated` by `api` and `web`. The text below records the
> dev.53 binary as it was.

Each was run on the v0.6.0-dev.53 release binary over the fixture's base
vocabulary (`fixtures/vocabulary-interop/base/vocabulary`: `owned-by` goes
from a workload to a team, `each_from = "one"`; `workload` requires
`owner`).

**D1. A closed link is no link to the vocabulary and a link to a query.**
`api` is a service. Its only `owned-by` record has `"status": "closed"`.

```text
$ writfold kb vocab check
asset api api @inventory/assets/api.json:1 !vocab=misfit
  vocab: owned-by takes one per service; api has none @.writfold/vocabulary/relations/owned-by.toml:6
$ writfold kb find --where 'is:service !out:owned-by' --expect none
# coverage=complete records=3/3 shown=0 … matched=0 undecided=0 answer=none expect=holds …
```

The vocabulary says `api` has no owner. The guardrail "no service is without
an owner" holds. `vocab/counted.rs:21` leaves out `closed`, `retired` and a
final state; `matching/eval.rs` (`link`) reads the `edges` table with no
status. The guide's own example gate, `out:depends-on=@record
!state:retired`, is built on the second reading.

**D2. `fit:` in a query is not the fit `vocab check` prints.** On the same
KB, `kb find --where 'fit:misfit'` answers `none` while `kb vocab check`
lists `api` as a misfit. The atom calls `vocab::places::judge`, which leaves
the counted place out to keep `find` cheap. The grammar reference says so
("never on `find` rows"), and `Calculus.Instance.assetPlaces` includes the
counted places. It is deliberate and documented, and it is still one word
with two meanings.

**D3. A required key and `has:` disagree on what "present" is.** `api` has
`"owner": []` and `web` has `"owner": {"team": "x"}`.

```text
$ writfold kb vocab check
asset api … !vocab=misfit
  vocab: kind service requires owner, from kind workload, and this asset has none …
asset web … !vocab=misfit
  vocab: kind service requires owner, from kind workload, and this asset has none …
$ writfold kb find --where 'is:workload !has:owner' --expect none
# coverage=complete records=5/5 shown=0 … answer=none expect=holds …
```

`kb find --where 'has:owner'` lists both records, each with the line "this
asset has none" under it. The grammar reference's standards map says `has:K`
is read "with Writfold's presence (see `required`)". As shipped it is not:
`has` in `matching/eval.rs` takes any value but `null` and blank text.

One more of the same kind, with no wrong answer yet: the words that close a
link are written twice, `CLOSED` in `vocab/counted.rs:21` and `closedWords`
in `proofs/Calculus/Instance.lean:59`, and nothing ties them.

These are not parser bugs. In each, two correct kernels were handed
different facts under one name. They are exactly the seam the owner
described, and they exist between two surfaces Writfold wrote itself. A
third surface, of any origin, would add a third assembly.

## What a provable lowering needs

To prove that a surface construct means what the calculus says, the calculus
must hold the thing it is lowered to. For a vocabulary constraint that is
`Calculus.Instance` (stated, not linked). For a query atom there is nothing:
`Query.lean` starts after the atom has been judged.

A sketch of what "the words, said once" looks like was run to see whether
law U alone carries it. Facts, an account of which sources were read, and
two words from `Account.lean`: `search` for "some" and `universal` for
"every", with `Tri.and` and `Tri.not`. `live` is defined once and used by the
count, by `out:` and by a gate. Nine questions were put (the count, the
guardrail of D1, two `out:` atoms, a gate about two records, three premise
pins), first whole, then with one relationship file unread, and each told
answer was compared with the classical answer in every completion of the
unread file (2,081 of them: none, one or two more links over the known
names).

| | Told answers | Contradicted by some completion |
|---|---|---|
| Three-valued, with the account | 3 of 9 (the rest `unknown`) | 0 |
| Two-valued, on the facts that read | 8 of 9 | 5 |

This is the known result for incomplete data (Libkin 2016; Console,
Guagliardo and Libkin 2016: a many-valued evaluation with a knowledge order
approximates certain answers, and a two-valued one cannot), and it is what
`absence_needs_whole` and `universal_yes_iff` already say. The sketch adds
nothing to the calculus. It shows that the calculus's own two words are
enough to give the atoms a meaning, and that the missing piece is small: a
definition of each atom over the record model, not a new logic.

## The surfaces

Judged on what the owner named: (a) easier to write, (b) trips agents less,
(c) says more, or is better grounded, and lowers cleanly. Then: what the
lowering costs, and whether it can be proved.

| Surface | (a) Size for the trial's task | (b) A misspelled word | (c) What it adds over the TOML | Lowering | Proved or tested |
|---|---|---|---|---|---|
| **Native TOML** and `--where` | 31 lines, about 890 bytes, 4 files | refused: `error[key.unknown]`, file, line, column, "did you mean `required`?"; the verdict falls to `unknown` | (baseline) | built | tested; provable once `Instance` is linked and the atoms are stated |
| **Turtle, RDFS, SHACL** | 25 to 32 lines, 1,967 to 2,515 bytes, 1 file | `sh:mincount` for `sh:minCount`: the graph conforms, no message | paths, joins and counts through SPARQL in a string; one graph for data, shapes and PROV | a Turtle reader (19 crates, or ours) and a profile; Core lowers to the same normal form; a SPARQL constraint does not lower at all | tested. "Means what SHACL means" needs a Lean model of SHACL and holds on whole input only |
| **Datalog rules** | 9 to 14 lines, 630 to 678 bytes, 1 file | a misspelled fact: no message, the record wrongly conforms; a misspelled body atom: an `info` note that the tool also prints for correct input, and the guardrail never fires | named derived words, joins, recursion | an evaluator of our own (no Rust engine is small, synchronous and takes rules at run time), three-valued, with its soundness proved | provable in principle and the most to prove; no Lean 4 formalisation with negation was found |
| **GQL graph type, PG-Schema, Omnigraph `.pg`** | about 5 lines (not parsed) | not tried: no offline parser | nothing: field ranges and counts are in `.pg` and in PG-Keys, not in GQL 2024; none has a guardrail, a provenance vocabulary or an unknown | a parser for a notation we would be defining by imitation | tested |
| LinkML, JSON Schema, CUE, TypeQL, Cedar, Nickel | not tried | not tried | see below | none proposed | n/a |

### Turtle with RDFS, SHACL and PROV-O

*The case for.* It is the one family where a vocabulary, the records, the
shapes, a validation report and a provenance record are all the same kind of
thing, an RDF graph. The owner's recollection is right: PROV-O is an OWL 2
ontology over RDF (W3C Recommendation, 30 April 2013; "with the exception of
five axioms, PROV-O conforms to the OWL-RL profile"), and SHACL shapes and
reports are RDF. A gate receipt, a citation with its line span, a premise
pin and a requested change were written this way for this RFC, 75 triples in
one graph with seven guardrails as SHACL-SPARQL shapes, and pySHACL judged
them: the citation read changed, the premise moved, the gated edge lacked a
current receipt, the gate found its live dependant. Models know the family:
all four trial authors wrote correct SHACL-SPARQL on the first try. Outside
tools exist. SHACL 1.2 adds shapes over reifiers, which is the standard
answer to a link with a status.

*The case against.*

- **One graph is one data model, not one meaning.** RDF Semantics is
  monotone entailment with no negation and no way to say a graph is complete.
  SHACL validates the graph it is given and answers with a Boolean. SPARQL
  has its own algebra. PROV-CONSTRAINTS defines validity by normalisation
  over PROV-DM, of which RDF is one serialisation among three. Lowering
  "to RDF" gathers the data in one place and leaves four definitions to
  bridge. The W3C bridges them in prose.
- **Partial input.** With the dependant's relationship file unread, so its
  triples absent, the gate shape reported nothing: by that shape the retirement was
  clear. This is the fixture's `c04` again, now on a guardrail.
- **A misspelling is not an error.** A predicate nobody defined is a
  legal triple. `sh:mincount` made the shape vacuous and the validator said
  `conforms`. For a file an agent writes, this is the family's worst
  property, and it is the open world working as specified.
- **Past SHACL Core, the surface is SPARQL inside a string.** "At most one
  live link" and the gate both needed it, in every attempt. A SPARQL
  constraint cannot be lowered into the calculus without a SPARQL evaluator
  and a Lean model of it. So the profile Writfold could lower is Core, which
  is what the TOML already says.
- **Size and position.** Two to nearly three times the bytes of the TOML for
  the same declarations. `oxttl` 0.2.5 reports a position for a syntax error
  and none for a parsed triple, so a semantic fault could name a node, not a
  line, unless the reader is ours.
- **It is moving.** SHACL 1.2 Core is a Working Draft of 26 November 2026.
  RDF 1.2 Concepts is a Candidate Recommendation Draft of 16 November 2026.
- **An engine is not small.** As measured in the standards decision: the
  rudof validator's closure is 234 crates with an async runtime and an HTTP
  client. One young crate, `purrdf` 5.1.0, claims a SHACL 1.2 validator with
  no such dependencies; its numbers are its README's and were not checked.
  And a tool quirk met while building the harness: pySHACL 0.40.2 refuses any
  SPARQL constraint whose text contains the letters "service", so a kind
  named `service` cannot appear in one.

*Verdict.* The best published reading, which is the role it has. Not a
better surface: larger, silent on misspellings, and its extra power arrives
in a form that cannot be lowered.

### Property graphs: GQL graph types, PG-Schema, Omnigraph `.pg`

*The case for.* It is the shape the inventory already has. An asset is a
node with a kind and fields. A relationship record is an edge with
properties, `status` and `evidence`, and edges with properties are native
here where RDF needs a node or RDF 1.2. The notations are the most compact
seen: one line per kind, one per relation, the count as `@card(0..1)` on the
edge. Omnigraph's constraints (`@key`, `@range`, `@card`, enums) are close to
the set Writfold has, enforced on every write. Neo4j shipped graph types as
generally available in 2026.06.

*The case against.*

- **There is little standard to adopt.** ISO/IEC 39075:2024 is sold, not
  published (CHF 227). Graph types are optional features in it (GG01 to
  GG26), and its feature list has no key or cardinality constraint. PG-Schema
  and PG-Keys, which have them, are a proposal for a second edition with a
  parser and no production implementation. `.pg` has no published semantics.
  Adopting any of these as a surface means writing our own reader for a
  notation we do not control: a dialect, with a borrowed look.
- **It stops at structure.** None has a guardrail language, a rule language,
  a provenance vocabulary, or an answer for a graph that was partly read.
  GQL's `UNKNOWN` is SQL's `NULL` inside one query.
- **No engine fits.** Neo4j embeds in a JVM. Kùzu's repository was archived
  in October 2025. The others are servers or young.
- **One file per name would go.** A compact schema file is one merge
  conflict for two agents adding two kinds.

*Verdict.* Nothing to adopt and one thing to remember: the record model
Writfold already has is a property graph, and its relationship records are
first-class. That is a reason to keep them as nodes in the export.

### Datalog-style rules

*The case for.* This is the strongest candidate on meaning, and the case
should be made in full. Facts and rules over a closed world are where the
other families' semantics meet: SPARQL has the expressive power of
non-recursive safe Datalog with negation (Angles and Gutierrez 2008); OWL 2
RL and the RDFS entailment patterns are Horn rules over one triple
predicate; and the Data Shapes group's own rules draft, now titled "SPARQL
1.2 RL" (Working Draft, 26 November 2026), calls itself "a Datalog-style
rules language for RDF" and requires stratification. In the trial it was the
smallest surface by half. It was also the only one in which an author could
choose what "has a link" means, by reusing a named word (`live`), and one
did. A declaration, a structural rule and a gate are the same kind of
sentence.

*The case against.*

- **It is a general rule language, and Writfold has declined one.** The
  calculus document lists "a general rule language over evidence" as not
  planned: "it is the removed assessed gate under another name". Rules over
  KB records are a different object with the same cost: each rule an author
  writes is decision logic no theorem covers. The proofs would cover the
  evaluator, never the rule.
- **It is two-valued.** The lift to unknown is the sketch above. It is
  provable and it is ours to prove. The Lean formalisation found
  (Tantow, Gerlach, Mennicke and Krötzsch, ITP 2025) checks proof trees for
  positive Datalog and has no negation. Stratified Datalog is formalised in
  Coq and Isabelle.
- **It fails silently too.** A fact with a misspelled predicate is a new
  predicate. A capital letter makes a constant a variable. Quoted text and a
  bare constant are different values.
- **No engine.** `ascent` and `crepe` are maintained and fix their rules at
  build time. `nemo` takes rules at run time and is not on crates.io, with a
  network client in its closure. `cozo` was last released in December 2023.
  A surface means an evaluator kernel of our own.

*Verdict.* Not a surface to offer. Its lesson is the one this RFC acts on:
define each derived word once and say everything else with it. That can be
done inside the calculus, for the eight atoms that exist, without giving
authors a rule language.

### The rest, briefly

- **LinkML.** A Python toolchain (90 packages) with no Rust implementation
  in use. Its generated shapes are closed where a Writfold kind leaves an
  undeclared key free. Its key names are already borrowed (`is_a`,
  `required`). One idea not yet borrowed: an enum value with its own
  description.
- **CUE.** Constraints as values that unify, closed by default. The
  implementation is Go; the Rust crates bind to it.
- **TypeQL (TypeDB 3).** Relations with named roles and `@card`, the closest
  notation to a relationship record. A server; no embedding.
- **Cedar.** Not a candidate surface: no recursion, no derived relations,
  permit and forbid only. It is the nearest relative in method: a Lean model
  of the language and differential random testing of the Rust against it.
  The second recommendation below is that method, pointed at the code
  Writfold cannot extract.
- **Nickel, Dhall, KCL, Rego.** Configuration or policy languages with an
  evaluator to own and no record model. Nothing to take.

## The authoring trial

Run at the coordinator's request as a small experiment for criterion (b).
It is not a benchmark pilot and proves nothing general.

**Design.** One task: add a kind `cache` under `workload` with a required
integer field `ttl_seconds` from 1 to 86400; a relation `caches` from a
service to a cache; at most one live `caches` link per service; and a
guardrail that a cache may be retired only when no service that is not
itself retired has a `caches` link to it. Three surfaces: the TOML, Turtle
with SHACL, and a Datalog rule syntax (clingo's) over a small fixed set of
predicates designed for the trial. For each, a reference of 43 to 93 lines
with one worked example about a different part of the estate (a Postgres
database, `depends-on`, a decommission gate). Four fresh subagents per
surface, two on Claude Haiku and two on Claude Sonnet, were given the
task and that reference only, one try, nothing run for them. Each answer
was then run through a harness checked beforehand against a reference
answer: 15 cases for the TOML on the dev.53 binary, 14 each for SHACL
(pySHACL 0.40.2) and Datalog (clingo 5.8.3).

**Result.**

| | TOML | Turtle and SHACL | Datalog |
|---|---|---|---|
| Attempts | 4 | 4 | 4 |
| Parse or load errors | 0 | 0 | 0 |
| Scored cases passed | 60 of 60 | 56 of 56 | 56 of 56 |
| Size | 31 lines, 885 to 907 bytes | 25 to 32 lines, 1,967 to 2,515 bytes | 9 to 14 lines, 630 to 678 bytes |
| Guardrail counts a closed link as a use (unscored probe) | 4 of 4 | 4 of 4 | 3 of 4 |

**What it shows, and what it does not.**

- No attempt failed, so the trial says nothing about which surface causes
  more mistakes. The task sat close to its worked example. A harder task
  with no example to adapt would be needed for that, and four attempts per
  surface would still be few.
- With a worked example to hand, an agent writes any of the three correctly.
  Familiarity from training (SHACL, Datalog) and a strict, documented reader
  (the TOML) both got to zero errors.
- **Diagnostics could only be compared by planting a misspelling**, since
  nothing failed by itself. The TOML reader refused it with a position and a
  suggestion. The other two accepted it and answered wrongly. This is the one
  clear difference on (b), and it favours the TOML.
- **The probe is D1 seen from the author's chair.** The task asked for a
  count over *live* links and a guardrail over links. In the TOML all four
  guardrails count a closed link, and no author could have written the other
  reading: `--where` has no way to say "a live link". Asked only to name
  anything unclear in the reference, three of the four TOML authors named
  exactly that ("it does not say whether `out:R` counts only live links");
  the fourth asked how a link's status is declared. In the Datalog surface the one author who reused
  `live` got the live reading.

The task, the three references, the twelve answers and the harnesses are
scratch files and are not checked in. The three cases of the audit are small
enough to replay from this page; #340 checks them in as fixture cases.

## Expressiveness as a cost

Where would more power at the surface be used, by whom, for what?

| More power | A named use | Verdict |
|---|---|---|
| "A live link" in a query | The guide's own decommission gate; the trial's guardrail; D1 | Needed. It is not new power: the vocabulary already has the word. Give the query the same one (#340) |
| A join or a path in `--where` | None named. "No service depends on a database another team owns" is the kind of sentence | Not now. The growth rule sends it to SPARQL over the export, outside Writfold's verdicts |
| `pattern` on a field | None named; the fixture's `m11` records the refusal | Not now |
| A kind that refuses undeclared keys (`sh:closed`, PG-Schema's default, CUE's default) | None named. It would catch a misspelled key in a *record*, which today is free | Worth remembering: it is the record-side twin of `key.unknown`. It would count against the trip-wire. Not proposed |
| Rules an author writes | None named | Declined before; nothing here reopens it |

Every surface that offered more (SPARQL in a shape, a rule) offered it in a
form that could not be lowered into the calculus as it stands, or that moved
decision logic into files no proof covers. The one gap an author actually
hit was a word the core already has and the query cannot say.

## Recommendation

**Keep the TOML as the only surface, keep the Lean calculus as the core, and
spend the effort on the core's reach.** Two issues, in order.

1. **[#340](https://github.com/writfold-dev/writfold/issues/340): one
   meaning for a live link, a present key and a fit, in the vocabulary and
   in `find --where`** (v0.6.0-dev.55, beside the assurance work). Law
   first, nothing wired until proved:
   - in `proofs/Calculus`, each `--where` atom stated over
     `Calculus.Instance`'s record model, with `live` and `present` each
     defined once and used by the counted place and by the atoms;
   - theorems that the atoms and the places agree: a record that `out:R`
     holds of has a live end the count sees, and the reverse on a whole
     input; `has:K` holds exactly when a required `K` would be present;
     `fit:` is `Instance.fit`;
   - kernels in `writfold-core` for `live` and `present`, linked, and the
     readers changed to call them;
   - D1 to D3 checked in as fixture cases that fail today.

   It changes what a shipped query says, so it carries its own amendment to
   the [queries RFC](2026-12-02-kb-queries-in-ontology-terms.md) and a
   `changes.md` entry, and it has the owner questions below.
2. **[#341](https://github.com/writfold-dev/writfold/issues/341): a
   prototype that tests the record readers against `Calculus.Instance`**
   (Later). Generate small KBs, ask the binary and the executable Lean
   definition for each record's fit, and report every difference. The
   reading code cannot be extracted and proved; this is the strongest check
   available for it, and D2 is the kind of difference it finds without
   being told where to look. Developer-only, like the interop fixture.

**What does not change.**

- The [standards decision](2026-12-02-ontology-standards-decision.md): native
  TOML is the only source, RDFS and SHACL Core are a derived reading, the
  growth rule applies. This RFC adds evidence for it and one correction to
  its record (the decision log there).
- **#330, `kb export`, goes ahead as designed.** It is the published
  reading, and RDF is the right form for it. Two things for its author to
  keep, both already in its scope: a relationship record stays a node with
  its status and evidence beside the derived edge, so a reader of the graph
  can tell a live link from a closed one; and nothing in it is read back.
  PROV export stays [#273](https://github.com/writfold-dev/writfold/issues/273),
  waiting for a consumer.
- No engine, no rule language, no second source.

**Consumers, named.** One exists: the interop fixture's pySHACL, which is
ours. Plausible and unnamed: a team's CI running a SHACL validator over the
export; someone asking the exported graph a question with SPARQL; an agent
harness validating an asset file with a JSON Schema. None has asked. That is
why a standard is a reading here and not a surface.

## What would change this

- A named team whose shapes or schema are authoritative elsewhere, where the
  importer of [#337](https://github.com/writfold-dev/writfold/issues/337)
  has been tried and the round trip costs them: reopens reading SHACL Core.
- A harder authoring trial in which the TOML loses clearly on mistakes:
  reopens the surface question for whichever notation wins.
- A guardrail somebody needs that takes a join: reopens a wider `--where`,
  and only then is the term language of the sketch worth stating in Lean in
  general.
- GQL's second edition publishing graph types with keys and counts, and an
  embeddable engine that reads them: reopens a graph-type notation.
- The W3C rules draft reaching Recommendation with a small Rust
  implementation: worth another look at rules over the export, still outside
  Writfold's verdicts.

## Unresolved questions

For the owner. The default is what #340 proceeds on.

1. **D1.** Should `out:R` and `in:R` count live links only, as `each_from`
   does? *Default:* yes. A gate written today with `out:` then stops
   treating a closed link as a use, which is what the guide's example means
   to say. A query that wants every link would need a new atom, and none is
   proposed until someone asks.
2. **D3.** One rule for "present". *Default:* `has:K` takes the rule of
   `required`, as the grammar reference already says it does.
3. **D2.** Should the `fit:` atom include counted relations? *Default:* yes,
   when the atom is used; the rows `find` prints without it stay as cheap as
   they are. The alternative is to keep it and rename what the page calls it.
4. **A harder trial.** Benchmark pilots are paused. *Default:* none is run.
   Say so if you want the surface question measured properly.

## Sources

Fetched on 2 December 2026 through a tool that summarises pages, so
quotations are as relayed and should be checked before being repeated.
Marked *memory* where not fetched.

- PROV-O, PROV-DM, PROV-CONSTRAINTS: W3C Recommendations, 30 April 2013.
  PROV Overview (Working Group Note, same date): PROV-O, PROV-XML and PROV-N
  are serialisations of the data model. No PROV term was found for a pinned
  source that has since moved.
- RDF 1.1 Semantics: Recommendation, 25 February 2014; "all entailment
  regimes must be monotonic extensions of the simple entailment regime". RDF
  1.2 Concepts: Candidate Recommendation Draft, 16 November 2026; triple
  terms and `rdf:reifies`.
- SHACL: Recommendation, 20 July 2017. SHACL 1.2 Core: Working Draft, 26
  November 2026 (`sh:reifierShape`; recursion still undefined). "SPARQL 1.2
  RL" at `w3.org/TR/shacl12-rules/`: Working Draft, 26 November 2026.
  SHACL-AF: Working Group Note, 8 June 2017.
- ISO/IEC 39075:2024 (GQL): published 12 April 2024; feature list as mapped
  by a vendor's conformance page, the standard's text not read. PG-Schema:
  Angles et al., arXiv 2211.10962. Neo4j graph types: Cypher manual, 2026.06.
  Omnigraph: its public schema and query pages. Kùzu: repository archived.
- Datalog: Angles and Gutierrez, ISWC 2008; Tantow et al., ITP 2025 (LIPIcs
  352); Benzaken, Contejean and Dumbrava, ITP 2017; Libkin, TODS 41(1), 2016;
  Console, Guagliardo and Libkin, KR 2016. Crate versions and dates from the
  crates.io API. That completeness statements with stratified negation give
  sound "complete" answers in general is *memory* (Razniewski and Nutt 2011);
  the sketch checks it only for its nine questions.
- Runs: the v0.6.0-dev.53 release binary; pySHACL 0.40.2 and rdflib 7.6.0
  from the interop fixture's locked environment; clingo 5.8.3.

## Decision log

- 2026-12-02: drafted at the owner's request as an exploration. Proposed,
  not accepted: it adopts nothing and reverses nothing, and it recommends
  #340 and #341, which carry their own decisions. During drafting the owner
  fixed that the Lean calculus is the core for everything and that any
  surface lowers into it; the report was written to that. The filename
  carries the day drafting started.
- 2026-12-02 (#340): the seam section ("Three places where they differ")
  is closed by #340, which takes the owner's questions 15 to 17 in #320 at
  their defaults and amends the queries RFC. The report itself stays a
  draft; nothing else in it changes.
- 2026-12-03 (#343, #341): a fourth seam, a link's `from` resolved by the
  count and not by `out:`, is closed by #343 (law R said of a link's end,
  the kernel `vocab::link_end`, one reader). The recommended differential
  replay is built as `scripts/instance-replay` (#341): on the branch build
  it agrees with `Calculus.Instance` on 1,000 generated KBs, and on the
  v0.6.0-dev.58 binary it finds 11, each that resolution. It replays
  `vocab check` only; the query atoms are left for when it is extended.
  The report stays a draft.
