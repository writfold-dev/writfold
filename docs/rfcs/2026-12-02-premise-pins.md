---
rfc: "2026-12-02-premise-pins"
title: "Premise pins: a plan step pins the KB record revisions it relies on"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-02
issue: "https://github.com/writfold-dev/writfold/issues/257"
milestone: "v0.6.0-dev.52"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Premise pins

A plan step can rely on a KB record: a decision, a constraint, a finding.
If that record changes after the step is done, nothing says so today,
because a step's gates pin code and gate definitions, not knowledge. This
RFC lets a step (and, in a later slice, a gate) declare the records it
relies on. `plan advance` records the revision of each in the done event,
and a done step whose premise moved, went missing or cannot be read reads
`!stale`, naming the record. The step stays done.

**A premise is one more pin: a KB record at a revision.** No new law. The
decision reuses the shipped pin kernels (`pin::holds`,
`pin::current_under`) and adds one comparison, `pin::revision`, because
no shipped kernel turns a recorded revision into a `pin::Pin` with law R's
answer for an unresolved record.

## Proof obligations (calculus first)

Proved and calibrated on this RFC's branch, before any verb is wired. The
theorems are in `proofs/Writfold/Premise.lean` and
`proofs/Writfold/Conform/Premise.lean`.

### The laws it touches

No new law, and nothing under `proofs/Calculus` changes. Section 3.1 of
the calculus already says that a scope membership basis, a context epoch or
another repository are pins, not new coordinates; a premise is the same.

| Law | What it says of a premise | Where it is discharged |
|---|---|---|
| Pins (shipped) | evidence holds while every pin holds; one that moved or cannot be read stops it | `Pin.unheld_never_holds`, `Pin.current_under_refines`, reused unchanged |
| T (transitions) | a premise that moved makes a done step read `!stale` and changes nothing else; the cursor does not move back | `Calculus.Reading.refresh_keeps` through `premise_stale_implements`; `Calculus.Life.cursor_never_back` through `plan.current` (unchanged) and `Premise.stale_never_current` |
| R (referents) | which record and revision a premise names; an unresolved premise is unknown, never held and never moved | `Calculus.unresolved_never_judged`, `Calculus.change_needs_refutable` through `pin_revision_implements` |
| U (universal words) | "every declared premise holds" is `Tri.all` over the declared set | `Calculus.Tri.all` through `pin.holds` and `pin.current_under` (linked, unchanged); the empty set below |

**Law U and the empty set.** "An empty declared set is not met unless
allowed" is about a universe read from the world, where emptiness can hide
a read that failed. The declared set here is the template's own text, read
whole (a template that does not parse is refused at `plan set`, as today),
so it has no remainder: an empty set is a step that declares nothing, and
it reads as today (`stale_refines`). There is no way to write an explicit
empty set (below), so no empty declaration can pass for a met one.

### Kernels

Both in `crates/writfold-core`, pure and IO-free, in the Charon
`start_from` list.

- **`pin::revision(recorded: &[u8], present: Option<&[u8]>) -> Pin`**
  (new). `recorded` is the revision the done event wrote; `present` is the
  revision of the one record that answers the premise's ID now, or `None`
  when it does not resolve here (no record, two records, a file that cannot
  be read). `None` is `Unreadable`; an empty `recorded` is `Unreadable`;
  equal bytes are `Held`; other bytes are `Moved`. It never returns `Aged`.
  Link: `implements = "Calculus.settle"`, theorem
  `Writfold.Core.Conform.pin_revision_implements`, laws
  `Calculus.unresolved_never_judged`, `Calculus.change_needs_refutable`.
- **`plan::premise::stale(node: &Node, met: &[bool], superseded: bool,
  premises: &[Pin]) -> bool`** (new, `crates/writfold-core/src/plan/premise.rs`).
  `false` for a superseded round, else
  `node.done && !pin::current_under(round::all_met(met), premises)`: the
  shipped `round::stale` with the premises as more pins. Link:
  `implements = "Calculus.Reading.refresh"`, theorem
  `Writfold.Core.Conform.premise_stale_implements`, law
  `Calculus.Reading.refresh_keeps`.
- **Reused unchanged:** `pin::holds`, `pin::current_under`,
  `plan::round::all_met`, `plan::current`, `plan::first_owed` (which premise
  is the first that does not resolve at `plan advance`, below),
  `bytes::same`.

**Why not the shipped kernels alone.** A file pin today gets its
`pin::Pin` from a citation verdict, mapped in `writfold-kb`
(`gate/pins.rs`, `searched`). `policy::pin_one` compares recorded and
present bytes, but it reads a missing present as `Moved`, which law R
forbids for a referent that did not resolve (the
[unresolved-is-not-no RFC](2026-11-29-unresolved-is-not-no.md) made the
same call for a cited file that is not here). So the comparison is a new
function and the judgement over it is the shipped one.

### Theorems

All proved; every `total` claim is hypothesis-free (`f args ⦃ _ => True ⦄`).

| Theorem | Statement |
|---|---|
| `Premise.revision_spec` | `pin.revision r p ⦃ q => q = revisionOf r.val (p.map val) ⦄`, the model: `none ↦ Unreadable`; `some n ↦ if r = [] then Unreadable else if r = n then Held else Moved` |
| `Premise.revision_held_iff` | `q = .Held ↔ r.val ≠ [] ∧ p.map val = some r.val` |
| `Premise.revision_unresolved` | `pin.revision r none ⦃ q => q = .Unreadable ⦄`: never held, never moved |
| `Premise.revision_empty_never_holds` | `r.val = [] → ⦃ q => q ≠ .Held ⦄` |
| `Premise.revision_never_aged` | `⦃ q => q ≠ .Aged ⦄`: time never ages a premise |
| `Premise.revision_moved_resolved` | `⦃ q => q = .Moved → ∃ n, p = some n ∧ n.val ≠ r.val ⦄`: a claim of change needs a resolved record at other bytes |
| `Premise.revision_total` | `pin.revision r p ⦃ _ => True ⦄` |
| `Premise.stale_spec` | `plan.premise.stale n met sup ps ⦃ b => b = true ↔ sup = false ∧ n.done = true ∧ (false ∈ met.val ∨ ∃ p ∈ ps.val, p ≠ .Held) ⦄` |
| `Premise.unheld_premise_stale` | `n.done = true → p ∈ ps.val → p ≠ .Held → plan.premise.stale n met false ps ⦃ b => b = true ⦄`: a moved, missing or unreadable premise never reads as held |
| `Premise.stale_refines` | `ps.val = [] → plan.premise.stale n met sup ps ⦃ b => plan.round.stale n met sup ⦃ c => c = b ⦄ ⦄`: no premise, today's answer for every input |
| `Premise.stale_needs_done` | `⦃ b => b = true → n.done = true ⦄`: a premise never un-does a step |
| `Premise.stale_never_current` | `plan.premise.stale nodes[i] met sup ps ⦃ b => b = true → cur nodes ≠ some i ⦄`: `!stale` never moves the current step back |
| `Premise.stale_total` | `plan.premise.stale n met sup ps ⦃ _ => True ⦄` |
| `Conform.pin_revision_implements` | `⦃ q => premiseTri q = settle Tri.words (p.isSome && !r.val.isEmpty) true (if p.map val = some r.val then .yes else .no) ⦄`, where `premiseTri` reads `Held` yes, `Moved` and `Aged` no, `Unreadable` unknown |
| `Conform.premise_stale_implements` | `⦃ b => b = true ↔ sup = false ∧ (refresh ⟨nodeState n, none, .yes⟩ (Tri.all (metTri met :: ps.map pinHeldTri))).state = .done ∧ (…).current = .no ⦄` |

### Mutants

Each must break exactly the theorem named; all eight die (calibrated with
`proofs/mutants.py --only …`).

| Mutant | Site | Breaks |
|---|---|---|
| `revision-unresolved-held` | `None => Pin::Held` | `revision_spec` |
| `revision-unresolved-moved` | `None => Pin::Moved` (law R) | `revision_spec` |
| `revision-empty-holds` | the empty-recorded check removed | `revision_spec` |
| `revision-other-holds` | other bytes read `Held` | `revision_spec` |
| `premise-stale-ignores-premises` | `current_under(all_met(met), &[])` | `stale_spec` |
| `premise-stale-ignores-gates` | `current_under(true, premises)` | `stale_spec` |
| `premise-stale-revives-superseded` | the superseded check removed | `stale_spec` |
| `premise-stale-undone` | `node.done &&` removed | `stale_spec` |

### Tested and unproved

- Parsing `premise=` tokens in a step string and the template check
  (golden diagnostics).
- Resolving a record by its ID (the lookup's exact match) and computing
  the blob ID of its work-tree bytes: file and Git IO.
- Writing and reading the done event's `premises` array; its digest.
- Rendering the `why:` and `premise:` lines and the JSON `more` entries.
- Byte-identity for a run that declares no premise: every existing plan
  golden file is unchanged, and a test writes a done event without
  premises and compares its bytes with one written by the previous binary.
- "Removing this check fails a test": a test with a moved premise fails
  when the call to `premise::stale` is replaced with `round::stale`.

### Claims register

One row is added when the verbs are wired:

| Word | Referent (chosen by) | Universe | Remainder printed as | Theorem |
|---|---|---|---|---|
| `!stale` on a done step, from a premise | a KB record by its ID (the lookup's exact match: one record, or unresolved) at the blob ID the done event recorded | the step's declared premises, from the template snapshot (read whole) | `premise: ID [unresolved: missing\|ambiguous\|unreadable]` | `premise_stale_implements`, `pin_revision_implements` |

**Site:** `plan status`, `resume`'s plan line, `writfold watch`'s plan map
(through `plan status --gates`). Nothing is refused on a stale step; a
step only reads stale.

## Motivation

Shipped: a done step reads `!stale` when a gate that met it no longer holds
(`plan::stale`, `round::stale`); a gate's receipt is current only under its
pins (`pin::current_under`); a citation of a KB record compares the record's
`state` with its present status. None of these says "this step was done on
the strength of decision D-0042 as it read then". An agent that resumes a
run sees a done step and trusts it, even after the decision it rested on
was rewritten.

## Behaviour

**Step premises are built in v0.6.0-dev.52** (as-built notes below);
gate premises are planned. Outputs are illustrative shapes.

### Declaring a premise

A step string gains a repeatable token, `premise=<record-id>`, after its
gates and any `use=`:

```toml
# .writfold/plans/change.toml
schema = "writfold-plan/1"
name = "change"
steps = [
  "research: backfilled",
  "implement: quality unit premise=D-0042 premise=C-0007",
  "review: review",
]
```

- The ID is a record ID as the index holds it (a decision, a
  constraint, a finding, any record with an ID; aliases are not
  followed). The template check refuses a value that is not ID-shaped,
  and the same ID twice on one step.
- A premise need not resolve at `plan set`: a record may be written by an
  earlier step of the same run. It must resolve at `plan advance`.
- There is no `premise=` with no value and no list form, so a declared set
  is never written empty.
- A gate definition key, `premises = ["D-0042"]`, is the second slice
  (below). Step premises come first.

### Recording at `plan advance`

`plan advance` admits the step through the shipped kernel, unchanged
(`plan::advance`, or `round::advance_check` for a loop step). Then it
resolves each declared premise; when `plan::first_owed(resolved)` names
one, the advance is refused (exit 3, nothing written):

```text
$ writfold kb plan advance
writfold kb: refused: not advanced: change#1/implement relies on D-0042, which does not resolve here (missing: no record answers this ID); nothing written
```

The two checks are conjunctive, so their order changes only which refusal
prints: gates first, as the step's `next:` line already names them.

When admitted, the done event gains a `premises` array, written only when
the step declares one, so every other done event keeps its bytes (as
`includes`, `again` and `until` were added before):

```json
{
  "event": "done",
  "node": "change#1/implement",
  "met": [ … ],
  "premises": [
    {"record": "D-0042", "path": "decisions/D-0042.md", "blob": "3f2a…"},
    {"record": "C-0007", "path": "constraints/C-0007.md", "blob": "9c1e…"}
  ],
  "records": { … },
  "recorded": "2026-12-02T10:00Z"
}
```

- **The revision** is the Git blob ID of the record file's bytes in the
  work tree at the advance (what `git hash-object` gives): the identity a
  code citation's `blob=` uses, so #256 can compare a revision-pinned
  citation of a record with a premise without a second notion. Uncommitted
  bytes count, as they do for a gate's scope.
- `path` is for display; the judgement resolves the record by its ID
  again, so a record whose file was renamed with its bytes unchanged still
  holds.
- The schema stays `writfold-plan-event/1`, and no new schema string is
  added, so there is no `[[sort]]` row (rule 7).

### Reading a done step

`plan status` judges each done step's recorded premises: for each,
`pin::revision(recorded, present)`; then `premise::stale(node, met,
superseded, pins)` in place of `round::stale`:

```text
$ writfold kb plan status
step change#1/implement [done] quality [satisfied], unit [satisfied] @runs/run-…/plan/done-change.1~implement.json:1 !stale
  why: no longer holds: premise D-0042 [moved] (done stays done; list the premise again on a later step if it must hold there)
  premise: D-0042 [moved] recorded 3f2a1b0c, now 77d0e9a4 @decisions/D-0042.md:1
  premise: C-0007 [held] @constraints/C-0007.md:1
```

| Premise word | When | Pin |
|---|---|---|
| `held` | the record answers its ID and its blob ID is the recorded one | `Held` |
| `moved` | it answers, at other bytes | `Moved` |
| `unresolved: missing` | no record answers the ID | `Unreadable` |
| `unresolved: ambiguous` | two records answer it | `Unreadable` |
| `unresolved: unreadable` | its file cannot be read, or the recorded revision is empty | `Unreadable` |

- The step stays `[done]`; the current step does not move back
  (`stale_never_current`); nothing is written.
- The `why:` line lists the gates that no longer hold first, as today, then
  the premises that do not hold. One `premise:` line per declared premise
  follows. In JSON each is a `more` entry of the step row with `label`
  `premise`; the step's `flags` gain `stale` as today. No key is added.
- A stale premise counts toward the plan's `complete-stale` summary exactly
  as a stale gate does, since the summary reads the same flag.
- An earlier round of a loop is history: never judged, never stale
  (`round::stale`'s rule, kept by `premise::stale`).
- `resume`'s plan line and `writfold watch` read the same rows.

### Rebinding

History is not rewritten: a done step keeps the revision it relied on.
To rely on the new revision, list the premise again on a later step (the
advice the `why:` line already gives for a gate). For a gate premise
(second slice), run the gate again: the new receipt records the revision
now. Rebinding a step premise with `plan repin` is an open question
(below).

### Retrieval is not a premise

A record that a verb showed (`find`, `context`, `brief`, `why`, the
session-start hook) is not thereby relied on. Nothing records a premise
except a declaration in a template (or, later, a gate definition). There is
no "relied on what was read" mode.

### What an existing setup can notice

Nothing, until a template uses `premise=`. A run that declares no premise
writes the same bytes and reads the same rows (`stale_refines`). An older
binary reads `premise=D-0042` as a gate ID and refuses the template at
`plan set` ("every gate a template names must be defined"), which is
closed; it reads a done event with a `premises` array as it reads one
without, so a premise moved after an older binary wrote nothing new is not
flagged by that binary.

### Second slice: gate premises

A gate definition may declare `premises = ["D-0042"]`. `gate run` and
`gate attest` resolve them (an unresolved one refuses the run, exit 3) and
write their revisions into the receipt or statement, under the same key
shape, only when declared. A receipt is then current only under its
premise pins: `pin::current_under(same_scope, pins ++ premise_pins)` in
`gate/pins.rs`'s `evidence`, the shipped path that time pins take. A
waiver is not evidence and records none. Running the gate again rebinds.
No new kernel; the theorems above cover it (`current_under_spec`,
`unheld_never_holds`, `revision_*`).

## Design

- **The comparison is the kernel's.** The caller resolves the record and
  hashes its bytes; `pin::revision` decides what the comparison means.
- **No protocol change.** `plan advance` still writes one create-new
  file under the write lock after the re-check; the premises are read
  before the lock and the event records what was read. A record edited
  between the read and the write is recorded at the older revision and
  reads `moved` on the next `plan status`, which is the honest answer. No
  TLA+ model is needed.
- **Whole-file revisions.** A premise moves when any byte of the record's
  file does, including its `updated:` line. The alternative (compare the
  record's `state` only, as a `kind=record` citation does) is below.

## Compatibility and reversibility

Additive. Removing the feature leaves `premise=` tokens that the binary
then refuses as undefined gates, and done events whose `premises` arrays
are ignored. The kernels are pure and can be removed with their claims.

## Alternatives

- **Compare the record's state, not its bytes.** Cheaper to keep held
  (an edit to the rationale would not stale the step), but a decision whose
  text was rewritten under the same `accepted` state is exactly the case
  this issue is about.
- **`policy::pin_one` as the comparison.** It reads a missing record as
  `Moved`, a claim of change over a referent that did not resolve (law R).
- **Record every record the session read.** Retrieval is not reliance;
  the stale flags would mean nothing.
- **A policy language (ODRL, Cedar, Rego).** Declined in the issue:
  admission stays `Calculus.admit` over fixed requirement names.

## Evidence and tests

`scripts/release claims` for the two kernels. For the wiring: a template
with `premise=` tokens (golden check diagnostics); an advance that records
two premises and one refused on a missing record; a status after editing,
deleting and duplicating the record (each premise word); a loop step whose
earlier round has a moved premise (never stale); byte-identity of a run
with no premise against the previous binary.

## Rollout

| Milestone | Issue | Ships |
|---|---|---|
| dev.52 | [#257](https://github.com/writfold-dev/writfold/issues/257) | this RFC; `pin::revision`, `plan::premise::stale`, their claims and mutants |
| dev.52 | #257 | step premises: `premise=`, the done event's `premises`, the rows (built) |
| later | #257 | gate premises |

## As built (v0.6.0-dev.52)

- **Slice 1, step premises, is built.** `crates/writfold-kb/src/plan/premise.rs`
  resolves, hashes, records and renders; `plan::premise::stale` replaces
  `round::stale` for a step's row, and the plan's summary and `resume`'s
  line add a premise-only check (`premise::stale` with no gates), so their
  gate rule is unchanged byte for byte.
- **Resolution** is by the index's `claims` table: the files that claim
  the ID (one, none, or several). An ID is printable ASCII without space
  (`[A-Za-z0-9._/:-]`), since record IDs hold `/`; aliases are not
  followed.
- **The refusal** at `plan advance` is a one-line refusal (exit 3), not a
  step row: `not advanced: <step> relies on <ID>, which does not resolve
  here (<missing|ambiguous|unreadable>: <why>); nothing written`.
- **Rendering:** the `why:` line keeps its old text when only gates no
  longer hold; when a premise does not hold it lists the gates and then
  `premise <ID> [<word>]`, and ends "list the gate or premise again". A
  `premise:` line follows the `done:` line, one per recorded premise; a
  moved one names the first eight hex digits of both blobs.
- `docs/writfold/kb-v1-design.md` gains no section: since 20 November
  2026 the as-built record of new work is its RFC.
- **Tests:** `crates/writfold-kb/tests/plan_premise.rs` (a moved record
  reads `!stale` naming it, the step stays done, JSON and `resume`; a
  deleted record reads `unresolved: missing`; an unresolved premise
  refuses the advance and writes nothing; a duplicate or empty premise is
  refused at its column; a step with no premise writes the done event's
  old key set). Replacing the `premise::stale` call with `round::stale`
  fails the first test; disabling the `first_owed` refusal fails the
  second.

## Unresolved questions

None blocks the kernels. For the owner to amend:

1. **`plan repin` as a rebinding.** The issue names it. A repin adopts
   policy today and "revives nothing"; for premises it would record, for
   each done step whose premise reads `moved`, the revision now (an
   unresolved one has nothing to adopt). That needs `repin_check`'s
   "nothing moved" input to count moved premises, and a rule for which
   recorded revision is in force (`policy::repin::in_force` would serve).
   Deferred until the step premises are used; the default is "list it
   again on a later step".
2. **The token name.** `premise=` was chosen over `relies=` and `rely=`,
   after the issue's word.

## Decision log

- 2026-12-02: drafted for #257, calculus first, with both kernels proved
  and the eight mutants calibrated before any wiring. Accepted under the
  standing acceptance of 21 November 2026. Chosen against the issue text:
  a new comparison kernel (`pin::revision`) besides the shipped pin
  kernels, because none reads an unresolved record as unknown; and
  `plan::premise::stale` so that the composition of gates and premises is
  a kernel, not caller code. `plan repin` rebinding is deferred (question 1).
