---
rfc: "2026-11-30-entity-specification-and-lifecycles"
title: "The sorts and law T, transitions: what Writfold's records are, how their states change, and a register that keeps Lean, Rust and the files together"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-11-30
updated: 2026-11-30
issue: "https://github.com/writfold-dev/writfold/issues/259"
milestone: "v0.6.0-dev.38"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Entity specification and lifecycles

The calculus states laws about judgments. It does not say what the judged
things are, and it has no law about a state that changes. This RFC adds
both, in the calculus, and nothing else: no new file format, no new
dependency, no rule language.

It lands in four slices. The first two change no verb and no output. The
sorts (#268) land with v0.6.0-dev.38's law slice. Law T (#269) lands in
v0.6.0-dev.40, after law L (#241) and after #103. The kernels that
backfill decisions made outside the core today (#270), the reopen on the
record (#271) and the documentation (#272) are v0.6.0-dev.41.

Law T builds on law L **as #241 lands it**. This RFC uses one thing of
#241: the type `Calculus.Passage` with its three answers (clean, on the
record, refused). It does not call `Calculus.pass` and fixes no signature
for it: `Life.change` takes law L's answer as an argument. If #241 lands
`Passage` under another name or shape, the sketches below follow it.

## The laws (calculus first)

### The sorts: no new law; law U, laws R and P said of Writfold's own records

`proofs/Calculus/Entity.lean`, plain Lean, importing `Calculus.Word`,
`Calculus.Evidence` and `Calculus.Referent` only.

```lean
/-- What a thing is in a history of work: something with bytes, something
that happened, someone, or what something was done by (PROV-DM's kinds). -/
inductive Role where
  | entity | activity | agent | plan

/-- How a sort is kept. -/
inductive Keeping where
  | createNew   -- written once under a new name; a merge adds, never rewrites
  | appended    -- one file that only grows
  | rewritten   -- one word in one file, changed in place; Git history is its log
  | authored    -- written by a person; Writfold writes no change to it
  | derived     -- rebuilt from the records; holds nothing they do not
  | local       -- this machine only, never a source of truth
  | external    -- bytes Writfold judges and does not keep
  | reported    -- a name inside another record; never a record of its own

/-- The sorts. Two schemas that share role, keeping, references and
lifecycle are one sort. -/
inductive Thing where
  | definition | subject | document
  | decision | investigation | ticket
  | run | planEvent | pin | invocation | candidate
  | receipt | statement | row | observation | post
  | event | index | scratch | actor

def Thing.role : Thing → Role
def Thing.keeping : Thing → Keeping
/-- A record of this sort stands for something on an evidence class. -/
def Thing.evidence : Thing → Bool
/-- The sorts a record of this sort may name. -/
def Thing.names : Thing → List Thing
```

`Thing` is as coarse as the laws need. About fifty schema names and the
KB kinds map onto these twenty sorts in the register; the Lean type does
not list schemas.

| Law | Doc comment | Kind |
|---|---|---|
| `Calculus.Thing.names_acyclic` | No sort names itself, directly or through others: references have no cycle. | new (prose in the agent-vocabulary RFC until now) |
| `Calculus.Thing.agent_never_stored` | An actor is never a record: it is a name some record reports (law S). | new |
| `Calculus.Thing.evidence_never_rewritten` | A sort that stands for something on an evidence class is written once or only grows: a new fact is a new record. | new; the storage half of "an earlier receipt is never relabelled" |
| `Calculus.use_needs_generation` | Generation precedes use, said without a clock: a verdict told about what a record names needs that thing found among what the reader holds. | derived from `unresolved_never_judged` and `resolve_one_mem` |
| `Calculus.evidence_needs_generation` | An obligation is answered only by a reference that grounds. | derived from `answered_iff_witness` and `answers_needs_ground` |

The last two are PROV-CONSTRAINTS' ordering rule in Writfold's terms.
Their statements:

```lean
theorem use_needs_generation (ws : Words W) (cs : List (Candidate ρ)) (f : Bool) (w : W)
    (h : settle ws (resolve cs).resolved f w ≠ ws.unknown) :
    ∃ r, resolve cs = .one r ∧ ∃ c ∈ cs, c.referent = some r

theorem evidence_needs_generation (w : Want) (cs : List Cited)
    (h : answered w cs = true) : ∃ c ∈ cs, c.grounds = true ∧ answers w c = true
```

They need no new kernel. The kernels that already implement `settle` and
`answered` gain them in their `laws` lists, so the laws page shows who
keeps the rule:

| Use (an edge of `Thing.names`) | Kernel, linked to | Gains | Interleaving side (TLA+) |
|---|---|---|---|
| candidate names an invocation | `invoke.bound`, `Calculus.settle` | `use_needs_generation` | `Invocation.tla`: `BoundOnlyWithIntent` |
| citation names a file at a revision | `referent.judge`, `Calculus.judge` | already `judge_needs`: a verdict other than unknown needs a resolved referent | none: one reader |
| checklist row names its evidence | `bind.answered_under`, `Calculus.answered` | `evidence_needs_generation` | none |
| done event names its receipts | `gate.state`, `gate.judge`, `Calculus.deciding` | already `deciding_mem`: the deciding record is one that was found | `RunGraph.tla`: `EvidenceNamed` |
| any create-new record and its own name | none (a protocol) | none | `KbWrite.tla`: `CreateNewNeverOverwrites` (a name is generated once) |

PROV-CONSTRAINTS' other two families need no theorem: typing is the
function `Thing.role` (one role each, so entity and activity are disjoint
by construction), and uniqueness of generation is the last row.

Two more theorems of this file arrive with law T (#269), because they
mention a lifecycle:

| Law | Doc comment |
|---|---|
| `Calculus.Thing.definition_has_no_life` | A definition has no states: a changed definition is a moved pin (3.1), never a transition. |
| `Calculus.Thing.rewritten_has_table` | A sort rewritten in place has a table of the changes Writfold writes, or is declared free. |

### Law T, transitions: new, in `proofs/Calculus/Life.lean`, built on law L

Law L answers one change. Nothing in the calculus says which changes
exist for a sort, what a sequence of them can never undo, or how a whole
remembers the manner of its parts. The kernels that decide these today
are declared out of the calculus in `proofs/laws.toml`: `decision.step`
("the decision-state transition table"), `policy.close` ("the core has no
weakest-class operation"), `plan.closed`, `plan.current`, `plan.stale`
("the plan's order"). Law T gives them a law.

```lean
/-- Which passages an edge takes. -/
inductive Way where
  | none      -- Writfold never writes this change
  | clean     -- only when every requirement holds
  | past      -- only by the named way past, with its reason
  | either

/-- A lifecycle: the states one sort moves through and the changes
Writfold writes. -/
structure Life (S : Type) where
  way : S → S → Way
  final : S → Bool
  final_absorbs : ∀ s t, final s = true → way s t = .none

/-- Law T: a state changes only along an edge of its table, and only by a
passage that edge takes. `answer` is law L's answer for this change. -/
def Life.change (l : Life S) (s t : S) (answer : Passage) : Passage

/-- A set of states no written change leaves. -/
def Life.Kept (l : Life S) (p : S → Bool) : Prop :=
  ∀ s t, p s = true → l.way s t ≠ .none → p t = true

/-- The first state that is not final: the cursor of an ordered plan. -/
def Life.firstOpen (l : Life S) (xs : List S) : Nat

/-- How a closed thing was closed: on evidence, by its weakest class, or
by the way past. A chain: checked, attested, waived, past. -/
inductive Manner where
  | on (c : Class)
  | past
def Manner.join : Manner → Manner → Manner      -- the weaker of two
def Manner.joinAll : List Manner → Manner       -- over none: `on .checked`
def Manner.clean : Manner → Bool                -- only `on .checked`

/-- What a reader says of one record: its state and manner, from the
records; and whether that still holds of the present. -/
structure Reading (S : Type) where
  state : S
  manner : Option Manner
  current : Tri
def Reading.refresh (r : Reading S) (now : Tri) : Reading S := { r with current := now }
```

| Law | Doc comment | Kind |
|---|---|---|
| `Calculus.Life.off_table_refused` | A change off the table is refused, whatever holds and whatever way past is asked for. | new |
| `Calculus.Life.change_only_withholds` | A table takes answers away; it never makes one: a change is law L's answer or refused. | mirrors `settle_only_withholds` |
| `Calculus.Life.past_edge_never_clean` | An edge taken only by the way past is never clean. | extends `past_never_clean` |
| `Calculus.Life.clean_edge_never_past` | An edge taken only cleanly has no way past. | new |
| `Calculus.Life.final_stays` | Nothing is written after a final state. | new |
| `Calculus.Life.kept_along` | A kept set, once entered, is never left by any sequence of written changes. | new |
| `Calculus.Life.cursor_never_back` | When every final state stays final, the first open place never moves back. | new (today a TLC mutant, `CurrentMovesBack`) |
| `Calculus.Manner.join_clean_iff` | A whole closed cleanly exactly when every part did. | mirrors `join_eq_pass` |
| `Calculus.Manner.past_absorbs` | One part closed by the way past, and the whole reads as closed by the way past. | extends `past_never_clean` |
| `Calculus.Manner.never_promoted` | The manner of a whole is never stronger than that of any part. | extends `class_never_promoted` |
| `Calculus.Reading.refresh_keeps` | Judging a record against the present changes whether it is current, never its state or its manner. | new; states `stale_never_current` once |

"A skipped or blocked step never becomes a pass" is `past_edge_never_clean`
with `final_stays` and `past_absorbs`. "An earlier receipt is never
relabelled" is already 3.3 (`class_never_promoted`,
`satisfied_only_by_current_pass`); `evidence_never_rewritten` and
`refresh_keeps` add the storage and the staleness halves.

**Instances**, each a definition in `Life.lean` with its kept sets proved
by `decide`:

| Lifecycle | Edges and their way | Final; kept |
|---|---|---|
| `Life.decision` (11 words) | the table of `decision.rs`, every edge `clean` | final: superseded. Kept: decided (neither draft nor proposed). `landing`, `regressed`, `other`: no edge in or out |
| `Life.step` | open → done: `clean`. open → skipped: `past` | final: done, skipped |
| `Life.candidate` | open → bound: `clean`. open → withdrawn: `past` | final: bound, withdrawn |
| `Life.run` | open → closed: `either`. closed → open: `past`. other → closed: `either`. other → open: `past`. No edge to the state it has | none final |

Not lifecycles, and listed on the page as readings under their existing
laws: a gate obligation, a checklist item, a citation verdict, a pin
(judgments of the present, 3.2 to 3.5, laws A, R, U); a loop round (a
bounded counter, `round.exit` linked to `Tri.all`); an invocation's words
(law R said of its live payloads, below).

### Kernels linked (`proofs/laws.toml`)

Step #268 (links unchanged; laws added to existing links):

| Function | Change |
|---|---|
| `invoke.bound` (implements `Calculus.settle`) | `laws` gains `Calculus.use_needs_generation` |
| `bind.answered_under` (implements `Calculus.answered`) | `laws` gains `Calculus.evidence_needs_generation` |

Step #269 (no Rust change beyond what #103 makes):

| Function | Today | After | Link theorem | Laws |
|---|---|---|---|---|
| `decision.step` | `[[out]]`, "the decision-state transition table" | linked: `Calculus.Life.way` at `Life.decision` | `decision_step_implements` | `off_table_refused`, `final_stays`, `kept_along` |
| `decision.writes` | `[[out]]` | linked: `Calculus.Tri.all` (the requirements of the edge) | `decision_writes_implements` | `Tri.all_eq_yes` |
| `policy.close` | `[[out]]`, "the core has no weakest-class operation" | linked: `Calculus.Manner.joinAll` | `policy_close_implements` | `join_clean_iff`, `past_absorbs`, `never_promoted` |
| `policy.all_passed` | `[[out]]`, "inside summary" | linked: `Calculus.Manner.clean` | `all_passed_implements` | `join_clean_iff` |
| `plan.closed` | `[[out]]`, "the plan's order" | linked: `Calculus.Life.final` at `Life.step` | `plan_closed_implements` | `final_stays` |
| `plan.current` | `[[out]]`, "the plan's order" | linked: `Calculus.Life.firstOpen` | `plan_current_implements` | `cursor_never_back` |
| `plan.stale` | `[[out]]`, "the plan's order" | linked: `Calculus.Reading.refresh` | `plan_stale_implements` | `refresh_keeps` |

`decision.State`, `policy.Close` and `delivery.Place` move from
`[[local]]` to `[[word]]`, each with the new key `life`. `LAW_COVERAGE`
gains seven judged and keeps a remainder of zero. `plan.advance` and
`plan.skip_check` stay linked to `Calculus.admit`: they move under
`Life.change` when they move onto `passage.pass`, which the run-records
RFC leaves to a later proved change.

Step #270 (new kernels):

| Function | Implements | Link theorem | Laws |
|---|---|---|---|
| `life.change` (new module `writfold_core::life`) | `Calculus.Life.change` | `change_implements` | `off_table_refused`, `change_only_withholds`, `past_edge_never_clean`, `clean_edge_never_past` |
| `runs.way` (new) | `Calculus.Life.way` at `Life.run` | `runs_way_implements` | `off_table_refused` |
| `runs.state` (new) | `Calculus.about` | `runs_state_implements` | `unresolved_unknown` |
| `invoke.state` (new) | `Calculus.resolve` | `invoke_state_implements` | `resolve_nil`, `resolve_one_agree` |
| `investigation.conclude` | `[[out]]` today; linked: `Calculus.Tri.all` | `conclude_implements` | `Tri.all_eq_yes` |

`runs.State` moves from `[[local]]` to `[[word]]` (onto `Calculus.Tri`:
is the run open). If #241 lands `runs.keyed` as a general count of
candidates at one level, `invoke.state` is that function and no twin is
added.

## Proof obligations

### Kernels (#270)

```rust
// writfold_core::life
pub enum Way { None, Clean, Past, Either }
/// Law T: off the table nothing is written; an edge takes only the
/// passages it allows. `answer` is `passage::pass`'s.
pub fn change(way: Way, answer: Passage) -> Passage;

// writfold_core::runs
pub enum Sidecar { Absent, Unreadable, Says(State) }
/// A run's state from its two files.
pub fn state(sidecar: Sidecar, manifest: State) -> State;
/// The way a run goes from one state to another.
pub fn way(from: State, to: State) -> Way;

// writfold_core::invoke
pub enum Lives { Prepared, Delivered, Conflicting }
/// An invocation's word, from the distinct payloads its live candidates hold.
pub fn state(payloads: usize) -> Lives;
```

`change`:

| `way` | `answer` | Passage |
|---|---|---|
| `None` | any | `Refused` |
| `Clean` | `OnRecord` | `Refused` |
| `Past` | `Clean` | `Refused` |
| otherwise | `a` | `a` |

`runs.state`, first row that applies:

| Sidecar | State |
|---|---|
| `Says(s)` | `s` |
| `Unreadable` | `Other` |
| `Absent` | the manifest's |

`runs.way`: to `Other`, or to the state it has: `None`. To `Closed`:
`Either`. To `Open`: `Past`.

`invoke.state`: 0 is `Prepared`, 1 is `Delivered`, more is `Conflicting`.

### Theorems

`proofs/Calculus/Entity.lean` and `Life.lean`: the laws above, each with
its doc comment.

`proofs/Writfold/Conform/`: the link theorems named in the tables.

`proofs/Writfold/Life.lean` (#270): `change_spec` (the table);
`reopen_needs_reason` (`way Closed Open = Past`, so a reopen is never
`Clean`); `same_state_unwritten`; `state_spec`;
`unreadable_never_open` (`state Unreadable m ≠ Open`);
`sidecar_decides` (`state (Says s) m = s`). `proofs/Writfold/Invoke.lean`:
`state_spec`, `two_payloads_never_delivered`.

Existing statements keep their names (`step_spec`, `close_spec`,
`current_spec`, `stale_never_current`); the links are derived from them.

### Mutants

| Mutant | Breaks | Step |
|---|---|---|
| `step-edge-any`: `decision.step(Draft, Accepted)` is `Some` | `step_spec`, `decision_step_implements` | #269 |
| `step-final-leaves`: `decision.step(Superseded, Draft)` is `Some` | `decision_step_implements` (through `final_absorbs`) | #269 |
| `close-forgets-waiver`: a close over passed and waived reads `Passed` | `close_spec`, `policy_close_implements` | #269 |
| `passed-ignores-skip`: `all_passed` over a skipped step is true | `all_passed_implements` | #269 |
| `closed-ignores-skip`: a skipped node reads open | `closed_spec`, `plan_closed_implements`, `plan_current_implements` | #269 |
| `change-past-off-table`: `change(None, OnRecord) = OnRecord` | `change_spec`, `change_implements` | #270 |
| `reopen-clean`: `way(Closed, Open) = Either` | `reopen_needs_reason`, `runs_way_implements` | #270 |
| `same-state-written`: `way(Closed, Closed) = Either` | `same_state_unwritten` | #270 |
| `unreadable-reads-open`: `state(Unreadable, Open) = Open` | `unreadable_never_open`, `runs_state_implements` | #270 |
| `two-payloads-delivered` | `two_payloads_never_delivered`, `invoke_state_implements` | #270 |

Shipped mutants of `plan.stale` and `decision.step` gain the new link
theorems in their broken sets. #268 has no mutant: it adds no kernel. Its
coverage rule has a test that fails when a schema literal has no row.

### Model

`spec/RunKey.tla` (written in #241) gains two actions in #270, before
#271 is wired: `Close(c, r)` and `Reopen(c, r)`, each under the write
lock, `Reopen` re-checking the key as a new run does. `OneOpenPerKeyPerClone`
must hold with them. Mutant `ReopenNoRecheck` must violate it. A probe,
`MergeTwoReopened`, must stay reachable: two clones each reopen a run of
one key, the merge holds two open runs, and `keyed` refuses to choose.

No other model changes. `KbWrite.tla` already covers a replace of one
file against an expected digest, which is how a stored word is written;
#270 confirms this against the kill test of "a status change" and says so
in `assurance.md`, or adds the missing action. A decision's word set
differently in two clones meets as a Git conflict on one line of one
file. That is the protocol; there is nothing to model.

### Tested and unproved

- The register checks in `proofs/law_coverage.py` (Python), with
  `proofs/test_law_coverage.py` extended: a schema literal without a row,
  a row naming no literal, a `life` that is not defined.
- `proofs/laws_page.py` writing `docs/writfold/entities.md`; the quality
  gate's `laws-page` step refuses a stale page.
- Reading a sidecar into `Sidecar`, and a manifest's word into `State`.
- Counting an invocation's live, distinct payloads.
- `name` and `parse` of each state enum: a round-trip test over its
  `STATES` array, as `decision.rs` has.
- The fold from plan events to nodes stays tested (#17 was declined); no
  new theorem rests on it.

### Referents, universes, sites

| Word | Referent (chosen by) | Universe | Remainder printed as |
|---|---|---|---|
| `SORT_COVERAGE` | the register `proofs/laws.toml` | every `"writfold-<name>/<n>"` literal and every KB kind name in `crates/` | `remainder=N` on the line; any remainder fails both gates |
| a run's state | the sidecar when it is there, else the manifest (`runs.state`) | the two files | an unreadable sidecar is said (`!sidecar-unreadable`), not skipped |
| `reopened` | one run (the run named) | n/a | n/a |
| an invocation's word | the distinct payloads of its live candidates (`invoke.state`) | the run's candidates as listed; an unreadable one is the delivery reader's own remainder | as today |

Site: changing a run's state is the site law L names in the run-records
RFC; this RFC adds the table in front of it and no posture.

## Summary

1. **The sorts.** A Lean file says what kinds of things Writfold keeps,
   which role each has (entity, activity, agent, plan), how each is kept,
   and which sorts it may name. Five theorems, two of them PROV-CONSTRAINTS'
   ordering rule derived from laws already linked to kernels.
2. **Law T.** One law for every state that changes: a change follows its
   table and takes only the passage its edge allows; final and kept
   states are never left; the cursor never moves back; a whole remembers
   the weakest manner of its parts; staleness never rewrites a state.
   Seven kernels move from declared out to linked.
3. **A register that binds the three layers.** `proofs/laws.toml` gains a
   `[[sort]]` table. Both gates refuse a schema name or KB kind that is
   in no row. `docs/writfold/entities.md` is generated from it, with a
   PROV column.
4. **Backfill.** A run's state from its two files, the table of a run's
   changes, and an invocation's words become proved kernels.
5. **Two visible changes.** Reopening a closed run needs a reason and
   keeps the close. A sidecar that cannot be read no longer reads `open`.

What does not change: every file format, schema name and citation token;
every verb's output apart from the two changes above; the rule that a
decision is a kernel linked to a law. No standard's machinery is adopted.

## Motivation

Checked on `main@df4a4629`:

- `calculus.md` section 2 gives "Objects" as five prose bullets. No Lean
  definition says what a gate, a run, a receipt or an invocation is.
- Of 162 functions declared out of the calculus, about 40 are lifecycle
  tables or order bookkeeping, and about 20 of the 81 local types are
  their state enums. Each is proved against its own table. Nothing fails
  when a new one arrives with no law.
- Two state decisions are made in `writfold-kb`, outside the kernel: a
  run's open and closed (`write/status.rs:137`) and an invocation's four
  words (`agents/invocation.rs:5`). The four words appear in a guide, an
  RFC and `spec/Invocation.tla`, and `writfold-core` has no type for
  them. An investigation's and a ticket's words are constants there
  (`write/status.rs:35`, `write/record.rs:15`) with no table.
- `status RUN --set open` rebuilds the sidecar from a fixed list of keys,
  so a reopen drops `closed` and `closed_note` (`write/status.rs:157`).
  Closing a closed run stamps it again and replaces the note.
- A run's state is in two files. `runs::state` reads "the sidecar's, else
  the manifest's, else `open`" (`runs.rs:35`), so a sidecar that is there
  and cannot be parsed reads as the manifest's `open`.
- About fifty schema names are string literals in the crates. No list of
  them is checked, and `kb-layout.md` omits six run-directory entries.
- Draft PR #260 answered the same request with standard languages: RDF
  and Turtle authoring, a SHACL checker, a PROV-O projection, an ODRL
  profile, SWRL later. Its own proof plan concedes that structural
  conformance decides nothing Writfold decides.

## Behaviour

### After #268 and #269

Nothing a user runs changes. The proofs gate prints one more line:

```text
LAW_COVERAGE judged=133 declared_out=155 remainder=0 of 288
SORT_COVERAGE judged=52 declared_out=11 remainder=0 of 63
```

(The counts are illustrative.) `docs/writfold/entities.md` exists: one
section per sort with its role, how it is kept, its schema names, the
Rust type that reads it, what it may name, its lifecycle and the kernels
linked to it, and its PROV reading.

### A run's state (#270)

- The sidecar is the run's state. The manifest's `state` is the word the
  run was born with; it is read only when the run has no sidecar file.
- A sidecar that is there and is not a JSON object, or holds no `state`,
  reads `other`: the run row is flagged `!sidecar-unreadable`, and a verb
  that needs an open run refuses as it does for any run that is not open.
- When both files hold a word and they differ, the sidecar's stands and
  nothing is flagged: a closed run's manifest still says `open` by design.

### Reopening on the record (#271)

```text
$ writfold kb status run-20261129T091500Z-4c1e2a --set open
writfold kb: refused: run run-… is closed (2026-12-02T10:14:00Z: done for now); reopening it is a change on the record: add --note TEXT [--by WHO]
$ writfold kb status run-20261129T091500Z-4c1e2a --set open --note "review found a missed case"
run run-20261129T091500Z-4c1e2a [open] Retry ledger connections reopened: review found a missed case (was closed 2026-12-02T10:14:00Z) @runs/run-…/writfold-run.json:4
```

- The sidecar keeps `closed`, `closed_note`, `closed_incomplete` and
  `closed_over` as they were, and gains `reopened`, `reopened_note` and,
  with `--by`, `reopened_by`. A later close writes the `closed*` keys
  anew and leaves the `reopened*` keys. So the file holds the last close
  and the last reopen; earlier ones are in Git history.
- A run with a key (#244) is reopened only when no other open run carries
  the key. Otherwise the reopen is refused and names that run.
- `--set` to the state the run already has writes nothing: exit 0 and
  the note `already closed` or `already open`. Today a second close
  stamps the run again and replaces its note.
- `close_requires` (#245) is not asked on a reopen: a reopen has no clean
  passage to ask it for.

### What an existing setup can notice

- After #268 and #269: nothing.
- After #270: a run whose sidecar cannot be read is shown `other` and
  flagged, where it read `open`.
- After #271: `status RUN --set open` on a closed run is refused
  without `--note`; a repeated `--set closed` no longer changes the
  stamp or the note. New sidecar keys `reopened`, `reopened_note`,
  `reopened_by`.
- After #272: nothing but documentation.

## Design

### The register

```toml
[[sort]]
sort = "Calculus.Thing.receipt"
schema = ["writfold-gate-receipt/1", "writfold-delivery-receipt/1", "writfold-check-receipt/1"]
rust = ["writfold_kb::gate::receipt::Receipt", "writfold_kb::deliver::receipt::Receipt"]
facts = ["gate.Recorded", "gate.Evidence"]
prov = "prov:Entity, wasGeneratedBy the run of its command, which used the subject and the definition"
note = "a superseded citation-check receipt may be removed; the newest decides"

[[sort]]
out = ["writfold-gate-scope/1", "writfold-kb-pin/1"]
why = "digest domain tags: hash inputs, not files"

[[word]]
type = "decision.State"
core = "Calculus.Life.DecisionState"
abstraction = "decisionState"
onto = "decisionState_onto"
life = "Calculus.Life.decision"
```

There is no `[[state]]` table. A state enum is a `[[word]]`, so the
existing rules already apply to it: its abstraction is onto, and a
function that returns it may not be declared out.

Two rules are added to `proofs/law_coverage.py`, in the pattern of the
existing ones:

7. Every `"writfold-<name>/<n>"` string literal in `crates/**/*.rs` and
   every KB kind name is in exactly one `[[sort]]` row's `schema`, or in
   one row that has `out` and `why` in place of `sort`. A row's `sort` is a constructor of
   `Calculus.Thing`. A schema in a row that no source file holds is an
   error. Prints `SORT_COVERAGE`.
8. A `[[word]]` with `life` names a definition under `proofs/Calculus`,
   and some `[[sort]]` row carries that lifecycle.

`proofs/laws_page.py` writes the second page in the same run, from the
doc comments of `Entity.lean` and `Life.lean` and the register.

### How the layers are held together

| Pair | Mechanism | Status |
|---|---|---|
| Law and kernel function | link theorem over the Aeneas translation; rules 1, 3, 4 | exists |
| Core word and Rust enum, state enums included | `[[word]]` with an `onto` theorem; rules 4 to 6 | exists; three enums move in with #269, one with #270 |
| Sort and schema names | rule 7 | new |
| Lifecycle and sort | rule 8 | new |
| State enum and the word on disk | `name`/`parse` round trip over `STATES` | exists for decisions; added per state enum; tested |
| Record struct and bytes | serde and golden files | exists; tested |
| Page and sources | generated; `laws-page` refuses a stale page | exists for `laws.md` |
| PROV column and sorts | one key of `[[sort]]` | new |

### Two ways of keeping, named

Run-side records are create-new: state is derived from them, a merge
adds, and the newest counted record decides (3.2). Four things are one
word rewritten in place, with Git history as their log: a decision, an
investigation, a ticket, and a run's sidecar. `Keeping` names both, and
`rewritten_has_table` requires the second kind to have a table or be
declared free:

| Rewritten word | Table |
|---|---|
| decision `status` | `Life.decision` |
| run sidecar `state` | `Life.run` |
| investigation `status` | declared free; the change to `concluded` asks `investigation.conclude` |
| ticket `status` | declared free: six words, any to any, a tracker's vocabulary |

Authored words Writfold never writes (an asset's `lifecycle`, a
relationship's `status`, a signature's `status`, a project's `phase`) are
`authored`: no table, and the register says so. Three records are neither
create-new nor a stated word, and the register's `note` names each: a
superseded citation-check receipt is removed; a queued `record` call
(`writfold-proposal/1`) is `scratch`, deleted when taken or dropped;
`candidate.md` is a draft a person may edit, and an edit after a check
makes that check stale by its digest.

### Which file says a run's state

Decision: the sidecar. The manifest is in the prototype's shape, which
knows only `open`, and Writfold writes it once. Reading is `runs.state`
above. The alternative, falling back to the manifest when the sidecar
cannot be read, is what the code does now; it turns an unreadable file
into an `open`, which law 3.5 forbids of any judgment.

### An invocation's words

`prepared`, `delivered` and `conflicting` are law R said of the distinct
payloads of the invocation's live candidates: none, one, several that
disagree. They are not a lifecycle: a withdrawal turns `conflicting` back
into `delivered`. `retried` stays what it is, a later invocation naming
this one. `invocation.bound` is unchanged and asks `single` of the same
count.

### The roles and the PROV column

| Sort | Role | PROV reading | Has no PROV term (kept as Writfold's own) |
|---|---|---|---|
| definition (gate, mode, template, skill, profile, rule) | plan | `prov:Plan` | class, accept |
| subject, document | entity | `prov:Entity`; a cited revision is a `specializationOf` the file | verdict |
| decision | entity | `prov:Entity`; `superseded_by` is `dcterms:isReplacedBy` | its state |
| run | activity | `prov:Activity`; its directory a `prov:Bundle` | open, closed |
| receipt, row, observation | entity | `wasGeneratedBy` the run of a command, which `used` the subject | class, issuer, outcome, currency |
| statement, post | entity | `wasAttributedTo` the name given with `--by` | that the name is reported |
| planEvent | entity | generated by the step's activity | manner |
| invocation | entity | an entity that is a `prov:Plan` for a worker Writfold did not observe | its words |
| candidate | entity | `wasDerivedFrom` its invocation | ready, bound |
| event | activity | a reported activity `wasAssociatedWith` the harness | class `reported` |
| actor | agent | `prov:Person`, `prov:SoftwareAgent` | never a record |

An agent profile is a plan, not an agent. A prepared invocation is an
entity, not an activity. No verb reads the column. An export
(`kb export --prov`, JSON with a fixed context, no RDF library) is #273,
in Later, and waits for a named consumer.

### A model evaluator is not a sort

A gate whose command asks a model is a gate. The evaluator is that run's
command: a software agent in PROV's terms, as `cargo test` is. Its result
reaches the checked class in the sense every command's does: Writfold ran
it on these bytes and read its exit status, and `unknown_exit` keeps an
abstention from reading as a failure or a pass. No class, sort or verb is
added for it, and model runners, policy bundles and qualification are not
Writfold's (#261 to #265 and draft PR #267, closed). One recipe shows
the seam (#266, reshaped). The open gap it shares with every checker, a changed
rubric that must make a receipt stale, is #116.

## Compatibility and reversibility

- #268 and #269 change files under `proofs/` and `docs/` only, and move
  register entries. Reverting is deleting two Lean files, the `[[sort]]`
  table, two rules and one page.
- #270: an older binary reads a run exactly as before. A newer binary
  reads an unreadable sidecar as `other`.
- #271: an older binary ignores the `reopened*` keys and, on its own
  reopen, drops them with the `closed*` keys as it does today. Mixed
  versions lose the record of a reopen, never the run's state. Roll the
  release out before relying on the keys.
- A KB with no closed run that is reopened sees no difference.

## Alternatives

- **Standard languages as the specification** (draft PR #260): SKOS,
  RDFS and Turtle authoring, a SHACL checker beside Vale, SPARQL, an ODRL
  profile or Cedar or Rego for admission, SWRL later. Declined:
  - *Rule languages.* SWRL and OWL RL are monotone Horn rules over an
    open world. They cannot say that the newest record decides (3.2
    withdrew such a rule because `[pass, fail]` derived a pass), that
    unknown never admits, or that a universe is accounted for.
    `calculus.md` section 7 already declines "a general rule language
    over evidence".
  - *SHACL.* For Writfold's records the strict parsers and
    `compose::closure` already refuse what a shape would. For a user's
    own data it is an ordinary gate command today.
  - *RDF authoring, SPARQL, Omnigraph.* A second source format, a parser
    stack in a static binary, and open-world answers that cannot say
    "none".
  - *ODRL, Cedar, Rego.* Admission is `Calculus.admit` over fixed
    requirement names, proved; a policy language needs an evaluator and a
    lowering proof and has no consumer.
  - What is taken from them is names: PROV-DM's roles and relations,
    PROV-CONSTRAINTS' three families as theorems, and, where they fit
    later, SKOS's label names (#24), Dublin Core's terms, in-toto's
    statement shape if receipts are ever signed (#170). This continues
    the asset-boundary RFC: "the vocabulary is taken; the envelope is
    not", "No RDF".
- **Sorts in the register only, with no Lean file.** Cheaper, and the
  ordering rule would stay a sentence. The Lean file is twenty
  constructors and five theorems, and law T's instances are indexed by it.
- **A `[[state]]` table.** The `[[word]]` table with one more key does
  the same with no new rule for abstractions.
- **A generic `transition(State, Event, Facts)` kernel.** The product
  would not call it. Every link here is to a function a verb calls.
- **Run state as create-new records**, the newest deciding. It fits the
  run side better than a rewritten word and merges without conflicts. It
  is a new record kind and a new reader for every run, next to #244 and
  #245 which write the sidecar. Not now; `Life.run` does not depend on
  how the word is stored.
- **Rename the repeated Rust enums** (`State` three times, `Verdict`
  three times). Churn in translated code for no decision. The register
  and the page use qualified names.
- **Do nothing.** The per-kernel habit continues for lifecycles: each
  new state enum is declared local, with nothing above it.

## Evidence and tests

- Proofs gate: drift, `lake build`, axiom audit, mutants; `LAW_COVERAGE`
  and `SORT_COVERAGE` with a remainder of zero; one claims run per
  milestone that changes `proofs/` or the core.
- `proofs/test_law_coverage.py`: the three failing cases of rules 7 and 8.
- `spec/RunKey.tla` with `Close` and `Reopen`, its mutant and its probe,
  run by hand and recorded in `assurance.md`.
- Unit: every existing close and status test byte-identical after #270,
  except the unreadable-sidecar case; removing the call to `life::change`
  or `runs::state` fails a test; reopen without a note; reopen against a
  key held by an open run; a second close; kill tests of the sidecar
  write as for every write plan.
- Quality and unit gates on `main` before each push.

## Rollout

1. **#268, v0.6.0-dev.38, law slice.** `Entity.lean`, `[[sort]]`, rule 7,
   the page, the two derived laws on two existing links. Droppable to
   v0.6.0-dev.40.
2. **#269, v0.6.0-dev.40, after #103, before #102.** `Life.lean`, the
   seven links, three words, rule 8, `Thing.life` and its two theorems.
3. **#270, v0.6.0-dev.41, first.** The kernels and the model; one claims
   run; then wired with output unchanged except the unreadable sidecar.
4. **#271, then #272, v0.6.0-dev.41.** No file under
   `crates/writfold-core/` or `proofs/`.
5. **Later:** #273 (export, on a named consumer); #256 and #257 as
   reshaped; #108's lesson lifecycle on the decision table's shape.

## Unresolved questions

1. **Owner, for review:** #268 joins v0.6.0-dev.38 and #269 joins
   v0.6.0-dev.40, where each shares a claims run. *Default: as written;
   the fallback is two new milestones after dev.40.*
2. **Owner, for review:** work v0.6.0-dev.40 before v0.6.0-dev.39 to put
   law T on main one milestone sooner. *Default: keep the queue's order.*
3. **Owner, for review:** `--set` to the state a run already has writes
   nothing. *Default: built so; it removes a silent rewrite of the close
   stamp.*
4. **Owner, for review:** a reopen is refused when another open run
   carries the key. *Default: built so, by `runs.keyed`.*
5. `landing` and `regressed` are decision words nothing writes.
   *Default: kept as read-only words with no edge; #272 documents them.*
6. Moving `plan.advance`, `plan.skip_check` and `repin_check` under
   `Life.change`. *Default: not here; with their move onto
   `passage.pass`.*

## Decision log

- 2026-11-30: drafted from the grooming of epic #259 (#255 to #258,
  draft PR #260) and of #261 to #266 (draft PR #267), after an inventory
  of `main@df4a4629`. Accepted under the owner's standing acceptance of
  21 November 2026, with these decisions relayed the same day and listed
  in #274 for the owner to amend:
  1. Lean in `proofs/Calculus` is the only specification language for
     sorts, states and decisions. Standards supply names.
  2. PROV: a mapping column and the generated page now; an export verb
     in Later, waiting on a named consumer.
  3. Reopening a run is a change on the record: the close stamp and note
     are kept and a reason is required; it lands with or after #245 and
     extends `spec/RunKey.tla`.
  4. Ticket words and the authored words of assets, relationships,
     signatures and projects are declared free in the register, each
     with its reason. #108's lessons later reuse the decision table's
     shape.
  5. Draft PRs #260 and #267 are closed unmerged and cited here as
     alternatives. Model policies: one exercised recipe, nothing else.
- 2026-11-30: changed in review of the first sketch. `Entity.lean`
  states PROV-CONSTRAINTS' ordering rule as two theorems derived from
  laws R and P and adds them to the links that already implement those
  laws. `Life.change` takes law L's answer as an argument and fixes no
  signature for `pass`. An edge carries the passages it takes (`Way`),
  so a skip and a reopen are never clean by the table itself. The
  `[[state]]` table was dropped for one key on `[[word]]`. Which file
  says a run's state is a decision of its own, with a kernel.
- 2026-11-30 (#268): the type of sorts is `Calculus.Thing`, not
  `Calculus.Sort`: `Sort` is a reserved word in Lean. `Thing.names` lists
  references between different sorts; a definition naming another
  definition stays with `compose::closure`. `names_acyclic` is proved
  through a rank (`names_lower`, `reaches_lower`). Rule 7 runs in the
  quality gate only: the proofs image holds `writfold-core` alone.
- 2026-12-01: law T landed (#269) in `proofs/Calculus/Life.lean`, with
  these differences from the text above. `Life.change` is `Way.take` of
  the edge's way, so the #270 kernel `life.change` implements `Way.take`.
  `Life.firstOpen` returns `Option Nat` (`none` when every place is
  final), as `plan.current` does. `Manner` keeps `reported` in its chain
  (checked, attested, waived, reported, past), since `Class` has it.
  `cursor_never_back` takes two lists of one length whose places each
  moved along written changes (`Along`), and proves "final stays final"
  from `final_absorbs` (`final_along`). The decision table's `landing`,
  `regressed` and `other` have one edge each, to `superseded`, as
  `decision.rs` writes. `Thing.life` is a `Table` (none, free, decision,
  run, candidate); `investigation` and `ticket` are declared free. The
  link theorems are derived from the kernels' spec theorems, so the Rust
  mutants break the spec theorems, not the links; each law is broken by
  a calculus mutant or listed as derived. `decision.step` cites
  `off_table_refused`, `decision_never_past` and `past_edge_never_clean`
  (the coverage rule asks a cited law to mention `way`).
- 2026-12-01: #270's kernels landed: `life::change` (linked to
  `Life.change` over a one-state lifecycle per edge, `edgeLife`),
  `runs::way` (`Life.way` at `Life.run`), `runs::state` (`Calculus.about`:
  a readable sidecar or, without one, the manifest; an unreadable sidecar
  resolves nothing, so the run reads `other`), and `investigation.conclude`
  linked to `Tri.all`. Two differences from the text: `runs.State` is a
  word onto `Calculus.RunState` with `life = Life.run`, not onto `Tri`
  (the open/closed reading is the abstraction `runOpen` in the link); and
  no `invoke::state` was added: `runs::keyed` (#241) is already the count
  of candidates at one level that `Calculus.resolve` names, so the
  invocation rows call it. `spec/RunKey.tla` gains `Close` and `Reopen`
  (mutant `ReopenNoRecheck`, probe `MergeTwoReopened`).
