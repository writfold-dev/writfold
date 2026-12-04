---
rfc: "2026-12-03-shared-record-semantics"
title: "One typed record interpretation: extend the semantic core beyond individual decisions"
status: accepted
implementation: in-progress
authors:
  - chatgpt
created: 2026-12-03
updated: 2026-12-04
issue: "https://github.com/writfold-dev/writfold/issues/345"
milestone: "v0.6.0-dev.67"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One typed record interpretation

## Summary

Keep the native structural TOML source and derived standards profile selected on 2 December. The real language is the Lean calculus; TOML is an authoring representation. Continue the semantic-core report's recommendations after #340, #343 and #341 shipped. A verified decision over facts is not a proof that a reader assembled the right facts. Prefer a measured, incremental common interpretation of the same captured records to another syntax debate or a new graph runtime.

## Proof obligations (before wiring)

Reuse Calculus.Instance, Where, Ontology, Entity and existing R/U/V/T/P laws. First inventory existing definitions and kernels; proposed names below are obligations, not promises of new APIs. Only new or changed pure decisions belong in writfold-core; no new law if an existing one suffices.

| Operation | Proposed theorem / obligation | Mutant |
|---|---|---|
| Resolve record and relationship ends | Positive referent has unique correct-sort source witness; exact ID precedence; ambiguity stays unknown | choose first alias; ignore ID precedence |
| Interpret status/presence/fit over one typed record | Instance and Where agree on identical inputs; live links only; counted places included | count closed link; accept invalid empty value; drop counted place |
| Account for record universe | Known absence requires complete relevant universe; read/parse failure cannot turn into empty successful normalization | drop unread/invalid member; mark partial whole |
| Consume the interpreted facts at a site | query, conformance, guard and admission reuse same facts/decisions; positive witness traced to source; no promotion of reported evidence | use stale revision; use wrong subject; alternate SQL predicate |
| Normalize identities | deterministic on equivalent source ordering, with stable revision and source identity | collapse two roots or two instances |

Specify inputs, outputs and the exact Lean statement, Aeneas-extracted kernel, link theorem and failing mutants for each new decision before implementation. Register claims, sorts if needed, and gate proofs before wiring. Totality and fault handling are explicit. Parsers, Git/file IO, SQL retrieval and source-span attachment remain tested/trusted; tests cannot establish universal parser correctness. Referent is a record or definition at one captured snapshot; universe is the relevant declared sources and inventory with explicit remainder; site is the existing query, lint, gate or admission with its existing posture.

## Evidence and problem

At dev.53 the vocabulary checker and query engine disagreed on a closed link, field presence and counted fit. #340 and #343 fixed the particular decisions and alias resolution. The [dev.60 replay](../../fixtures/instance-replay/results/v0.6.0-dev.60.md) used seeds 0..999 (6,940 records): dev.58 differed on 11 KBs; dev.60 on zero. Four planted faults were detected in the branch harness. This is bounded differential testing, not a verified reader, general correctness claim or proof that every caller shares interpretation. The semantic-core audit measured 115,634 lines in writfold-kb at dev.53; decisions can escape the proved kernel in per-verb assembly. #104 is the existing crate-boundary owner.

## Design

1. **Inventory before moving.** For each query atom, relationship count, fit, transition, gate and guard input, map source -> parser -> resolver -> typed facts -> kernel -> diagnostic/receipt. Record existing duplicated decisions, law links, trust boundary, universe/remainder and callers. Measure current module sizes, Tauten findings and dependency directions. Coordinate #104, not a competing crate reorganization.
2. **Pilot a shared semantic input boundary.** A minimal typed snapshot for a record family: source-root and revision-qualified identities, typed records/relationships, resolved/unresolved/ambiguous endpoints, live status and typed field presence, provenance and explicit coverage. Raw bytes/SQL remain at the edge; preserve invalid and unread membership. The input is derived; no new authoritative store, no mandatory companion, no wholesale IR rewrite. Reuse current normal form/typed IDs rather than duplicating them.
3. **One fact, multiple consumers.** Start with the shipped ownership/fit example. The checker, query, count, guard and write admission use the same interpretation at the same snapshot. Decisions about scope, revision and current evidence are not hidden inside SQL. Avoid recomputing expensive facts per row; measure overhead against current baseline, do not optimize away correctness. Gate status still reflects existing subject/site policy.
4. **Extend #341 as a developer assurance lane.** Preserve existing seeds, add independently held-out seeds, minimized counterexamples and generated malformed inputs, partial inventories, alias collisions, invalid values, lifecycle status, multi-root identity and revision drift. Compare named binary outputs with the executable Lean model for applicable fit/link/query results and guard expectations; test incremental vs rebuilt SQLite and equivalent order. Compare meaningful judgments, not incidental output formatting. Plant defects in both sides independently to ensure the harness detects them. Document coverage, runtime and trust boundaries; no new product dependencies. Keep recorded failures.
5. **Roll out only after pilot.** Adopt shared inputs in one consumer pair at a time, prove any new decision before wiring, retain cross-consumer fixtures, assess residual seams. #332 consumes shared identity, source and remainder abstractions but its first read-only slice need not wait for a wholesale refactor.

## Future expressiveness (not implementation scope)

Datalog-inspired named predicates, joins and recursion may be useful once a real user query cannot be expressed by the existing vocabulary. Keep the standards growth rule, including its structural trip-wire. A later research slice must start with named consumer queries, compare composition through existing commands/export, safe finite typed predicates and a Datalog-style surface, state termination/stratification and three-valued incomplete-scope semantics in Lean, and assess proof/diagnostic costs. Never treat missing facts as negated facts by default. No new syntax, arbitrary rule engine or dependency approved here.

## Compatibility and boundaries

Git remains authoritative and SQLite rebuildable. TOML and its normalized identities unchanged. No change to public schema/CLI until specified; preserve current AGENTS.md authority. No duplicate facts, graph server, importer or general inference runtime. Standard exports remain projections, not independent verdict authority.

## Rollout and acceptance

- #345 inventory and pilot; split further slices only after measured evidence.
- #104 owns crate boundaries; coordinate the pure/IO split with the pilot.
- #332 owns execution view; #116 checker input currency; #146 actual tool contract checks; #108 reviewed lesson reuse. Do not make all these depend on a single big-bang refactor.
- Acceptance includes proof links and mutants for new decision logic, gate/unit results, source-backed cross-consumer parity, published generated replay with counterexamples, performance/maintenance measurements and explicit residual trust boundary. No release commitment.

## Amendment, slice 1 (4 December 2026): theorems, identities and the elaboration boundary

Written from the decision-site inventory, [`docs/writfold/decision-sites.md`](../writfold/decision-sites.md)
(53 sites; site numbers such as R1 and P9 below are its rows). Nothing here is wired: this section is what
#357 implements. It adds no law to `proofs/Calculus` and no second record model.

**What the inventory changed in the proposal.** Every kernel is already linked. What is unlinked is the
*composition*: `Calculus.Instance.endsOf`, `outAtom`, `fit` and `KB.fromIs` have laws and model mutants, and
the Rust that plays their part is assembled per verb in `writfold-kb` (P9, Q6, P11, R2). So the pilot does
not add a normal form beside the calculus. It moves those compositions into `writfold-core` as kernels over
interned facts and links them to the definitions that already exist. `Calculus.Instance.KB` is the snapshot's
meaning; the typed snapshot in `writfold-kb` is only the carrier that one reader fills.

### Proof obligations (first)

The pilot family is the counted relation and fit of one asset (the ownership example): the ends of a subject
over one relation, read by `kb vocab check` (the counted place) and by `find --where` (`out:R`, `fit:W`).

**Kernel**, a new module `writfold_core::instance`, extracted with Aeneas. Positions index the snapshot's
assets; no text crosses the boundary.

```rust
/// A link's written end, resolved once for every reader (R1, law R).
pub enum End { One(usize), Ambiguous { at: usize, len: usize }, Missing }   // a range of `maybe`
pub struct Link { pub rel: usize, pub from: End, pub to: End, pub closed: bool, pub last: bool }
/// What was read: the family's universe is whole (law U); the relation's lifecycle was told.
pub struct Told { pub whole: bool, pub lifecycle: bool }
pub struct Ends { pub ends: Vec<usize>, pub whole: bool }     // targets in link order, repeats kept
pub struct Interpreted { pub ends: Ends, pub out: Fact, pub count: Fit }

pub fn from_is(end: &End, maybe: &[usize], subject: usize) -> Fact;                  // KB.fromIs
pub fn ends_of(links: &[Link], maybe: &[usize], subject: usize, rel: usize, told: Told) -> Ends;   // endsOf
pub fn out_atom(ends: &Ends) -> Fact;                                                // outAtom … none
pub fn count_place(ask: Ask, ends: &Ends) -> Fit;                                    // placed .yes (counted …)
pub fn interpret(links: &[Link], maybe: &[usize], subject: usize, rel: usize,
                 ask: Option<Ask>, told: Told) -> Interpreted;
```

`interpret` calls `ends_of` once and derives `out` and `count` from that one value; it reuses the linked
`vocab::live`, `vocab::counted`, `vocab::placed` and `account::search`. Out-of-range positions are read with
`get` and make the result not whole; totality is a theorem.

**The gather contract.** The link theorems are about a `Gathered` value (in `proofs/Writfold/Interpret.lean`):
a `Calculus.Instance.KB` together with the claim that the slices handed to the kernel are that KB read by
position. It is a hypothesis, stated once, and it is the trusted reader:

```lean
structure Gathered where
  kb     : Calculus.Instance.KB
  links  : Slice instance.Link
  maybe  : Slice Usize
  id     : Usize → String                                   -- position ↦ asset ID
  nodup  : (kb.assets.map (·.id)).Nodup                     -- the index sets duplicates aside (`dups`)
  ids    : ∀ i a, kb.assets[i]? = some a → id ⟨i⟩ = a.id
  ends   : ∀ i l, kb.links[i]? = some l → EndIs kb id maybe links[i].from (kb.endOf l.src) ∧
             (links[i].to = .One t ↔ l.target = some (id t)) ∧
             links[i].closed = decide (l.state.getD "" ∈ closedWords)
  whole  : Bool                                              -- = kb.whole; see coverage below
```

No theorem says the SQL or the JSON parser produced a `Gathered` value: that is tested (the replay lane and
the unit tests), and the theorems hold of whatever KB the reader did produce.

| Theorem | Law | Statement in prose | Reuses |
|---|---|---|---|
| `interpret_end_unique` | R | An end elaborated to `One i` names exactly the asset at `i`: by its own ID, or, when no asset has the text as an ID, as the only asset it is another name of. An ambiguity is `Ambiguous`, never a choice, and `from_is` says unknown of each asset it may be. | `link_end_implements`, `endOf_id`, `endOf_name`, `endOf_two_names`, `fromIs_ambiguous` |
| `interpret_agrees` | V | One call returns the model's `endsOf` exactly, and its `out` is `outAtom … none` and its `count` is the counted place, both of that same value. | `out_is_count`, `out_agrees_with_count`, `counted_implements`, `live_implements` |
| `interpret_absence_needs_whole` | U | `out = no`, and a misfit for a missing end, each need the universe whole, every link's liveness told, every live end resolved and no ambiguous `from` that may be the subject live or untold. | `absence_needs_whole`, `out_no_needs_whole`, `ends_ambiguous_not_whole` |
| `interpret_invalid_is_remainder` | U | A member that did not read or has an invalid word is a `remainder` member of the coverage: the universe is not whole, so no scan over it says "none" and no KB with it conforms. (Added by this amendment from #345's acceptance, "invalid input cannot become empty success".) | `remainder_never_whole`, `none_needs_whole`, `universal_yes_iff` |
| `interpret_order_free` | R | Permuting the assets, the links and the names of a KB whose asset IDs are distinct changes no end, no `whole`, no `out` and no fit. | `resolve_order_free` |
| `consume_same_facts` (one link per wired consumer: `_check`, `_where`) | P, V | Each wired consumer's verdict is a function of the `Interpreted` values of one snapshot; together: where `vocab check` conforms, `fit:misfit` and `fit:untyped` are "no" of every record, so `--expect none` holds over a whole scan. An interpreted fact is a declaration read: it carries no standing and meets no policy. | `fit_atom_eq_fit`, `count_misfit_matches`, `expect_none_needs_whole`, `execution_grant_never_observed` |

**Lean signatures** (sketches in the house style of `proofs/Writfold/Conform/Where.lean`; the binders are
the obligation, the proofs are #357's, and a statement that turns out false as written is corrected in this
RFC before its kernel is wired):

```lean
theorem interpret_end_unique (g : Gathered) (text : String) (e : instance.End) (i : Usize)
    (he : EndIs g.kb g.id g.maybe e (g.kb.endOf text)) (h : e = .One i) :
    ∃ a, g.kb.assets[i.val]? = some a ∧ g.kb.endOf text = .one a.id ∧
      (a.id = text ∨ ((∀ b ∈ g.kb.assets, b.id ≠ text) ∧ ∀ n ∈ g.kb.names, n.1 = text → n.2 = a.id))

theorem from_is_implements (g : Gathered) (text : String) (e : instance.End) (s : Usize)
    (he : EndIs g.kb g.id g.maybe e (g.kb.endOf text)) :
    instance.from_is e g.maybe s ⦃ r => factTri r = g.kb.fromIs text (g.id s) ⦄

theorem interpret_agrees (g : Gathered) (v : Vocabulary) (rd : RelationDecl) (a : Asset) (s rel : Usize)
    (ha : g.kb.assets[s.val]? = some a) (hr : v.relationDecl rd.name = some rd)
    (hrel : ∀ i l, g.kb.links[i]? = some l → (g.links[i].rel = rel ↔ l.rel = rd.name))
    (ask : Option vocab.Ask) (hask : ask.map askOf = rd.each)
    (t : instance.Told) (ht : t.whole = g.kb.whole ∧ toldBy (Table.of v rd.lifecycle) g t) :
    instance.interpret g.links g.maybe s rel ask t ⦃ r =>
      (r.ends.ends.val.map g.id, r.ends.whole) = endsOf v g.kb a rd ∧
      factTri r.out = outAtom v g.kb a rd.name none ∧
      ∀ k, ask = some k → fitOf r.count =
        placed .yes (counted (askOf k) (endsOf v g.kb a rd).2 (endsOf v g.kb a rd).1) ⦄

theorem interpret_absence_needs_whole (r : instance.Interpreted) (kb : KB) (v) (a) (rd)
    (h : (r.ends.ends.val.map id, r.ends.whole) = endsOf v kb a rd)
    (hn : factTri r.out = .no ∨ (fitOf r.count = .misfit ∧ r.ends.ends.val = [])) :
    kb.whole = true ∧ r.ends.whole = true

theorem interpret_invalid_is_remainder (ms : List Member) (h : Member.remainder ∈ ms) (rows und : Nat)
    (rs : List Fit) :
    whole ms = false ∧ Scan.any ⟨rows, und, whole ms⟩ ≠ .no ∧ conforms (rs ++ [.untyped]) ≠ .yes

theorem interpret_order_free (v : Vocabulary) (kb kb' : KB)
    (ha : kb.assets.Perm kb'.assets) (hl : kb.links.Perm kb'.links) (hn : kb.names.Perm kb'.names)
    (hw : kb.whole = kb'.whole) (hb : kb.builtin = kb'.builtin)
    (hid : (kb.assets.map (·.id)).Nodup) (a : Asset) (r : RelationDecl) (l : Link) :
    kb.endOf = kb'.endOf ∧ (endsOf v kb a r).1.Perm (endsOf v kb' a r).1 ∧
      (endsOf v kb a r).2 = (endsOf v kb' a r).2 ∧
      (∀ rel to, outAtom v kb a rel to = outAtom v kb' a rel to) ∧
      fit v kb a = fit v kb' a ∧ linkFit v kb l = linkFit v kb' l

theorem consume_same_facts (v : Vocabulary) (kb : KB) (as : List Asset) (ls : List Link)
    (h : conforms (as.map (fit v kb) ++ ls.map (linkFit v kb)) = .yes) :
    ∀ a ∈ as, fitAtom v kb a .misfit = .no ∧ fitAtom v kb a .untyped = .no
```

`interpret_order_free` needs `hid`: `KB.endKind` takes the first asset with an ID. Two assets with one ID
are therefore never both in a snapshot; the second is a remainder member (as `dups` is today), which is the
"collapse two instances" mutant of the table at the top of this RFC.

**Mutants** (core mutants in `proofs/mutants.py`, each named with the theorem it breaks):

| Mutant | In | Breaks |
|---|---|---|
| `from-first-of-ambiguous` | `from_is`: an ambiguous end is its first member | `interpret_end_unique`, `from_is_implements` |
| `ends-count-closed` | `ends_of`: a closed or final link is an end | `interpret_agrees` |
| `ends-untold-is-live` | `ends_of`: an untold link is an end and leaves `whole` | `interpret_agrees`, `interpret_absence_needs_whole` |
| `ends-ambiguous-whole` | `ends_of`: an ambiguous `from` that may be the subject leaves `whole` | `interpret_absence_needs_whole` |
| `ends-unresolved-whole` | `ends_of`: a live link with no resolved end leaves `whole` | `interpret_absence_needs_whole` |
| `out-own-filter` | `interpret`: `out` computed from the links again, without liveness | `interpret_agrees` |
| `count-ignores-whole` | `count_place`: a missing end is a misfit in a partial universe | `interpret_absence_needs_whole` |
| `ends-out-of-range-whole` | `ends_of`: a position outside the assets is skipped silently | the totality theorem and `interpret_agrees` |

`interpret_order_free`, `interpret_invalid_is_remainder` and `consume_same_facts` are plain Lean over the
calculus; they are *derived* in `laws.md` terms and are guarded on the Rust side by the replay cases
"shuffled order", "invalid member" and "check against where" (plan below).

**Register.** `[[link]]` rows for `instance.from_is` (`Calculus.Instance.KB.fromIs`), `instance.ends_of`
(`Calculus.Instance.endsOf`), `instance.out_atom` (`Calculus.Instance.outAtom`), `instance.count_place`
(`Calculus.counted`) and `instance.interpret`; a `[[word]]` row for `instance.End` onto
`Calculus.Resolution`. **No `[[sort]]` row**: the snapshot is an internal type with no schema name, and no
CLI or JSON output changes in the pilot.

### Typed identities

One set, shared with the execution view (`writfold-execution-view/1`, E1 to E3); the pilot moves `Target`,
`Read`, `Root` and `Left` from `crates/writfold-kb/src/execution/` to a module both import, and adds nothing
beside them.

| Identity | Form | Today |
|---|---|---|
| Root | `kb`, or the repository's name; never a machine-local path | `execution/defs.rs:82` |
| Record | `<sort>:<root>:<id>`, sort `asset` or `relationship` (`Calculus.Thing`); inside a kernel, its position | the bare ID in `records.id` |
| Revision of a record | the digest of its file's bytes | `index/build.rs:51`, the view's `Node.revision` |
| Revision of a snapshot | the index pin: HEAD and the digests of the dirty inputs | `index::Pin` (`index/mod.rs:31`) |
| Source witness | `(path, line)` of the record or declaration | `Decl`, `edges.prov_path`/`prov_line` |

Two snapshots with different pins are different universes: no fact of one is used with the coverage of the
other. A gate that runs a query (G1) records the pin it read; binding it to the receipt is #116's, not the
pilot's.

### Record and relationship status, resolution, coverage, evidence

- **Record status** is `Read`: `read`, `unread` (the file did not parse, or its ID is claimed twice) or
  `missing`. An unread record stays a member with its path; it is never dropped.
- **Relationship status** is the existing three words: its state word, whether its relation's lifecycle was
  told, and `live` of the two (`Calculus.Instance.live`). Nothing new.
- **End status** is `Target`: `resolved`, `unresolved` or `ambiguous`, by the one resolver R1 for `from`
  and `to` alike. The SQL edge resolution (R3) stays as the index's own projection and is compared with it
  in the replay lane; the query-target resolver (R4) and the end-kind lookup (R5) are named seams, moved in
  a later slice, not silently changed.
- **Coverage** is a list of `account::Member`, one per file of the family (`judged` when read, `remainder`
  otherwise) plus one `remainder` for an index that is behind or a read that failed; `whole` is the linked
  `account::whole` of it. This replaces the three booleans U1, U2 and U3.
- **Evidence class.** Every interpreted fact is of class `declaration`: authored text, read. It has no
  standing, is never `checked`, and reaches a gate only through a receipt, as today (law P,
  `class_never_promoted`).

### What is not normalized, and how invalid input survives

Not normalized: a value's text beyond `Seen`/`Held` and its text when it is text (no number or boolean
coercion; `1.5` stays "other"); keys no declaration names; the `why` of a place; file bytes; free-text and
locator matching (`find` without `--where`); the vocabulary's own normal form, which is unchanged.

Survival rules, each a replay case:

1. A file that does not parse is a `remainder` member with its path. It is in no list of assets or links.
2. A record that parses and has a word of the wrong shape (`kind`, `type`, `from` or `to` present and not
   text) keeps the word as `Invalid`; its place is told unknown where anything is declared, so the record
   is untyped, never `free` (seam 5).
3. A value of the wrong shape for a typed field is the misfit it is today; it is not removed.
4. An end that resolves to nothing is `Missing` with its text; one that resolves to two is `Ambiguous` with
   both. Neither is rewritten to a guess.
5. A read that fails is a `remainder` member, never a count of zero (seam 6).

### The elaboration boundary

```
Git text, .writfold/vocabulary      authoritative
   │  index build, vocabulary load                 tested IO (parsers, SQL, Git)
   ▼
SQLite rows, Vocabulary             rebuildable projection
   │  elaborate: one reader, `vocab/snapshot.rs`   tested; calls link_end and scoped, decides nothing else
   ▼
Snapshot { roots, pin, assets, links, names, coverage }     typed carrier, in memory, per invocation
   │  intern: positions                            tested
   ▼
writfold_core::instance::interpret  proved (theorems above)
   ▼
Interpreted                         read by vocab check and find --where; no Connection in their signature
```

The boundary is the function type: a consumer that takes `&Snapshot` or `&Interpreted` and no `Connection`
cannot assemble its own facts. Nothing is stored; SQLite stays the only derived store and Git the authority.

## Implementation plan: the replay lane and the first extraction

### A. Replay lane (slice 1, #345; no product change)

Each step extends `scripts/instance-replay` and stays offline, outside `Cargo.lock`, the release image and
both gates.

1. **Baseline.** Run the existing seeds 0..999 on the current release binary. Record the binary's name and
   SHA-256, the commit of `proofs/Calculus`, the Lean toolchain, wall time per stage (generate, Rust, Lean,
   compare) and record counts. This is the cost baseline #345 asks for.
2. **Held-out seeds.** `--seeds heldout:N`: seeds drawn from SHA-256 of `writfold-replay-heldout/1` and a
   counter, disjoint from 0..999. The generator is not tuned on them; their first result is recorded as is.
3. **Families** (`--family NAME`, each also mixed into the default run): `malformed` (a `kind`, `type`,
   `from` or `to` that is a number, a list, `null` or missing; an asset or relationship file that does not
   parse; one ID in two files), `partial` (a kind, relation or lifecycle file that does not read; a
   vocabulary directory with a stray file), `alias` (an alias equal to another asset's ID; an alias of two;
   an alias as `to`; an alias as a query target), `drift` (commit, change one record, run again: the
   answers and the pin both move), `order` (the same KB written in shuffled file and alias order: identical
   answers; `interpret_order_free` on the binary).
4. **More comparisons.** Beside `vocab check`: `find --where` for `out:R`, `out:R=T`, `in:R`, `in:R=S`,
   `has:K`, `fit:W` and `is:K` against `outAtom`, `inAtom`, `hasAtom`, `fitAtom` and `isA`; `--expect
   none|some` against `Calculus.expect`; inside the binary, `out:R` against the counted place
   (`out_agrees_with_count`) and `fit:misfit` against `vocab check`'s rows (`consume_same_facts`); and
   `record link` against "refused exactly on an excess". Judgments are compared (yes, no, unknown; fit;
   exit code), not text.
5. **Incremental against rebuilt.** After each `drift` step, `kb index verify` must pass and every
   compared answer must equal the answer of a fresh clone at the same commit.
6. **Plants on both sides.** Keep the four model plants and add `ambiguous-target-none`,
   `invalid-is-free` and `whole-ignores-unread`. For the Rust side, named shim binaries under
   `fixtures/instance-replay/plants/` wrap the real binary and corrupt one judgment each (drop a misfit
   row, turn `unknown` into `none`, drop an alias): the harness must report every one. A plant that is not
   detected fails the lane.
7. **Shrinking.** On a difference, remove records, links, declarations and keys one at a time while the
   difference stays, and write the smallest KB to `fixtures/instance-replay/reproducers/<name>/` with the
   two judgments. Reproducers are replayed first on every run and are kept when fixed.
8. **Record.** `fixtures/instance-replay/results/v0.6.0-dev.66.md`: binaries, revisions, seeds, families,
   counts, each difference with its reproducer, the plant table, the runtimes, and for each of the seven
   seams of the inventory "confirmed", "cleared" or "not reached". A confirmed seam becomes an issue; it is
   not fixed in this slice.

### B. First extraction (slice 2, #357; proved before wiring)

1. **State.** Add `proofs/Writfold/Interpret.lean` with `Gathered`, `EndIs` and the theorem statements
   above; the plain-Lean ones (`interpret_order_free`, `interpret_invalid_is_remainder`,
   `consume_same_facts`) are proved first, since they need no Rust.
2. **Kernel.** `crates/writfold-core/src/instance.rs` with the signature above, unit and property tests
   (against a direct transcription of `endsOf`), no `unwrap`, positions read with `get`.
3. **Prove.** Extract; `Core.Instance.*_spec` in `proofs/Writfold/Instance.lean`; the link theorems in
   `proofs/Writfold/Conform/Interpret.lean`; rows in `proofs/laws.toml`; the eight mutants; regenerate
   `docs/writfold/laws.md`; `scripts/release claims` on `main`. Nothing below starts before this passes.
4. **Carrier.** `crates/writfold-kb/src/vocab/snapshot.rs`: one reader that fills `Snapshot` from the index
   and the vocabulary (assets, relationships, aliases and file statuses in one pass, ends through R1), with
   the shared identity and remainder types moved out of `execution/`. It replaces `count_ends.rs`.
5. **Wire `vocab check`.** `counted::places` reads `interpret(..).count`; `check::unreadable` becomes the
   snapshot's coverage. Old and new are compared in a unit test over the fixtures and in the replay lane
   before the old path is deleted.
6. **Wire `find --where`.** `out:R` reads `interpret(..).out` and `fit:W` the same fit; `eval.rs:248-275`
   and `counted::traced` are deleted; `listing::whole` reads the same coverage.
7. **Measure and report.** `scripts/kb_timing.py` against step A1's baseline; the replay lane clean on the
   release with every plant detected; a note in the results file on the sites still outside the boundary
   (`out:R=T` and `in:` through R4, the end-kind lookup R5, `record link` A3, export V4, the rows of plain
   `find` V3). Any answer that changes (seams 3 and 6 are expected to) is listed in `docs/guide/changes.md`
   in the same commit, with its reproducer.

## As built, slice 2 (v0.6.0-dev.67, #357)

What changed against the amendment above, in the order the work was done (calculus, kernel, reader):

- **The calculus first.** `Calculus.Instance.endPlace` reads an end's kind through `KB.endKindOf` (the asset
  `KB.endOf` names), so an end place and its count read one asset (`end_kind_is_count_end`, #379); this is the
  part of `interpret_end_unique` that concerns the end place. `listedEnd` says "no" of a kind no file declares
  only when the vocabulary read whole (`listed_end_no_needs_whole`, #384). A query's written target is
  `Calculus.Instance.overTarget` (`target_ambiguous_never_no`, `target_ambiguous_never_yes`, `target_one`,
  #380), which the replay's prelude had held as test code. `KB.whole` is documented as the amendment's
  coverage. Five core mutants (`end-kind-as-written`, `listed-end-ignores-whole`, `target-ambiguous-none`,
  `target-ambiguous-match`, `target-one-as-written`).
- **The kernel** is `writfold_core::instance` as sketched, with three changes: the end type is `Endpoint` (a
  kernel enum named `End` exists in `vocab`, and a new enum takes a name no other kernel enum has); positions
  index the snapshot's *nodes* (assets first, then any other end the index resolved a link to, such as a
  `code:` token), so `Gathered.id` is a map from positions to node IDs, assumed injective; and the scan of an
  ambiguous end's positions is a helper `among` returning a boolean. The gather contract is stated per link
  (`LinkIs`, with `EndIs` for an end) instead of one `Gathered` structure. Proved:
  `interpret_end_unique`, `from_is_implements`, `ends_of_implements`, `interpret_agrees`,
  `interpret_absence_needs_whole` (on the kernel and, as `interpret_absence_needs_whole_kb`, in the KB),
  `interpret_invalid_is_remainder`, `consume_same_facts` and, for the wired pair,
  `consume_same_facts_where` (one call: `out:R` is "no" exactly when the `some` count is a misfit, unknown
  exactly when it is untyped). Nine kernel mutants: the eight of the table above (`from-first-of-ambiguous`
  now picks the ambiguity in `from_is`) and `out-ignores-whole`.
- **`interpret_order_free`** is proved over a `Reordered` pair of KBs (assets, links and other names
  permuted; coverage and built-in types kept), with `resolve_perm`: `resolve` is order-free in all three
  outcomes, which `resolve_order_free` (two `one` answers) did not say.
- **The reader** is `crates/writfold-kb/src/vocab/snapshot.rs`, built once per session; `count_ends.rs` is
  deleted. `kb vocab check`, `fit:`, `out:R`, `kb context`, `kb export` and every record row's `vocab=` flag
  read `Snapshot::facts`. The coverage is the amendment's (asset and relationship files; unparsed, an ID
  claimed twice, or a non-text `kind`, `type`, `from` or `to` is a remainder member; an index behind is one
  more), and it replaces U1, U2 and U3. A non-text word is kept and its place told unknown (rule 2, #383).
  The end-kind lookup R5 resolves through R1 (#379); the query target R4 keeps its resolver but an
  ambiguity is read per candidate (#380). `out:R=T`, `in:R` and `in:R=S` still read the index's edges,
  over the snapshot's coverage and without a remainder member's edges.
- **#382** (owner decision asked): the row flag is the counted fit, so `find` and `vocab check` read the same
  facts; admission keeps "only an excess is a witness" (A1 to A3 are unchanged).

## Decision log

- 2026-12-03: owner requested RFCs/issues after dev.60 review. Draft proposal for grooming; no language decision reopened and no implementation accepted by this PR.

- 2026-12-03: accepted for slice 1 by the standing rule (#359 grooming): the decision-site inventory, the kernel signature and exact Lean statements (`interpret_end_unique`, `interpret_agrees`, `interpret_absence_needs_whole`, `interpret_order_free`, one `consume_same_facts` link per wired consumer) are written into this RFC before any decision logic is wired (#345, v0.6.0-dev.66). The pilot (#357, dev.67) is accepted when that amendment lands.

- 2026-12-04: slice 1 amendment written from the decision-site inventory (`docs/writfold/decision-sites.md`, 53 sites): the kernel signature (`writfold_core::instance`), the `Gathered` contract, the Lean statements and the mutants, the shared identities, and the plan for the replay lane and the first extraction. One statement is added to the five named on 3 December, `interpret_invalid_is_remainder`, from #345's acceptance; `consume_same_facts` is stated for the pilot's two consumers. The Lean signatures are sketches that no `lake build` has checked. No decision logic is wired by this amendment (#345). The extended replay run is still to be recorded.

- 2026-12-04: plan A (the replay lane, slice 1) built and recorded on the v0.6.0-dev.65 release ([results](../../fixtures/instance-replay/results/v0.6.0-dev.66.md)): 34 of the 53 sites exercised; seams 1 to 5 confirmed, each with a shrunk reproducer and an issue (#379 to #383), seams 6 and 7 not reached; one model defect, `Calculus.Instance.listedEnd` (#384). Seam 1 is shared by `Calculus.Instance.endPlace`, so `interpret_end_unique` (#357) must cover the end place as well as the count. The model reading of the gather (`scripts/instance_replay/model.py`) takes `KB.whole` as this amendment's coverage (asset and relationship files, IDs claimed twice, non-text words), not the calculus' "every relationship file parsed".

- 2026-12-04: slice 2 built for v0.6.0-dev.67 (#357, with #379 to #384): the calculus corrected first (`endPlace`
  through `KB.endKindOf`, `listedEnd` under law U, `overTarget`), then the kernel `writfold_core::instance`
  proved and calibrated, then one snapshot reader wired into `vocab check`, `find --where` and the row flag
  (see "As built, slice 2"). Every theorem of the amendment is proved; the gather stays the stated hypothesis.
