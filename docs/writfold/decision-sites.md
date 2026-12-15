# Decision sites: where a record is interpreted

The inventory [#345](https://github.com/writfold-dev/writfold/issues/345) asks for before anything moves
([RFC](../rfcs/2026-12-03-shared-record-semantics.md), slice 1). Read on `c1cda495` (v0.6.0-dev.64 plus two
commits) by reading the code; nothing was run, and no behaviour is changed by this page. Paths are under
`crates/writfold-kb/src/` unless they start with `crates/`, `proofs/` or `docs/`.

A [second family](#second-family-read-evidence-the-source-of-a-universe-staleness-the-receiver) of 21 sites
([#378](https://github.com/writfold-dev/writfold/issues/378)) was read on `5b3cab67` (v0.6.0-dev.66 plus two
commits), again by reading only: the session ledger, the source of a universe, staleness and the receiver.

It answers one question for each place the product decides something about an asset or relationship record,
a query over them, a write of one, or an edge of the execution view: **who decides, on which input, over
which universe, with which witness, and is that decision the one a Lean theorem is about?**

## Summary

- **53 decision sites** in ten families (tables below). **25 are decided by a linked kernel**: the code in
  `writfold-kb` gathers words and a kernel with a link theorem in `laws/laws.toml` decides. **28 decide
  something outside a linked kernel**: 25 compose or adjust in `writfold-kb` (class C), 1 decides in SQL
  (class S), 2 are a process or parse boundary (class B). (Until #378 the count was 26 and 27: row W1 was
  classed K; see [Guard input](#guard-input).)
- **21 more sites in a second family** (#378): 7 in the session ledger, 5 on the source of a universe, 4 on
  staleness, 5 in the receiver. **At that snapshot** none was decided by a linked kernel: 16 were class C, 4 class
  B, and 1 declared out. They shared the shape of the bullet after next: a link theorem is true and its
  boolean inputs are decided by the caller. None is replayed. T3 now uses a linked kernel (#377).
- **Every kernel is linked.** `LAW_COVERAGE judged=178 declared_out=212 remainder=0 of 390`
  ([laws.md](laws.md)). The gap is not an unproved kernel. It is that the calculus's *composite* definitions
  (`Calculus.Instance.endsOf`, `fit`, `linkFit`, `outAtom`, `inAtom`, `hasAtom`, `fitAtom`, `KB.fromIs`;
  `Calculus.Execution.edges`, `anyEdge`) have laws and model mutants but **no shipped Rust linked to them**:
  [laws.md](laws.md) lists `out_is_count`, `out_no_needs_whole`, `ends_alias_counted`, `wf_decides` and every
  `execution_*` law with "Caught by" and no "Implemented by". The Rust that plays their part is assembled per
  verb in `vocab/counted.rs`, `vocab/places*.rs`, `matching/eval.rs` and `execution/mod.rs`.
- **The link theorems carry gather hypotheses nothing checks.** `link_end_implements`
  (`proofs/Writfold/Conform/Where.lean:65`) assumes `id` is "an asset has this ID" and `named` counts the
  distinct assets the text names; `live_implements` (`:46`) assumes `c` and `l` were computed from the status.
  Those are computed by SQL and string comparison in `writfold-kb` (R1, P1). The theorems are true; the
  hypotheses are the trusted reader.
- **Seven seams** where two sites read the same record differently, or an invalid input can read as a
  success, are listed under [Seams](#seams). The replay of v0.6.0-dev.66 confirmed five of them with a shrunk
  reproducer (1 to 5) and did not reach two (6 and 7); see
  [the results](../../fixtures/instance-replay/results/v0.6.0-dev.66.md).
- **The replay lane exercises 34 of the 53 sites** (marked ▶): from v0.6.0-dev.66 (#345) it also asks
  `find --where` with `--expect`, a plain `find`, `record link` and an incremental index against a rebuilt
  one, with plants on both sides. No gate, guard, execution-view or lifecycle-write site is replayed.

## How to read the tables

| Column | Meaning |
|---|---|
| Input | The normalized words the decision takes, as the site hands them over. |
| Universe / remainder | What "none" is said over, and how what did not read is kept. |
| Witness | The source a positive answer or a refusal cites. |
| Callers | The verbs that reach the site. |
| Lean | `L` a link theorem to the shipped kernel (named); `M` a calculus definition and laws with model mutants only, no link to the shipped code; `–` nothing. |
| Class | `K` a linked kernel decides and the site only gathers; `C` the site composes or adjusts a decision outside a kernel; `S` the decision is in SQL; `B` a process or parse boundary. `▶` the replay lane exercises it. |

Readers that stay tested IO and are not decision sites: the JSON and TOML parsers (`parse/`, `defs/`,
`vocab/decl*.rs`, `vocab/load.rs`), the SQL retrieval (`index/query.rs`, `index/schema.rs` Phase A), file and
Git IO, row rendering (`emit.rs`, `vocab/render.rs`), and the `why` text on a `Place`.

## The path of one record

```
Git text ──index/build.rs──▶ files, records(extra = raw JSON), refs, aliases        Phase A, tested IO
        ──index/schema.rs:106──▶ edges (to resolved in SQL: R3)                     Phase B, SQL
.writfold/vocabulary/*.toml ──vocab/load.rs──▶ Vocabulary{Group<Kind|Relation|Lifecycle>}   tested IO
Rec + Vocabulary + Connection
        ──vocab/places*.rs, counted.rs, live.rs, link_end.rs──▶ Vec<Place>          C: words found per call
        ──writfold_core::vocab::{placed, typed, counted, live, present, all}──▶ Fit K
        ──check.rs | matching/eval.rs | admit.rs | verbs/mod.rs | export/graph.rs──▶ row, count, exit code
```

There is no value between `Rec` (a row with its raw JSON as text) and `Place` (a judged word): each consumer
re-reads `rec.extra`, re-queries SQLite and re-resolves names. `Rec::field` (`index/query.rs:25`) parses
`extra` on every call and returns `None` both for an absent key and for JSON that does not parse.

## Sites

### Resolution (law R)

| # | Site | Decides | Input | Universe / remainder | Witness | Callers | Lean | Class |
|---|---|---|---|---|---|---|---|---|
| R1 | `vocab/link_end.rs:47-66` `resolve` | which record a link's `from` names | `id: bool` (SQL `EXISTS`), `named: usize` (distinct `aliases.record_id`) | all indexed records and aliases; an ambiguity is kept as `From::Ambiguous(ids)` | none (the IDs) | count (`count_ends.rs:66`), `out:`/`in:` (`link_end.rs:146`), unresolved links (`:176`), `record link` (`counted.rs:202`) | L `link_end_implements`, hypotheses `hid`, `h0`, `h1` unchecked | K ▶ |
| R2 | `vocab/link_end.rs:28-34` `From::is` | whether a link is from a given record: met, unknown (ambiguous and may be it), unmet | `From`, an ID | – | – | `link_end.rs:146-148` | M `KB.fromIs`, `fromIs_ambiguous` | C ▶ |
| R3 | `index/schema.rs:106-133` `PHASE_B_EDGES`; incremental twin `:138-165` | which record a reference's `to` names: ID first, else an alias of exactly one record (`HAVING COUNT(DISTINCT record_id) = 1`), `path:`, external tokens as written | `refs.token` | an ambiguous or unknown `to` writes no edge; found again as "unresolved" by `link_end.rs:164-183` | `edges.prov_path`, `prov_line` | every edge reader | – (the model's `Link.target` is given) | S ▶ |
| R4 | `matching/eval.rs:282-287` `end_id` through `index/query.rs:116-149` `resolve` | the record a query's `out:R=T` or `in:R=S` target names | text | exact ID, ticket, nine typed prefixes, aliases, then a locator substring; `Many` and `None` both fall back to the text as written | – | `find --where`, `delta --where` | – | C ▶ |
| R5 | `vocab/places.rs:40-46` `end_kind` | the kind of a relationship's end | the `from`/`to` text, looked up by ID only | `Err("is not an asset in this KB")` reads as an unknown listing, so untyped | – | `places_rel.rs:106`, `counted.rs:207`, `admit.rs:119` | M `KB.endKind` | C ▶ |
| R6 | `vocab/places.rs:77-97` `owner` over `vocab/names.rs:53` | the declaration a kind, relation or lifecycle name finds | counts in the own and root namespace | `Found::Many` and an unlisted directory become `Owner::Unread`; `Absent` needs the directory listed | the declaration's file and line (`Decl`) | every place, `Closes::named`, `is:`, `has:` | L `scoped_implements` for the choice; the `Many → Unread` mapping is `–` | C ▶ |

### Status, presence and places (laws V, T)

| # | Site | Decides | Input | Universe / remainder | Witness | Callers | Lean | Class |
|---|---|---|---|---|---|---|---|---|
| P1 | `vocab/live.rs:55-59` `Closes::live`; tables `:30-51` | whether a link counts | `closed`, `told`, `last` from the status and the relation's lifecycle | an unread lifecycle is `told = false`, so unknown | – | count, `out:`, `in:`, export, `record link` | L `live_implements`; `CLOSED` tied to `closedWords` by a test (`live.rs:89-95`) | K ▶ |
| P2 | `vocab/live.rs:63-80` `held`, `present` | whether a key is there | `Held` from raw JSON, `typed: bool` | raw JSON that did not parse is absent (`present(None, ..) = false`) | – | `required` (P3), `has:` (Q3), export | L `present_implements` | K ▶ |
| P3 | `vocab/places_kind.rs:61-80` `required` | a required key of the kind chain is present | P2 over the chain's kinds | `search(true, there)`: always whole | the kind's `Decl` | P11 | L `placed_implements`, `search_implements` | K ▶ |
| P4 | `vocab/places_kind.rs:129-171` `fields` | a typed field's value has its shape | `Shape`, `Seen`, `among` (computed here, `:138-141`) | unparsed JSON is `Seen::Unread` (untyped); an absent key adds no place | field line in the kind file | P11 | L `typed_implements`; the second fact for an integer with `allowed` (`:143-146`, `typed(OneOf, Text, hit)`) is `–` | C ▶ |
| P5 | `vocab/places.rs:116-149` `kind_place`; chain `places_kind.rs:35-45` | the kind is declared; its `is_a` chain reads to a root | `search(g.whole(), ..)` twice | `Group::whole` (U4); `Found::Many` is unknown (`:120`) | kind file or `KINDS` directory | P11 | L `placed_implements`, `is_a_implements` | K ▶ |
| P6 | `vocab/places_rel.rs:39-64` `state`; table chosen at `places.rs:156-166`, `places_rel.rs:182-186` | a state word is a state of its lifecycle | word, `Table` | `Table::Unread` is unknown; `Builtin` is not a place | lifecycle `Decl` | P11, `admit_state` (A4) | L `placed_implements` | K ▶ |
| P7 | `vocab/places_rel.rs:66-89` `type_place` | the relationship's type is declared or built in | type word | `Group::whole`; `Found::Many` unknown (`:71`) | `RELATIONS` directory | P11 | L `placed_implements` | K ▶ |
| P8 | `vocab/places_rel.rs:91-134` `end_place`; `:139-163` `listed_end` | an end's kind is one the relation lists | R5, the relation's words | an end that is no asset is unknown | relation `Decl` at the words' line | P11, `counted.rs:121` | L `is_a_implements`; the adjustment `(Unmet, unsure) → Unknown` (`:159-162`) is `–` | C ▶ |
| P9 | `vocab/counted.rs:61-88` `traced` | the live ends of a subject over one relation, and whether they are all of them | `Ends` (U2), P1 per link, R1 | `whole` starts at `Ends.whole` and is cleared by a live or untold ambiguous `from` (`:63-67`), an untold link (`:73-76`), an unresolved live end (`:84`) | each end's link files | P10, `counted::live` (V4), `refusal` (A3) | M `endsOf`, `ends_alias_counted`, `ends_ambiguous_not_whole` | C ▶ |
| P10 | `vocab/counted.rs:118-124` `applies`; `:137-171` `places` | a counted relation asks the subject, and the ask holds | `Ask`, `whole`, interned ends | P9 | the `each_from` line | P11 | L `counted_implements` | K ▶ |
| P11 | `vocab/places.rs:179-200` `judge_with` | a record's fit from its places | `Vec<Fit>`; `ends: Option<&Ends>` chooses whether counts are places | a record kind other than asset or relationship has no places; a relationship whose `type`, `from` or `to` does not read has none either (`places_rel.rs:174-177`), and no places is `free` | – | check, `fit:`, admit, every `find` row, context, export | L `fit_all_implements`; the `unknown` flag (`:190-194`) and "no places" are `–` | C ▶ |

### The accounted universe (law U)

| # | Site | Decides | Input | Callers | Lean | Class |
|---|---|---|---|---|---|---|
| U1 | `matching/listing.rs:47-50` `whole` | "none" may be said of a query | no file unreadable or duplicated (`index/query.rs:283`), index not `Behind` | `find --where`, `delta --where` | – (it is the `whole` hypothesis of `any_implements`) | C ▶ |
| U2 | `vocab/count_ends.rs:30-42` `Ends::load` | the relationship records are all read | no file under `inventory/relationships/` with `parse_status <> 'ok'`, and the read did not fail | count, `fit:`, context, export, `record link` | – | C ▶ |
| U3 | `vocab/check.rs:38-43` `unreadable` | how many records could not be told | files under `inventory/assets/` or `relationships/` that did not parse; a failed query reads as 0 | `vocab check` | – | C ▶ |
| U4 | `vocab/load.rs:52-54` `Group::whole` | a vocabulary directory is whole | listed in full and every file parsed | P5, P7, Q11 | – | C ▶ |
| U5 | `session.rs:125`, `emit.rs:277-280` | an answer is marked partial | unreadable files, index `Behind`, the answer's own `unknown` | every verb | – | C |

U1, U2 and U3 are three definitions of "everything read" for one record family. U2 ignores an index that is
behind and an unreadable asset file; U3 ignores a behind index and duplicated IDs; U1 counts all three.

### Query (`find --where`, `delta --where`)

| # | Site | Decides | Input | Universe / remainder | Witness | Lean | Class |
|---|---|---|---|---|---|---|---|
| Q1 | `matching/eval.rs:130-133` `kind:`, `state:` | exact authored kind; status in a list | `rec.field("kind")`, `rec.status` | `search(true, ..)`: always whole; an unparsed `extra` is "no kind", so unmet | – | L `search_implements` only | C |
| Q2 | `matching/eval.rs:66-73`, `:158-185` `is:` | the kind or one above it is the named kind | R6, `up`, flags | unread chain is unknown; a kind no file declares is unmet | the kind's file and line | L `is_a_implements` | K ▶ |
| Q3 | `matching/eval.rs:219-231` `has:` | the key is present as `required` reads it | P2, typed keys of the chain | unparsed `extra` is unknown | – | L `present_implements`; M `has_iff_present` | K ▶ |
| Q4 | `matching/eval.rs:137-150` field comparison | a value compares to a literal | `Seen`, `Op`, `Lit`, `same` | unparsed is `Unread` (unknown) | – | L `holds_implements` | K |
| Q5 | `matching/eval.rs:202-214` `fit:` | the record's fit is the word | P11 with counts, word | untyped is a doubt; no vocabulary is unknown | – | L `fit_is_implements`; M `fit_atom_eq_fit` | K ▶ |
| Q6 | `matching/eval.rs:237-277` `out:`, `in:` | a live link of the relation from or to the record exists | `link_end::edges` (R1, R2, R3), P1; the table of `from` × `live` (`:248-265`), hidden links (`:269-271`) | "none" is `search(self.whole, false)` unless a doubt or a hidden unresolved live link | `"src rel dst"` with the relationship file and line | M `outAtom`, `inAtom`, `out_is_count`, `out_no_needs_whole`, `out_ambiguous_never_no`, `in_ambiguous_never_no` | C ▶ |
| Q7 | `matching/eval.rs:101-118` `judge` | a record matches a conjunction | per-clause `Fact`; evaluation stops at the first unmet | – | the `via` lines of met clauses | L `negate_implements`, `matched_implements` | K ▶ |
| Q8 | `matching/listing.rs:65-88`, `:105-135` | rows, `undecided`, `answer=none` | counts, U1 | undecided records are counted, never shown | the rows | L `any_implements` | K ▶ |
| Q9 | `matching/listing.rs:93-101` `settle` | `--expect none` or `some` holds | rows, undecided, U1 | unknown exits 2 | the rows | L `expect_implements` | K ▶ |
| Q10 | `matching/listing.rs:139-169` `narrow` | which changed paths are judged | row section, record kind | a changed path that is not an asset now is `skipped`, noted | – | – | C |
| Q11 | `matching/check.rs` `validate` | a name is refused before any query runs | R6, U4 | an unlisted directory never refuses | column in the expression | – (tested) | C ▶ |

### Validation and display

| # | Site | Decides | Input | Callers | Lean | Class |
|---|---|---|---|---|---|---|
| V1 | `vocab/check.rs:57-82` `judged`, `:96-133` `summarise` | `vocabulary=` conforms, misfit or unknown | P11 with counts for every asset and relationship, U3 | `kb vocab check` | L `conforms_implements` | K ▶ |
| V2 | `vocab/since.rs:26` `off_table` | a state change since REV is on the table | T-kernel `way_of`, plus `writfold_change` and receipts read from the record here | `vocab check --since` | L `way_of_implements`; the on-record and receipt tests are `–` | C |
| V3 | `verbs/mod.rs:87-92` `record_row`; `vocab/counted.rs:175-182` `row` | the `vocab=` flag on a row | P11 **without** counts on every `find` row; **with** counts on `context` | `find`, `context`, most listings | as P11 | C ▶ |
| V4 | `vocab/counted.rs:103-115` `live`; `export/graph.rs:56` | the direct edges an export derives, and whether the count is told | P9; told is "whole, or the relation does not ask this subject" | `kb export --graph` | M `endsOf` | C |

### Admission (write sites)

| # | Site | Decides | Input | Witness | Lean | Class |
|---|---|---|---|---|---|---|
| A1 | `write/asset.rs:100` → `vocab/admit.rs:38-50` | `record asset` is written | P11 without counts over a pending `Rec` (`admit.rs:20-35`) | first misfit place, else first untyped, with its declaration (`:87-106`) | L `fit_admits_implements` | K |
| A2 | `write/link.rs:95-103` → `admit.rs:45-50` | `record link` is written | P11 for the pending relationship | as A1 | L `fit_admits_implements` | K ▶ |
| A3 | `write/link.rs:104` → `vocab/counted.rs:186-235` `refusal` | a link that would make an excess is refused | R1 (an ambiguous or failed `from` falls back to the text, `:202-205`), P9, `counted(ask, false, ends + to)` (`:221`) | the `each_from` line | L `counted_implements`; the early returns (`:192-218`) are `–` | C ▶ |
| A4 | `write/lifecycle.rs:149-161`, `:208` | `status --set` takes an edge | `way_of(final, false, listed, past)`, `gated::judge` facts, note | the lifecycle table | L `way_of_implements`, `change_implements`, `pass_named_implements` | K |
| A5 | `catalog/mod.rs:201` → `admit.rs:54-59` `row_refusal` | a catalog's wanted row fits | JSON parsed with `.ok()` for the state, then A1 | as A1 | as A1; the parse fallback is `–` | B |
| A6 | `vocab/next.rs:201-207` | the steps a record may take now | `way_of(final, to == from, listed, past)` | the lifecycle table | L `life_takes_implements` | K |

A4, A6 and V2 hand `way_of` its second word (`same`) differently: `false`, `to == from`, `false`.

### Gate input

| # | Site | Decides | Input | Lean | Class |
|---|---|---|---|---|---|
| G1 | `gate/exec.rs:77-78`, `matching/listing.rs:39-44` | a gate whose command is `find --where … --expect` | a child process with `WRITFOLD_RECORD`; it opens its own session and index, and the gate reads its exit code | L `gate_outcome_implements` for the exit code; nothing ties the child's snapshot to the gate's subject revision | B |
| G2 | `write/gated.rs:73-127` | the gates a lifecycle edge needs are met for this record | receipts bound to the record in these bytes | L `pass_named_implements` | K |
| G3 | `gate/record.rs:101` `judge` | a command gate's standing for a record subject | newest bound receipt, present definition and scope digest | L `gate_bound_record_implements`, `gate_state_implements` | K |
| G4 | `gate/premises.rs:129-151`, `gate/judged.rs:61-80` | a receipt still decides while its premises are at their revisions | recorded and present revisions | L `gate_premise_pin_implements`, `gate_premise_evidence_implements` | K |

### Guard input

| # | Site | Decides | Input | Lean | Class |
|---|---|---|---|---|---|
| W1 | `guard/require/fact.rs:16-53`, `gates.rs:18-65`, `saw.rs:171`, `prepared.rs:50`, `scope.rs:31-88` | one requirement's fact | run state, gate standings, the session ledger, invocation records | L `run_current_implements`, `gates_read_implements`, `saw_fact_implements`, `search_implements`, `applies_implements`; for `saw:` the kernel's `current` is decided before it is called (L1 to L3) | C |
| W2 | `guard/pre.rs:45-177`, `guard/site.rs:62-66`, `:142-201` | allow, ask or deny for a call | W1 facts, rule action, posture | L `decide_implements`, `guard_ruled_implements`, `guard_decide_all_implements`, `site_decide_implements`, `combine_implements` | K |

No guard requirement reads an asset or relationship record. The record family reaches a guard only through
a gate's standing (G1 to G3).

**W1 is class C, not K** (reclassed for #378; it was listed K). The rule of this page is that K means a
linked kernel decides and the site only gathers. For a `saw:` requirement the site does more than gather:
`saw.rs:171` calls `saw_fact(ledger, found == Witness::Current)`, and `found` is decided in
`guard/witness.rs` before the kernel sees anything: which lines count (L2), what a pattern names (L3) and
whether a read is still about the file's bytes (L1). `saw_fact_implements` is about the boolean it is
handed. The row's other branches (`run.current`, `gates.met`, `gate:<id>`, `invocation.prepared`, a rule's
`repos`) hand a kernel counts and flags they gathered; which gates are counted is N4. The row stays one
site, so the total stays 53; its parts are L1 to L7, N4 and T3 below.

### Execution view (`writfold-execution-view/1`)

| # | Site | Decides | Input | Universe / remainder | Lean | Class |
|---|---|---|---|---|---|---|
| E1 | `execution/defs.rs:183-210`, `words.rs:57-70`, `plan.rs:75`, `:171-173`, `records.rs:94-95` | a reference resolves: one readable file of the sort (resolved), none (unresolved), two (ambiguous) | counts of matching definitions | an unresolved edge stays an edge and is named in the remainder (`json.rs:81-97`) | M `resolveRef`, `execution_reference_unique`, `execution_unresolved_kept` | C |
| E2 | `execution/mod.rs:124-149` `members`, `whole`, `any` | "no such edge" over a scope | roots read, unresolved edges, things left over | `account::whole`, `account::search` | L `whole_implements`, `search_implements`; M `anyEdge`, `execution_absence_needs_whole` for the composition | C |
| E3 | `execution/standing.rs`, `words.rs:30-35` `Class::of` | the class an edge carries | the standing `plan::judge` gave, copied | – | M `execution_class_not_promoted` | C |

Its types are the ones the pilot reuses: the identity `<kind>:<root>:<id>` with the root `kb` or the
repository's name (`execution/defs.rs:82-84`), the revision as the digest of the file's bytes, `Target`
(`Resolved | Unresolved | Ambiguous`), `Read` (`Read | Unread | Missing`), `Root`, and `Left { scope, what,
why }` (`execution/mod.rs:49-114`, `execution/words.rs:41-88`).

`agent view`'s question (v0.6.0-dev.68, #358, `execution/ask.rs`) adds no site: "is there an edge of this
relation from this node" is `out:R`, decided by the pilot's `instance::interpret` over the view's edges
(each a link never closed, its lifecycle told, an unresolved or ambiguous target `Missing`), and a named
end is `account::search` over the same ends. The gather is tested; the link is
`execution_ask_implements` (`Writfold/Conform/Execution.lean`) to `Calculus.Execution.ask`.

### Index

| # | Site | Decides | Lean | Class |
|---|---|---|---|---|
| I1 | `index/derive.rs:14-54` (`graph::plan`) | whether a refresh rewrites no edges, the affected files' edges or all | L `graph_plan_implements`; equality with a rebuild is a tested comparison (`index/verify.rs:152`), not a theorem | K ▶ |

## Second family: read evidence, the source of a universe, staleness, the receiver

Added for [#378](https://github.com/writfold-dev/writfold/issues/378), the sibling sweep of the feedback of
4 December 2026 ([#370](https://github.com/writfold-dev/writfold/issues/370), a user report from a gated
agent setup). Read on `5b3cab67`; nothing was run and no behaviour is changed. The columns are the ones
above. **Moves** names what happens to the site: the issue that moves the decision into a kernel or states
its law, `out` for a universe declared out with its reason, or `tested` when it stays tested IO.

21 sites: 16 class C, 4 class B, 1 declared out (N3). No site is K as it stands, and none is replayed. Some
are parts of rows above (W1, G2, G3), read more finely.

### Read evidence: the session ledger (7)

| # | Site | Decides | Input | Universe / remainder | Witness | Callers | Lean | Class | Moves |
|---|---|---|---|---|---|---|---|---|---|
| L1 | `guard/witness.rs` `find`; `digest_now` | a read is current, and for `saw:file.read.whole:` whether the current reads of one file reach its last line in the ledger's order | the lines L2 and L3 leave; for a `file.read` line its `digest`, its `lines` and the digest of the file at the line's absolute `subject` now | a line whose file differs, or cannot be read now, is kept as `Witness::Stale(path)` and is never current; a line with `digest: null` never is; with the whole asked, reads of one file are chained in order and a line without counts adds nothing (`Witness::Part`, `Witness::Untold`); every other kind is current on naming alone | the stale path, or the line the chain reaches, named in the refusal (`require/saw.rs`) | every reader of a `saw:` requirement (`require/saw.rs`) | L `read_witness_implements` (`Calculus.witnessed`) and `extent_chain_implements` (`Calculus.reach`) since v0.6.0-dev.70; grouping lines by file is tested | C | #371 (v0.6.0-dev.70) |
| L2 | `guard/witness.rs:56-69` `judged` | which lines count: since the last cut, by this actor, of this kind | `saw_since`, `saw_by`, the judged actor, the kind; the ledger's lines in file order | lines at or before the last `cut` are dropped under `cut` (`:58`); another actor's are dropped under `actor`; a `tool` ask reads lines of every kind (`:67`); a ledger that did not read in full is L7's | – | L1 | – (modelled in `spec/SessionLedger.tla`) | C | tested |
| L3 | `guard/witness.rs:38-53` `names` | what a pattern names: a shell line by the words of any of its simple commands, a read or write by a glob over its repository path, a tool by its name, a skill or spawn by an equal subject | the pattern; the line's `subject`, `path` and `tool` | a read with no repository path matches no glob (`:46-49`); a shell subject is the cut one (L5); no bytes for a skill, a spawn, a tool or a shell line, so a skill edited after its load still reads as loaded | – | L1 | – for which comparison a kind gets and for binding no bytes; the comparisons called are kernels (`command::named`, `scope::in_scope`) | C | tested |
| L4 | `guard/ledger.rs` `line` | what a read's line records: the absolute path uncut, its path in its repository, the SHA-256 of the whole file on disk when the line is written, after the call (`null` when unreadable), and the line counts the harness reported (`lines`, when the binding maps `file_read_lines`) | the event's kind, subject, working directory and result; the file on disk at write time | the range a read was given and the text it returned are not inputs; a file in no repository gets `path: null` | – | `kb hook post-tool-use` (`via: hook:claude-code`), `guard record` (`via: record:<harness>` or `record:flags`; `--lines`) | – | C | #371 (v0.6.0-dev.70) |
| L5 | `guard/ledger.rs` `line`; `guard/witness.rs` `names` | a subject that is not a read's is cut to its first 200 characters and marked `subject_cut`; the last command of a cut line is no witness | the event's subject | what is past the cut is not recorded; the last command of a cut line is left out, so a cut can only withhold | – | L4 | L `told_implements` (`Calculus.lineWitness`, `cut_only_withholds`, `cut_witness_is_whole`) ([the cut](#l5-the-200-character-cut-of-a-shell-subject)) | C | fixed in v0.6.0-dev.70 (#387; `ledger_cut.rs`) |
| L6 | `guard/binding.rs:122-145` `read`; built-in table `:85-95` | the kind of an event: the first list entry that names the tool (`:130`), else `tool` (`:131`); the subject is one named input field (`:133-134`) | the harness's event, the binding's lists | a tool no list names is of kind `tool`; no other input field is read, so a read's range arguments are not | – | the Claude Code hooks; `guard check` and `guard record` with `--from-event` | – (`Calculus.Event.kind` is given) | C | tested |
| L7 | `guard/require/saw.rs:123-143` `state` | reported, unreported or no session, handed to `saw_fact` as `Ledger` | the binding's `reports`, whether a session is known, how the ledger read | a partial ledger stays `Partial` (a match still meets, no match is unknown); an unreadable one, an unreported kind and no session are unknown; a ledger file that does not exist reads whole and empty (`ledger.rs:259`), so unmet | the reason text | `require/saw.rs:156` | L `saw_fact_implements` for the table; the mapping is unchecked | C | tested |

### The source of a universe (5)

| # | Site | Decides | Input | Universe / remainder | Witness | Callers | Lean | Class | Moves |
|---|---|---|---|---|---|---|---|---|---|
| N1 | `gate/checklist/generated.rs:269-325` `universe` | the facts of a generated checklist's universe | the scope gate's standing, the kept manifest's bytes, its `coverage` word (`complete` is the manifest's own word, `:178`), member paths against both scopes (`:289`), repeated names (`:290`), the member count | the manifest's members; a fact that fails gives `why` and no units (`:313-316`) | the manifest file; the `why` text | `generated::expand` from `gate/checklist/judge.rs:260` (every reader of a gate's state), `write.rs:181` (`gate cover`), `agents/target.rs:96` | L `universe_implements`; `complete`, `inside` and `distinct` are unchecked hypotheses | C | #375 |
| N2 | `gate/checklist/members.rs` `units`, `unit`, `member` | the units of a listing, and their names (`a~b`, one per pair; the id, one per member with `units = "each"`) | the member ids, sorted | under `pairs` fewer than two members makes no unit; with `empty = "allowed"` the checklist is then covered with none | – | N1's callers | L `pairs_implements` and `each_implements` (`Calculus.Enumerates`) since v0.6.0-dev.70, with `pairs_one_owes_nothing` stated | C | #375 (v0.6.0-dev.70) |
| N3 | a hand-written checklist's items against its `scope` | nothing: the items are statements, not paths | – | declared out in the claims register (`docs/guide/assurance.md`, the #219 row) | – | – | declared out | – | out: "uncovered path" cannot be computed from statements |
| N4 | `guard/require/gates.rs:28-43`; `plan/mod.rs:224-235` `owed`; `plan/fold.rs:142-153` `gates` | the gates a run owes at a guard: with a plan, the gates its steps name (an earlier loop round left out); else every defined gate | the fold of the run's plan records; the judged gate lines | an owed gate with no definition is unmet as undefined (`gates.rs:38`); none owed is not met (`:45-51`). The template is the walker's choice, bounded by `required.toml` and, at a receiver, `handoff.toml` | each unmet gate's line | `gates.met` | L `gates_read_implements` over counts; which gates are counted is unchecked | C | tested |
| N5 | `gate run NAME --record ID`: `gate/record.rs:56-73` `read`, `:101` `judge` | the record a receipt is about is the one the caller names; which records owe the gate is a lifecycle's `[needs]` (G2) | the named ID, the record's bytes | a receipt bound to another record or other bytes counts for nothing | the receipt | `gate run --record`, `status --set` through G2 | L `gate_bound_record_implements` for the binding | C | tested |

### Staleness (4)

| # | Site | Decides | Input | Universe / remainder | Witness | Callers | Lean | Class | Moves |
|---|---|---|---|---|---|---|---|---|---|
| T1 | `gate/checklist/unit.rs:14-19` `digests`, `:23-40` `currency` | which digests a unit's row is about now (the seed's and its two members'), and whether each is the recorded one | the universe (N1), the row's recorded three, the definition's digest | a member no longer listed has no digest now, so the row reads moved; a row with no unit digests is judged as before (`None`) | "X changed since this row" | `gate/checklist/judge.rs:115` | `units.unit_moved` is `[[out]]` (`laws/laws.toml:1554`) | C | tested |
| T2 | `gate/checklist/generated.rs:345-355` `rows_digest`, `:395-400` `members_digest` | what joins a generated row's digest: the definition's, and the members' ids, paths and digests in order | the expanded definition | – | – | cover rows written and judged | – | C | tested |
| T3 | `guard/require/fresh.rs` | `plan.fresh`: whether all done steps still hold | plan read result, stale and unread counts | done steps of the selected run, including splices, excluding superseded rounds; an unread fold is not empty | first stale step and first unread step with causes and remaining counts in `owes:` | guard rules requiring `plan.fresh` | L `plan_fact_implements` (`planfresh.plan_fact`); `plan.premise.stale` on told inputs | K | [#377](../rfcs/2026-12-05-plan-fresh.md); gathering tested in `tests/guard_plan_fresh.rs` |
| T4 | `plan/moved.rs:48-69` `find` | `!template-moved`: a spliced template's file has another digest than the run's snapshot, or is gone | each step's template name and snapshot digest; the template file now | a file that is absent or does not read is flagged too; a template given with `--from` is never flagged; the exit code is not raised | the note with both digests | `plan/mod.rs:194`, shown by `plan status` and `resume` | – (none found in `writfold-core`) | C | tested |

### The receiver (5)

| # | Site | Decides | Input | Universe / remainder | Witness | Callers | Lean | Class | Moves |
|---|---|---|---|---|---|---|---|---|---|
| V1 | `handoff/mod.rs:54-145` `check` | the verdict's inputs: the policy revision, the candidate and the run are the caller's arguments (`:57`, `:65-66`); `defined`, `approved` (`:94-95`) and `standing` (`:99-114`) are gathered here | the required set at the policy (V2), the run's filings, the candidate commit's scoped content | filings that did not read and a policy whose definitions could not all be read are handed to `checked` (`:132-133`); a checklist is forced to `attested` (`:111-114`) | the rows: definition path, receipt and its commit | `kb handoff check` | L `handoff_checked_implements`; the three are unchecked hypotheses, and the origin of each input is in no law | C | #376 |
| V2 | `handoff/policy.rs:80-109` `read`, `:111-121` `definition` | the required set and the definitions as read at the policy revision, from Git, never the work tree | the commit's tree | no `handoff.toml` there refuses; a definition absent or invalid there is carried with its reason; a failed read of the definitions sets `complete = false` | the path at the revision | V1 | – (tested IO) | B | #376 |
| V3 | `docs/guide/recipes/receiver/pre-receive:30-54` `receive` | the policy is the ref's old tip; `.writfold/` is overlaid from it; `required` is read with `sed`; a gate that fails to run is ignored until the check; the run is the receiver's | the pushed ref update, the receiver's KB | – | the check's rows | a push to the protected ref | – (five pushes in `apps/writfold/tests/receiver_hook.rs`) | B | #376 |
| V4 | `docs/guide/recipes/receiver/pre-receive:56-68` | creating or deleting the protected ref is refused; another ref is not judged | the ref name, the old and new IDs | a ref that is not the protected one passes unjudged | the refusal line | every push | – (tested) | B | #376 |
| V5 | `docs/guide/recipes/receiver/handoff-status.yml:24-58` | V3 again, in YAML, with the workflow file as one more input: it triggers on `pull_request` (`:25-27`), so the procedure is the candidate's copy | the pull request's base and head | – | the job's log | a pull request | – (not exercised: #373) | B | #376, then #373 |

One more site of this shape is already above: a gate whose command is a query is a second snapshot (G1,
seam 7).

**Now, [#376](../rfcs/2026-12-05-receiver-origins.md).** V1: `handoff/origins.rs` supplies
`receiver::received` (`received_implements` → `Calculus.received`) with four `given` fields for
`check`, except that both policy fields are `candidate` on a shared commit. V2: `receive` binds the
policy TOML and adjacent files at the old tip once; `check` still resolves adjacent files on disk.
V3–V4: the installed hook selects the protected update. `handoff/receive.rs` checks the exact ref
against the old OID, refuses creation, deletion and identical commits, runs the approved commands
in disposable checkouts and judges only its fresh run against the pinned candidate. The origins are
`approved, approved, own, own` under the [deployment conditions](../guide/receiver.md). These
bindings are tested IO (`handoff_receive.rs`, `receiver_hook.rs`), not proved isolation. The old V5
procedure is candidate-controlled and refused (`Calculus.forge_as_written_refused`). The [#373
wrapper](../guide/receiver.md#a-required-status-check) takes its procedure from the workflow revision,
checks the event pins and calls `receive` once (`receiver_status.rs`). The [GitHub trial](../guide/receiver.md#github-trial-14-december-2026)
observed the receiver checks on the candidate heads and four actual merge refusals, including
one with a second, candidate-controlled pass. This is evidence for that fixture, not a proof of
GitHub’s check selection or a guarantee for another repository.

### A refusal and its call (8)

Added for [#392](https://github.com/writfold-dev/writfold/issues/392) ([RFC](../rfcs/2026-12-04-refusal-accounts-for-its-call.md)),
read on `main` at `d02f3239`; **Now** says where each stands after v0.6.0-dev.69. The law is
`proofs/Calculus/Call.lean` (`Calculus.Call.witness`, `Call.carried`, `Call.account`); the kernels
`guard::call::witness` and `carried` are linked to it (`witness_implements`, `carried_implements`).

| # | Site | Decides | Lean | Class | Now |
|---|---|---|---|---|---|
| A1 | `guard/mod.rs:73-90` `reason` | what a guard rule's refusal names | – | C: dropped the command and the run | `guard/mod.rs` `refused`: the command (`refused for …`), `run <id> (<pointer>)`, and the way to another run; the words are tested (`tests/guard_refusal.rs`) |
| A2 | `guard/pre.rs:120-185` `judge` | one call's decision over its groups | L `guard_decide_all_implements` | K; the witness was not kept | K: each member's own decision is kept; `carried` counts the second line, `witness` marks `members` in `guard check --json` (`decide_all_has_witness`) |
| A3 | `guard/outbound.rs:83-128` `judge` | each member's class and the reasons | L `outbound_implements` | K; no member on a routed denial, no count | K: the denial names its command, `carried` counts the second line (`outbound_has_witness`) |
| A4 | `guard/delivery.rs:74-83`, `delivery_body.rs:91-95` | which member is judged with no policy | – | C: the first covered member | K: every covered member, through `outbound` under `pass` ([#393](https://github.com/writfold-dev/writfold/issues/393)) |
| A5 | `guard/delivery.rs:108`, `guard/require.rs:208-212` | which run a guard reads | L `pointer.level`, level discarded at `runs.rs:91`, `:109` | C: two gatherers | C: one gatherer, `runs::found_at`, keeps the level; the delivery guard still reads the event's directory, not each member's |
| A6 | `guard/status.rs:92` | when the deciding pointer is named | – | C: silent for the shared pointer | unchanged: `guard status` is not a refusal; open |
| A7 | `guard/stop.rs:71` | what a blocking stop rule's reason names | – | C: as A1 | the run and the pointer, as A1 |
| A8 | `guard/matched.rs:191` | a fifth directory in one call | – | C: documented | unchanged: judged as an unknown place, not yet printed as `not judged` (`Call.account`, `call_whole_iff`, has no site yet) |

### A rule's scope: the matchers (8)

Added for [#397](https://github.com/writfold-dev/writfold/issues/397) ([RFC](../rfcs/2026-12-04-rule-scope-words-and-patterns.md)),
read on `main` at `d02f3239`; **Now** says where each stands after v0.6.0-dev.72. Each matcher's `false`
is a pass (`Calculus.Site.decide`, the `noMatch` row). The law for the new keys is
`proofs/Calculus/RuleScope.lean` (`Calculus.hasWord`, `Site.appliesWords`); the kernels are
`writfold_core::rulescope` (`any_listed`, `word_fact`, `in_word_scope`, linked; `pattern_takes`, declared out).

| # | Site | Decides | Lean | Class | Now |
|---|---|---|---|---|---|
| M1 | `guard/rules.rs:205-207` `Rule::names` | a rule's first words name a command | `named_spec`; declared out | B: `false` is a pass, no doubt value | unchanged; the meaning of the first words is not widened. The words after them go through `command_has`/`command_lacks` (`guard/rule_words.rs` `judged`, `rulescope::in_word_scope`, L `in_word_scope_implements`): a word that did not read keeps the rule |
| M2 | `guard/matched.rs:170` | a `tools` rule names a tool | – | C: `==` | `rulescope::pattern_takes` (`pattern_takes_spec`, `takes_exact`: a name without `*` decides as `==`) |
| M3 | `guard/delivery_body.rs:71`, `guard/outbound.rs:159` | a listed or local tool | – | C: `==` | a listed tool: `pattern_takes`; a local tool: exact, a `*` in `local_tools` refused at load (`value.form`) |
| M4 | `guard/delivery_body.rs:137`, `guard/outbound.rs:140` | a route, a listed command, a `local` entry names a command | `named_spec` | B | unchanged for commands; a tool route: `pattern_takes`, a `*` before the end refused |
| M5 | `guard/paths.rs` `admits` | a `paths` glob takes the edited file | – | C | unchanged |
| M6 | `guard/matched.rs:172` `spawned` | a `spawns` pattern takes a spawn | a spawn that does not tell its type keeps the rule | C | unchanged |
| M7 | `guard/outbound.rs:26-37` `opaque` | a member runs its arguments | – | C: the delivery guard gives it the policy; a guard rule reads it as not named | unchanged: a stated miss for guard rules (RFC, unresolved question 1) |
| M8 | `guard/witness.rs:38-53` `names` | what a `saw:` pattern names | – | C: row L3 of the second family | unchanged; `saw:shell:` takes no word keys (RFC, unresolved question 3) |

### L5: the 200-character cut of a shell subject

The question #378 leaves open: can a command cut at 200 characters meet a `saw:shell:` requirement it should
not, or fail to meet one it should? Read from the code, then run by `crates/writfold-kb/tests/ledger_cut.rs`
(below): every row of the table behaved as read.

The cut is `chars().take(200)` on the subject of every event that is not a read (`guard/ledger.rs:73-76`):
it keeps a prefix. L3 then splits that prefix with the guards' command reader
(`writfold_core::command::pieces`, `crates/writfold-core/src/command/read.rs:159-221`) and compares whole
words (`command::named`, `crates/writfold-core/src/command/mod.rs:132-144`).

| Where the cut falls | What the reader does with the prefix | Reading |
|---|---|---|
| before a later simple command | the command is not in the line | fails to meet: a command that ran past character 200 is never a witness. The rule takes its action; a false refusal, not a pass |
| inside a single or double quote | an unclosed quote takes the rest as one word (`read.rs:101-109`, `:111-133`) | the quoted text stays one word of its command and never becomes a command of its own |
| inside a here-document's body | a body with no delimiter line consumes the rest (`read.rs:80-99`; `command/tests.rs:127-129`) | the body stays data: no line of it becomes a command |
| in the middle of a word | the word is shorter | **can meet when it should not**: `git push-mirror …` cut after `push` reads as the words `git push`, which `saw:shell:git push` names |
| inside a trailing `--help` | `git push --hel` is not `--help`, so the `--help` exception (`mod.rs:143`) does not apply | **can meet when it should not**: `… git push --help`, which the full line does not match, matches once cut |
| inside a quote that began a word of a command | the word ends at the cut | as the middle of a word: `git "push-all"` cut after `push` reads `git push` |

So, by reading: a cut in a quote or a here-document cannot turn data into a command, but a cut that
shortens a word can make a match the whole line would not make, and a cut before a command always loses it.
The first kind needs the cut to land exactly inside a longer word whose prefix is a pattern's word, at
character 200 of the line.

**Tested** (#378; no product code is changed). `crates/writfold-kb/tests/ledger_cut.rs` reports a command
through `kb hook post-tool-use`, padded so that character 200 falls at each place, and asks a rule that
requires `saw:shell:git push`:

1. inside a double-quoted argument and inside a single-quoted one holding `a; git push`: not met;
2. inside a here-document body whose line is `git push`, with the delimiter line past the cut: not met;
3. after a here-document, `git push` lying wholly past the cut: not met, with the ordinary "has not
   reported a shell command `git push`" refusal;
4. in the middle of a word (`git push-mirror`), inside a trailing `--help` and inside a quote that began a
   word (`git "push-all"`): **met** until v0.6.0-dev.70, where each whole line is not. Fixed by
   [#387](https://github.com/writfold-dev/writfold/issues/387), law first: a cut line is marked
   (`"subject_cut": true`) and its last command, which ran past the cut, is no witness
   (`Calculus.lineWitness`, kernel `extent::told`, `cut_only_withholds`); the test now asserts not met,
   and a command that ends before the cut still meets;
5. a line of exactly 200 characters ending in `git push`: met; of 201, cut to `git pus`: not met.

## Decision readings added after the inventories

These sites are not included in the historical counts above or the instance replay. The
[kernels](aeneas.md) decide over supplied facts; the CLI tests exercise what supplies them.

- [#422](../rfcs/2026-12-14-decision-drift.md): `readings::binding` compares the recorded
  design and the current material projection. `readings::evidence` counts the examined
  occurrences independently of the details selected. The readers own the unique source
  claim, byte digest, pin syntax, indexed order, cached verdicts and work remainder. A
  changed pin and a stale citation are independent of one another and of acceptance.
- [#139](../rfcs/2026-12-14-declared-disputes.md): `conflict::{live, scope, resolve}`
  take the endpoint states, literal comparisons and authored origin of a dispute.
  `conflict::report` accounts for gaps and retained witnesses. The relationship scan,
  duplicate-key detection, blob identity, successor walk inputs and matching of notices
  to actually rendered row groups (`emit/delivery.rs`) remain tested boundaries.

## Seams

Read from the code. None has been run; each names the replay case that would confirm or clear it.

1. **Four resolvers for one end.** A link's `from` is resolved by R1 (ID, then a unique alias; ambiguity
   kept), its `to` by R3 in SQL (same rule, ambiguity dropped to "no edge"), a query's target by R4 (ID,
   ticket, typed prefixes, aliases, locator substring), and an end's kind by R5 (ID only). A relationship
   written `from` another name of an asset counts for that asset (R1) and matches `out:` (Q6), while its own
   `from` place is untyped because R5 finds no asset with that ID. *Replay:* an alias as `from` with a
   relation that lists `from` kinds; compare the link's fit, the subject's count and `out:`.
2. **An ambiguous query target reads as "none".** `end_id` (R4) turns `Resolved::Many` into the text as
   written; no edge has that `dst`, so `out:R=T` is `search(whole, false)`: unmet on a whole KB. Law R says
   an ambiguity stays unknown. *Replay:* `out:R=T` and `in:R=S` with `T`/`S` another name of two assets.
3. **Three universes.** U1, U2 and U3 differ (above). With the index `Behind`, `out:R` withholds "none"
   (U1) while the `fit:` clause in the same expression and `vocab check` count over U2 as whole. *Replay:*
   an unreadable asset file with a counted relation; a held write lock.
4. **`fit` is two functions.** P11 with counts (`vocab check`, `fit:`, `context`, export) and without
   (every `find` row V3, admission A1/A2). A record `vocab check` lists as a misfit for a missing counted
   end shows no `!vocab` flag in `find`, and `record asset` admits a record `vocab check` then lists. The
   second is by design ("only an excess is a witness", `counted.rs:185`); the first is a display choice for
   cost. Neither is stated in the calculus, where `fit` always includes `countPlaces`.
5. **No places is `free`.** A relationship whose `type`, `from` or `to` does not read as text gets no
   places (`places_rel.rs:174-177`) and `Fit::all [] = free`; `Rec::field` cannot tell an absent key from
   JSON that does not parse. Whether the indexer can emit such a row is not established here. *Replay:* a
   relationship with `from` a number, a list, `null`, and missing.
6. **A failed read as zero.** `check.rs:38-43` maps a failed `COUNT` to 0 unreadable files, where
   `count_ends.rs:35-42` treats the same failure as "not whole". *Test:* fault injection on the query.
7. **A gate over a query is a second snapshot.** G1 runs the binary again; the child's index state and
   scope are its own, and only its exit code reaches the receipt.

**Closed in v0.6.0-dev.67** (#357, #379 to #384): seams 1 to 5. R5 resolves through R1 and the calculus's
`endPlace` reads `KB.endKindOf`; an ambiguous R4 target is read per candidate (`Calculus.Instance.overTarget`);
U1, U2 and U3 are one coverage (`vocab/snapshot.rs`); V3 is the counted fit; a non-text word is untyped and
a remainder member. P9, P10, Q5, Q6 (`out:R`) and V1, V3, V4 read `writfold_core::instance::interpret` (class K).
Seam 6 has one reader now (a failed read is a remainder member, never zero), not replayed. Still outside
the boundary: `out:R=T`, `in:` (edges, R3), A1 to A3, and seam 7.

**Replayed on v0.6.0-dev.65** ([results](../../fixtures/instance-replay/results/v0.6.0-dev.66.md)): seams 1
to 5 confirmed, each with a shrunk reproducer under `fixtures/instance-replay/reproducers/`; 6 and 7 not
reached. Seam 1 is shared by the model (`Calculus.Instance.endPlace` reads the end's kind by the written
text). The replay also found one model defect, not a seam: `Calculus.Instance.listedEnd` says "no" for a
kind no file declares even when a kind file did not read.

## Crate sizes, rebaselined for #104

Lines under `src/` on `c1cda495`, with #104's figures on `010420b`:

| Crate | Tier | #104 | Now |
|---|---|---:|---:|
| `writfold-kb` | edge | 49,268 | 80,019 |
| `writfold-core` | kernel | 10,394 | 16,602 |
| `writfold-tui` | edge | 11,873 | 11,876 |
| `writfold-app` | edge | 2,803 | 4,044 |
| `writfold-runtime` | edge | 3,562 | 3,838 |
| `writfold-xtask` | edge | 1,464 | 1,689 |
| `writfold-sources` | core | 1,588 | 1,684 |
| `writfold-domain` | core | 234 | 234 |
| `writfold` | edge | 156 | 156 |

With tests, `writfold-kb` is 124,483 lines (115,634 at dev.53, the RFC's figure). The directories this
inventory reads, with the files that mention `std::fs`, `std::process`, `std::env`, `SystemTime`, `rusqlite`
or `writfold_runtime` (#104's measure):

| Directory | Lines | Files | Touching IO |
|---|---:|---:|---:|
| `gate/` | 11,049 | 50 | 21 |
| `plan/` | 7,564 | 41 | 11 |
| `vocab/` | 6,019 | 35 | 9 |
| `guard/` | 6,012 | 35 | 8 |
| `write/` | 4,927 | 23 | 8 |
| `defs/` | 4,163 | 26 | 7 |
| `index/` | 2,225 | 9 | 8 |
| `execution/` | 1,198 | 8 | 3 |
| `matching/` | 1,048 | 6 | 1 |
| `parse/` | 889 | 5 | 0 |

26 of 35 `vocab/` files and 5 of 6 `matching/` files import no IO, but the nine that do include every place
reader (`places.rs`, `places_rel.rs`, `counted.rs`, `count_ends.rs`, `link_end.rs`): they take a
`Connection`. That is the boundary the pilot moves.

**Not rebaselined:** #104's 660 tauten warnings in `writfold-kb`. That needs `cargo tauten check`, which was
not run for this page (a proofs gate held the machine). `tauten-baseline.json` holds 2 entries, both in
`writfold-core` (TAU-N001 ×3, TAU-P003 ×4).

## Revising a plan after the inventories

[Plan revision](../rfcs/2026-12-15-plan-revision.md) (#110) has two sites:
proposal (including the locked recheck) and replay of each recorded cut.
`route::permutation` checks all slots, not merely steps that owe gates.
`reroute::admit` requires a nonempty matching parent and every basis fact.
`reroute::next` consumes a unique child or finishes with no stranded events.
`reroute::segment` checks checkpoint order and exclusive delivery use;
`reroute::inherit` selects the predecessor boundary on a return from a child.
`reroute::settled` distinguishes a recoverable pin from a stranded one and
refuses a close across either. Step and binding identities, matching a pin's
basename to a retry, checkpoint counts and parent paths are adapter facts.
The adapter owes the complete inventory, a one-to-one path map, the original
root and fixed facts, exact policy cuts and event epochs, and preservation of
whole step objects. The proofs do not authenticate the history or judge the
reason for a new order. An unresolved route cannot supply a current step.

## Recorded loop exits after the inventories

[The recorded-exit contract](../rfcs/2026-12-14-recorded-exits.md) (#429, #111)
has two sites: `gate/capture.rs` and `plan/comparison.rs`. Neither decides advancement or judges today's plan.

- **Capture.** `exit_capture::repository_key` selects a declaration from name
  and exact remote matches. `capture_exit` checks the selected filing and
  typed standing, not the printed gate word. The adapter owes an exhaustive
  declaration read and the *same* selected evidence, receipt and definition
  used for judgment. An absent witness must not change `plan again` admission.
- **Read.** `exit_history` checks sibling positions and fold facts before
  `bind_exit` binds each source. `exit_inputs` joins declared IDs to the
  receipt's premise revisions. `exits::compare` compares two observations;
  `exit_history::partial` accounts for gaps. The adapter owes one Git tree,
  exact paths and unique keys, checked snapshots and retained files, complete
  counts, correct interning and lossless encoding. Files and Git configuration
  are not authenticated by these proofs. Rewriting all the evidence together
  is outside the contract.

## Typed asset creation after the inventories

[#419](../rfcs/2026-12-14-typed-asset-fields.md) adds a guard to `write::asset::plan`,
not a vocabulary constraint. `ontology::asset_fields::field_problem` decides whether the
extra keys may be merged; a successful merge still goes through the ordinary pending
value and lifecycle checks. CLI parsing and option ownership, the exact kind chain,
which diagnostics ran, protected keys, interning and the bytes passed to admission are
tested separately. This guard is not in the historical replay counts below.

## What the replay lane exercises

`scripts/instance-replay` (#341) compared `kb vocab check --json` with `Calculus.Instance.fit` and
`linkFit`, and the totals: 19 sites (R1, R3, R5, R6, P1 to P11, U2 to U4, V1). Extended for #345 (v0.6.0-dev.66,
[results](../../fixtures/instance-replay/results/v0.6.0-dev.66.md)), it also compares, on the same KB:

- `find --where` atoms `out:R`, `out:R=T`, `in:R`, `in:R=S`, `has:K`, `fit:W`, `is:K` and their negations
  with `outAtom`, `inAtom`, `hasAtom`, `fitAtom` and `isA`, and `--expect none` with `Calculus.expect`:
  Q2, Q3, Q5, Q6, Q7, Q8, Q9, R2, R4, U1, and Q11's accepting path (atoms name declared keys only);
- the binary with itself: `fit:` with `vocab check`, `out:R` with R's counted place, and a plain `find`
  row's flag with `vocab check` (V3);
- `record link` (A2, A3) with a refusal written over `linkFit` and `endsOf`;
- after a committed change, the incremental index with a fresh clone and `kb index verify` (I1).

That is 34 of the 53 sites; none of the 21 sites of the second family is replayed. Plants: seven on the model side (`Prelude.lean`, `model.py`) and three shims
around the binary (`fixtures/instance-replay/plants/`). Not exercised: Q1, Q4, Q10, U5, V2, V4, A1, A4 to
A6, every gate, guard and execution-view site. Seams 6 (a failed `COUNT` read as zero) and 7 (a gate's
child snapshot) need a fault hook or a concurrent write, which a sequential replay of a named binary cannot
make.
