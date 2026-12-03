---
rfc: "2026-12-02-premise-pins"
title: "Premise pins: a plan step pins the KB record revisions it relies on"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-03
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
now. Since v0.6.0-dev.58 a person may also adopt the present revision of
one premise of one done step, on the record, with `plan repin --step
--premise --revision` (the [adoption amendment](#adoption-implementation-amendment-327)):
the done event keeps the revision it recorded, the adoption is a new file
beside it, and a gate is still checked only by running it again.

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

This was the sketch. The implementation amendment below (#326) settles
it differently in three places: `gate attest` records no premise (an
attestation, like a waiver, is a statement, not evidence; `attested` and
`checklist` gates refuse the key), the composition is a proved kernel
rather than caller code, and the checker's snapshot contract is stated.

## Gate premises: implementation amendment (#326)

Accepted under the standing acceptance of 21 November 2026, before any verb
was wired, on 3 December 2026 (v0.6.0-dev.57). It replaces the sketch in
"Second slice" above where the two differ: the sketch said "no new
kernel"; this amendment adds three small ones, for the reason given under
"Kernels". The [journey RFC](2026-12-02-knowledge-journey-completion.md)
names the five conformance statements; each is a theorem here, with its
mutant.

### Proof obligations

**Law.** `Calculus.premised` (`proofs/Calculus/Gated.lean`, plain Lean):
a receipt decides under the premises its gate declares exactly when it
decides without them (bound, about the current definition and the current
content), it recorded the premise set the definition declares now, and
`Tri.all` of its pins (one per declared premise, beside any time pin) is
`yes`. A premise that moved is `no`; one that does not resolve is
`unknown`.

| Law | Statement |
|---|---|
| `Calculus.premised_iff` | `premised d s ps = true ↔ d = true ∧ s = true ∧ ∀ t ∈ ps, t = yes` |
| `Calculus.premises_only_withhold` | `premised d s ps = true → d = true` |
| `Calculus.premise_unheld_never_decides` | `t ∈ ps → t ≠ yes → premised d s ps = false` |
| `Calculus.premise_unresolved_never_decides` | `unknown ∈ ps → premised d s ps = false` (law R) |
| `Calculus.premise_set_bound` | `premised d false ps = false` |
| `Calculus.no_premises_refines` | `premised d true [] = d` |

**Kernels** (`crates/writfold-core/src/gate/premise.rs`, the whole module
in the Charon `start_from` list):

- **`gate::premise::pin(recorded, resolved, present) -> Pin`**:
  `pin::revision(recorded, resolved.then(present))`. The one place a
  declared premise becomes a pin; `resolved` is false for a missing,
  ambiguous or unreadable record. Link: `implements = "Calculus.settle"`,
  `gate_premise_pin_implements`.
- **`gate::premise::same_set(declared, recorded) -> bool`**: the receipt's
  recorded premise IDs are the declared ones, as many and each the same
  bytes, in the canonical (sorted) order; it reuses `command::named`.
  Declared out of the law register: the `sameSet` input of `premised`.
- **`gate::premise::evidence(receipt, definition, content, same_set, pins)
  -> Evidence`**: `gate::evidence`, with `same_definition && same_set` and
  `pin::current_under(same_scope, pins)`. Link: `implements =
  "Calculus.premised"`, `gate_premise_evidence_implements`.

**Why kernels and not only corollaries.** Before this amendment the
composition of a receipt with its time pin (`gate::evidence`, then
`pin::current_under`) was made in `writfold-kb` (`gate/pins.rs`), outside
the translation: a mutant that dropped the pins there could be caught only
by a test. `evidence` moves that composition into the proved core, so the
first mutant below is a Lean failure, and the time pin rides on it
unchanged. `pin` and `same_set` are thin (each one call to a proved
kernel); they exist so that "an unresolved premise counts as held" and "a
removed premise is the same set" are mutations of translated code. No
decision is duplicated under a new label: `pin::revision`,
`pin::current_under`, `gate::evidence`, `gate::current`, `gate::state` and
`command::named` are reused unchanged.

**Theorems** (`proofs/Writfold/GatePremise.lean`,
`proofs/Writfold/Conform/Premise.lean`; every `total` claim is
hypothesis-free). Each of the five named in the journey RFC unfolds the
function it is about, so its mutant breaks the theorem itself, not only a
spec it rests on.

| Theorem | Statement |
|---|---|
| `GatePremise.gate_premises_current` | `evidence r d c s ps ⦃ e => isCurrent e ↔ About d c r ∧ s = true ∧ ∀ p ∈ ps, p = Held ⦄` |
| `GatePremise.gate_premise_unresolved` | `pin r false n ⦃ q => q = Unreadable ⦄`: never held, never moved |
| `GatePremise.gate_premise_set_bound` | `evidence r d c s ps ⦃ e => e.same_definition ↔ r.definition = d ∧ s = true ⦄`, with `same_set_spec`: `same_set dl rl ⦃ b => b ↔ dl.map val = rl.map val ⦄` |
| `GatePremise.gate_premises_no_bypass` | `evidence r d c s ps ⦃ e => e.outcome = r.outcome ∧ e.bound = r.bound ∧ (isCurrent e → About d c r) ⦄` |
| `GatePremise.gate_no_premises_refines` | `ps = [] → evidence r d c true ps ⦃ e => e = evid d c r ⦄`: `gate::evidence` exactly |
| `GatePremise.gate_premise_unheld_never_current` | `p ∈ ps → p ≠ Held → evidence … ⦃ e => isCurrent e = false ⦄` |
| `GatePremise.pin_spec`, `evidence_spec` | the models; `pin_total`, `same_set_total`, `evidence_total` |
| `Conform.gate_premise_pin_implements` | `pin` is `Calculus.settle` over the comparison, resolved only when the record answers now |
| `Conform.gate_premise_evidence_implements` | `isCurrent e = premised (isCurrent (evid d c r)) s (ps.map premiseTri)` |

**Mutants** (`proofs/mutants.py`; each must break exactly the theorems
listed there):

| Mutant | Site | Breaks |
|---|---|---|
| `gate-premise-drops-pins` | `same_scope: e.same_scope` (the pins dropped) | `gate_premises_current`, `evidence_spec` |
| `gate-premise-unresolved-dropped` | an unresolved premise reads `Held` (the same as dropping it from the set) | `gate_premise_unresolved`, `pin_spec` |
| `gate-premise-ignores-set` | `same_definition: e.same_definition` | `gate_premise_set_bound`, `gate_premises_current`, `evidence_spec` |
| `gate-premise-accepts-on-premises` | `current_under(true, pins)` | `gate_premises_no_bypass`, `gate_premises_current`, `gate_no_premises_refines`, `evidence_spec` |
| `gate-premise-absence-invalid` | `!pins.is_empty() && …` | `gate_no_premises_refines`, `gate_premises_current`, `evidence_spec` |
| `gate-premise-set-prefix` | the length check of `same_set` removed | `same_set_spec` |
| `premised-ignores-pins`, `-set`, `-decides`, `premised-absence-invalid` | the law's definition | the laws above |

**Tested and unproved.** Parsing `premises` in a definition and its
digest line; resolving an ID (the index's `claims`) and hashing its file;
aligning a receipt's recorded entries with the declared IDs; writing and
reading the receipt's `premises`; the capture before and the read after the
command; rendering. Each has a test, and two "removing this check fails a
test" pairs: judging without the premise pins, and capturing without the
read after the command.

### The snapshot contract: observed input

`gate run` hands the checker **nothing** about a premise: not its bytes,
not its revision, not a path to a copy. What a receipt's premise revision
claims is weaker, and exactly this:

1. Before the command starts, `gate run` resolves each declared ID (one
   record in the index, or the run is refused, exit 3, nothing run or
   written) and takes the Git blob ID of the record file's work-tree bytes.
   The receipt records this revision.
2. After the command exits, it resolves and hashes each again. When any
   reads another revision, or no longer resolves, the outcome is `unknown`
   and `result.subject_moved` is true, as for a record subject (#295).
3. A receipt's current standing compares the recorded revision with the
   present one on every read (`pin::revision`).

So a held premise pin says: the record answered its ID at these bytes when
the check started, when it ended, and now. It does **not** say that the
checker read the record, read it at that revision, or relied on it.
Declaring a premise is a statement about the gate's subject matter, not a
proof of reliance; an edit reverted while the command ran (A to B to A) is
not seen, and the model's probe `CheckerReadRecorded` shows it reachable.
Handing the checker a captured copy (a snapshot path in `{artifacts}`) is
left to #116, generic checker resources.

### Protocol

Unchanged in shape: one create-new receipt (and its retained files)
through `atomic::apply` under the write lock. The two premise readings are
made outside the lock, as the subject's before and after snapshots are; no
re-check is added under the lock, because currency is judged at read time
(property `GatedPremiseHeld` below). `spec/KbWriteGated.tla` is extended
(it is the shipped model whose receipts a gated edge judges): a premise
record that other writers edit to any revision, a gate run with capture,
an optional checker read at any moment, the read after the command, filing,
and a power loss at any moment (a run in progress files nothing). New
properties: `GatedPremiseHeld` (a gated edge stood only on receipts whose
recorded premise revision was the present one when it was judged),
`ObservedInput` (a passing receipt whose checker read another revision
than the recorded one saw an edit and a revert during its run). Mutants:
`NoPremiseRecheck` (fails `ObservedInput` with a single edit) and
`NoPremisePin` (fails `GatedPremiseHeld`). Probe: `CheckerReadRecorded`
(reachable).

### Schema decisions

- **Definition.** `writfold-gate/1` gains the optional key `premises`, a
  non-empty list of record IDs (the step premise's ID shape), no
  duplicates, kept sorted. It is taken by `mechanical`, `observed` and
  `run-record` gates of a repository; `attested` and `checklist` gates
  record statements and covers, which are not evidence and record no
  premise, and a candidate gate is judged by delivery, so all three refuse
  the key. The digest gains `premises=[…]` only when declared: adding or
  removing a premise changes the definition binding, and a definition
  without the key keeps its digest.
- **Receipt.** `writfold-gate-receipt/1` gains a top-level `premises`
  array, written only when the gate declares premises, in declared order,
  each `{"record", "path", "blob"}` (the done event's shape, #257), inside
  the receipt digest. The schema string does not change, so there is no new
  `[[sort]]` row (rule 7): the key is additive, as `subject.record` (#295)
  and `command.unknown_exit` (#238) were.
- **Older evidence.** A receipt written before its gate declared premises
  has neither the definition digest nor the premise set the definition
  declares now, so it reads `stale` (both `same_definition` and `same_set`
  fail): it stays history and is never read as a pass. An older binary
  refuses a definition with `premises` (unknown key), so it never judges
  such a gate.

### Readers

Every reader of a gate's state judges a receipt through one path,
`gate::judged::judge_gate_for`, then `gate::pins::evidence`, then
`gate::premise::evidence`: `gate status`, `gate lines`, `resume`, `plan
status` and `plan advance` (step gates), `guard` requirements, `handoff`,
the gated `status --set` of a lifecycle edge and `gate run --record`
(`gate/record.rs`), the decision writer and agent targets. Each resolves
the premises the judged definitions declare before judging; a definition
whose premises were not resolved reads every premise `unresolved`, so a
reader that forgot is stale, never satisfied. A cited receipt
(`ground`) is grounded only while its premises hold. A gate that declares
no premise passes no premise pin and the declared set is empty on both
sides, so its decisions are the previous ones (`gate_no_premises_refines`).

## Adoption: implementation amendment (#327)

Accepted under the standing acceptance of 21 November 2026, before any verb
was wired, on 3 December 2026 (v0.6.0-dev.58). It settles unresolved
question 1 below and replaces "Rebinding" above for a step premise: a
person may adopt, on the record, the present revision of one premise of
one done step. The [journey RFC](2026-12-02-knowledge-journey-completion.md)
names the six theorems; each is a theorem here, with its mutant.

An adoption is a statement, not a check. It does not rewrite the done
event or any receipt, rerun a gate, authenticate the person, or certify
the step's work under the new revision. It says: this person, for this
reason, accepts that this step's completion still stands on the record as
it reads now.

### Proof obligations

**Law.** `Calculus.adopt` (`proofs/Calculus/Adopted.lean`, plain Lean): a
premise of a done step reads as a triple, the completion's own pin against
the present (`original`), the pin the step reads by (`inForce`: the
adopted revision's, when an adoption is in force, else the original), and
whether that pin stands on an adoption (`adopted`).

| Law | Statement |
|---|---|
| `Calculus.adopt_keeps_original` | `(adopt o a).original = o`: history is kept |
| `Calculus.adopt_none_refines` | `adopt o none = ⟨o, o, false⟩`: nothing is adopted implicitly |
| `Calculus.adopt_says_so` | `(adopt o a).adopted = a.isSome`: an adopted reading says so |
| `Calculus.adopt_in_force` | `(adopt o (some t)).inForce = t`: the adopted revision is judged against the present like any other |
| `Calculus.adopt_never_meets` | `gates ≠ yes → Tri.all (gates :: ps.map inForce) ≠ yes`: an adoption never stands in for a gate (derived from `Tri.all_eq_yes`) |

**Kernels** (`crates/writfold-core/src/plan/adopt.rs`, in the Charon
`start_from` list with the whole `plan` module):

- **`plan::adopt::names(adoption, step, record) -> bool`**: the adoption
  names this step and this record, byte for byte (`bytes::same` twice).
  Declared out: the selection `in_force` reads.
- **`plan::adopt::in_force(step, record, adoptions) -> Option<usize>`**:
  the newest adoption (the caller lists them oldest first) that `names` the
  premise; `None` when none does. Declared out: an index.
- **`plan::adopt::read(recorded, adopted, present) -> Reading`**:
  `original = pin::revision(recorded, present)`; with no adoption the step
  reads by the original, with one by `pin::revision(adopted, present)`,
  and `adopted` says which. Link: `implements = "Calculus.adopt"`,
  `adopt_read_implements`.
- **`plan::adopt::check(writable, node, superseded, declared, in_force,
  present, named) -> Result<(), Refusal>`**: the refusals in a fixed order,
  `Closed`, `NotDone`, `Superseded`, `Undeclared`, `Unresolved`,
  `NotNamed`, `Same`. Link: `implements = "Calculus.admit"`,
  `adopt_check_implements`.

**Reused unchanged:** `pin::revision`, `plan::premise::stale` (a done
step reads stale while a gate no longer holds or a premise pin in force
does not hold), `plan::current`, `plan::recheck::still_stands` (the
ordinal re-check under the lock), `bytes::same`.

**Theorems** (`proofs/Writfold/Adopt.lean`, `proofs/Writfold/Conform/Adopt.lean`;
every `total` claim is hypothesis-free). The six of the journey RFC each
unfold the function they are about.

| Theorem | Statement |
|---|---|
| `rebind_requires_resolved_selection` | `check … ⦃ r => r = Ok () → declared ∧ named ∧ ∃ x, present = some x ∧ x ≠ in_force ⦄`: only a premise the done event recorded, resolved now, at the revision the request names, other than the one in force |
| `rebind_is_local` | `names a s r ⦃ b => b ↔ a.step = s ∧ a.record = r ⦄`: an adoption applies to its own step and record only; with `in_force_spec`, the newest such adoption is in force and none of another premise, step or run ever is |
| `rebind_preserves_history` | `read r a p ⦃ x => x.original = revisionOf r p ⦄`: the completion's own reading is the recorded revision's, whatever was adopted |
| `rebind_does_not_satisfy_gate` | `read r a p ⦃ x => x.now = Held → (a.getD r) ≠ [] ∧ p = some (a.getD r) ⦄`: an adoption never makes a moved or unresolved premise hold |
| `rebind_does_not_rewind` | `check w nodes[i] … ⦃ r => r = Ok () → nodes[i].done ∧ cur nodes ≠ some i ⦄`: only a done step is adopted for, and the cursor reads done and skipped only |
| `rebind_not_mechanical_evidence` | `read r a p ⦃ x => x.adopted = a.isSome ∧ (a = none → x.now = x.original) ⦄`: a reading says when it stands on an adoption; without one it is the completion's own |
| `rebind_keeps_gates_owed` | `n.done → false ∈ met → premise.stale n met false ps ⦃ b => b ⦄`, for any premise pins: a gate that no longer holds keeps the step stale (a corollary of `Premise.stale_spec`) |
| `in_force_spec`, `read_spec`, `check_spec` | the models; `names_total`, `in_force_total`, `read_total`, `check_total` |
| `Conform.adopt_read_implements` | `adoptedOf x = Calculus.adopt (premiseTri (revisionOf r p)) (a.map (premiseTri ∘ revisionOf · p))` |
| `Conform.adopt_check_implements` | `r = Ok () ↔ Calculus.admit .deny [w, done, ¬superseded, declared, resolved, named, moved] = .pass` |

**Mutants** (`proofs/mutants.py`; calibrated with `--only`; each breaks
the theorems listed there, among them the one named here):

| Mutant | Site | Breaks |
|---|---|---|
| `adopt-every-step` (update every step) | `names` compares the record only | `rebind_is_local` |
| `adopt-latest-on-read` (silently adopt latest) | an unadopted premise whose record resolves reads `Held` | `rebind_not_mechanical_evidence`, `rebind_does_not_satisfy_gate`, `rebind_preserves_history`, `read_spec` |
| `adopt-ignores-named` (silently adopt latest, at the write) | the `NotNamed` refusal removed | `rebind_requires_resolved_selection`, `rebind_does_not_rewind`, `check_spec` |
| `adopt-erases-recorded` (erase the old pin) | `original` taken from the adopted revision | `rebind_preserves_history`, `read_spec` |
| `adopt-passes` (rebinding as a passing receipt) | an adopted premise reads `Held` | `rebind_does_not_satisfy_gate`, `rebind_not_mechanical_evidence`, `rebind_preserves_history`, `read_spec` |
| `adopt-unmarked` | `adopted: false` under an adoption | `rebind_not_mechanical_evidence`, `read_spec` |
| `adopt-unresolved-accepted` (accept an unresolved target) | `None => Ok(())` | `rebind_requires_resolved_selection`, `rebind_does_not_rewind`, `check_spec` |
| `adopt-open-step` (move the cursor back) | the `NotDone` refusal removed: an open step, the cursor's own, is adopted for | `rebind_does_not_rewind`, `rebind_requires_resolved_selection`, `check_spec` |
| `adopt-in-force-oldest` | the first adoption is in force | `in_force_loop_spec` |
| `adopt-law-erases-original`, `-unmarked`, `-adopts-unadopted`, `-ignores-adoption` | the law's definition | `adopt_keeps_original`, `adopt_says_so`, `adopt_none_refines`, `adopt_in_force` |

A mutant also breaks the other theorems of its function whose proofs step
through the mutated line; the table lists every theorem each one breaks, as
calibrated. All thirteen are calibrated with `proofs/mutants.py --only`, and
so are the earlier mutants of `plan/premise.rs`, `plan/recheck.rs`,
`plan::current` and the sorts, whose proofs the new ones sit beside.

**Tested and unproved.** Parsing `--step`, `--premise` and `--revision`;
comparing the named revision with the present blob ID (a prefix of at
least eight hex digits, text); finding the step by its exact path and
whether its done event recorded the ID; resolving and hashing the record
(the step premises' resolver); writing, naming and reading the adoption
file; the ordinal re-check under the lock; the rendering. "Removing this
check fails a test": reading premises without their adoptions, and
dropping the named-revision comparison.

### The command

```text
writfold kb plan repin --step <PATH> --premise <ID> --revision <REV> \
    --reason TEXT --by WHO [--run ID] [--repo DIR]
```

- `plan repin` without `--premise` is the policy repin, unchanged, byte for
  byte. `--premise` needs `--step` and `--revision`; `--step` and
  `--revision` are refused without it. The premise form never adopts
  policy, and the policy form never adopts a premise.
- One premise of one step per command, both named exactly: the step by
  its path as `plan status` prints it (`change#1/implement`), the premise by
  the record ID its done event recorded. There is no "every step" and no
  "every premise" form.
- `--revision` names the revision the person reviewed: the record's Git
  blob ID as `plan status` prints it after `now` (eight hex digits), or
  longer. The command refuses when the record is at another revision now.
  Nothing adopts "the latest" without naming it.
- `--by` is **reported identity, not authenticated**: the text the caller
  gives, as for `plan skip` and the policy repin. The commit that shares
  the file carries Git's author, which is also unauthenticated.

Refusals (exit 3, nothing written), in the kernel's order after the step
is found: `not adopted: <step> is not a step of run <run>` (missing), the
run is closed, the step is not done (open or skipped), it is an earlier
round of its loop, its done event recorded no premise `<ID>` (naming those
it recorded), `<ID>` does not resolve here (`missing`, `ambiguous`,
`unreadable`, as at `plan advance`), the record is at `<now>`, not the
named revision, or it is at the revision in force (nothing to adopt).

### The adoption file

`runs/<run>/plan/adoptions/adopt-<step>@<record>.<n>.json`: the step
encoded as event file names are (`/` as `~`, `#` as `.`), the record ID
with `/` as `~` and `:` as `+`, and `<n>` the adoption's ordinal for that
premise of that step (1, 2, …). Create-new through the write protocol,
never changed; a second adoption of the same premise at the same ordinal
is a write conflict, and under the lock the ordinal is re-checked
(`plan::recheck::still_stands`, as a splice's is). It ends with a digest
over the rest, like a plan event; an edited file reads invalid, is listed
with the plan's invalid events, and is never in force.

```json
{
  "schema": "writfold-plan-adoption/1",
  "run": "run-…",
  "node": "change#1/implement",
  "premise": "D-0042",
  "ordinal": 1,
  "done": {"path": "runs/run-…/plan/done-change.1~implement.json", "sha256": "…"},
  "from": "3f2a1b0c…",
  "to": {"path": "decisions/D-0042.md", "blob": "77d0e9a4…"},
  "reason": "the rewrite keeps the rule the step relied on",
  "by": "owner",
  "recorded": "2026-12-03T10:00:00Z",
  "digest": "sha256:…"
}
```

`done` names the completion and the SHA-256 of its bytes when adopted;
`from` is the revision in force before (the done event's, or the previous
adoption's); `to` is the revision adopted. The directory is under `plan/`
but not in it, so the fold, which reads `plan/*.json`, never sees an
adoption: the cursor and every step's state are what they were. A new
schema name, `writfold-plan-adoption/1`, and a new sort for it,
`Calculus.Thing.adoption` (`proofs/Calculus/Entity.lean`: an entity, kept
create-new, on an evidence class, naming a run, a plan event and the
record, of rank 5), whose `[[sort]]` row (rule 7) lands with the schema.

### Reading

`plan status`, `resume`'s plan line and `writfold watch` read each recorded
premise through `adopt::read`, with the adoption `adopt::in_force` names.
The done line stays the record of completion; the premise line says how
the premise reads now and on what:

```text
step change#1/implement [done] quality [satisfied] @runs/run-…/plan/done-change.1~implement.json:1
  premise: D-0042 [adopted] recorded 3f2a1b0c, adopted 77d0e9a4 by owner: the rewrite keeps the rule @runs/run-…/plan/adoptions/adopt-change.1~implement@D-0042.1.json:1
```

| Premise word | When |
|---|---|
| `held` / `moved` / `unresolved: …` | no adoption: as before |
| `adopted` | an adoption is in force and the record is at the adopted revision |
| `adopted, moved` | the record moved again since the adoption (`recorded …, adopted …, now …`) |
| `adopted, unresolved: …` | the record no longer resolves |

- A step whose gates hold and whose premises hold or are `adopted` reads
  `[done]` without `!stale`. A gate that no longer holds keeps `!stale`
  whatever was adopted (`rebind_keeps_gates_owed`), including a gate that
  declares the same record as a premise (#326): its receipt recorded the
  old revision and stays stale until `gate run` checks it again. An
  adoption writes no receipt and changes none.
- A status read never adopts (`adopt_none_refines`): without an adoption
  file a moved premise reads `moved`.
- JSON: the same `more` entries with `label` `premise`; no key is added.

### Protocol

The plan's append, unchanged in shape: one create-new file under the write
lock, after a re-check that the ordinal decided is still the next one for
that premise. The record is resolved and hashed before the lock, as at
`plan advance`; an edit between the hash and the write records the
revision read, which the next status reads `adopted, moved`.
`spec/Loop.tla` (the smallest model of a create-new append named by
ordinal) gains the adoption: other writers edit the record in each clone's
work tree at any moment, two operators review, name, decide and publish,
clones merge, and a crash kills a clone's operators between any two steps.
Properties: `HistoryKept` (the done event's revision is never rewritten),
`AdoptedAsNamed` (every adoption is of the revision its operator named),
`AdoptionsContiguous`, `ReadsHonest` (a status read says held exactly when
the record is at the revision in force). Mutants: `AdoptLatest` (no named
check) fails `AdoptedAsNamed`, `EraseOldPin` (the done event rewritten)
fails `HistoryKept`, `StatusAdopts` (a read takes a moved record as held)
fails `ReadsHonest`. Probe `EditAfterRead`: an adoption whose revision the
record has already left is reachable, and reads moved.

### What an existing setup can notice

Nothing until `plan repin --premise` is used: the policy repin, every plan
event, receipt and row are unchanged. An older binary reading a run with
adoptions ignores `plan/adoptions/`, so it reads such a premise `moved`
(the answer it gave before the adoption) and counts the files as left over
in the run's accounting (`coverage=partial`).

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
| dev.57 | [#326](https://github.com/writfold-dev/writfold/issues/326) | gate premises: the amendment, `gate::premise`, its claims, mutants and model, then `premises = [...]` and the receipt key (built) |
| dev.58 | [#327](https://github.com/writfold-dev/writfold/issues/327) | adoption: the amendment, `Calculus.adopt`, `plan::adopt`, its claims, mutants and model, then `plan repin --premise` and the adoption file (built) |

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

## As built: gate premises (v0.6.0-dev.57)

- **Proofs before wiring.** The law, the three kernels, their theorems
  and mutants, and the extended model were committed before any verb
  changed, as the amendment says. All ten new mutants (six over the
  kernels, four over the law, each law named by one) are calibrated with
  `proofs/mutants.py --only`, and so are the 48 earlier mutants of
  `gate.rs`, `pin.rs` and `command/mod.rs`, whose proofs the new
  theorems reuse; the proofs
  build, the axiom audit and the law and claims coverage pass in the
  developer loop. The claims record is written by `scripts/release
  claims` on `main`.
- **The model.** `spec/KbWriteGated.tla`, main configuration (two setters,
  a lock-taking editor, three record edits, two premise edits between two
  revisions, two receipts, one power loss): complete, no error, 631,042,113
  states generated (148,241,767 distinct, depth 31) in ten minutes. The
  mutants `NoPremiseRecheck` and `NoPremisePin` fail `ObservedInput` and
  `GatedPremiseHeld`; the probe `CheckerReadRecorded` is reachable at
  depth 8 (A to B to A while the command runs, the checker reads B, the
  receipt records A and passes). The three earlier mutants and the
  `OutsideEdit` probe still fail as before. The receipts a run files are
  now bounded (`MaxReceipts`, two in the main configuration, three in the
  others), where any set of the six possible receipts could be filed
  before; see the [assurance page](../guide/assurance.md).
- **Wiring** (`crates/writfold-kb/src/gate/premises.rs`): the key's check,
  the digest line, resolution (the step premises' resolver, one per ID
  for every definition a reader judges), the capture refusal, the read
  after the command, the judgment of a receipt's entries against the
  declared IDs (a declared ID the receipt did not record has an empty
  revision: `not recorded`, never held), and the rendering. The receipt
  key reuses the done event's `premises` writer and reader. `gate/pins.rs`
  now calls `gate::premise::evidence` for every receipt, with the time pin
  and the premise pins in one list. `gate/ground.rs` grounds a cited
  receipt only while its premises hold.
- **Rendering:** one `premise:` line per declared premise on the gate row
  (the deciding receipt's), and a stale row's `why:` is `no longer holds:
  premise D-0042 [moved]; run the gate again to check against the record
  as it is now` when the definition is unchanged. A set change reads `the
  definition changed since this receipt`, since the digest moves with it.
- **Tests:** `crates/writfold-kb/tests/gate_premises.rs` (held, moved,
  rerun, deleted, unresolved refusal with the command not run, an edit
  during the command, the set in the definition and its order, the key's
  checks) and `gate_faults.rs` (every kill point of the receipt write, with
  a premise declared: no receipt or a whole one). Removing the premise
  pins from `gate/pins.rs` fails two of those tests; removing the read
  after the command fails one. The journey recipe's stage 3 moves each
  binding on its own (`crates/writfold/tests/kb_ontology_journey_recipe.rs`).

## As built: adoption (v0.6.0-dev.58)

- **Proofs before wiring.** The law, the four kernels, their theorems and
  the thirteen mutants were committed before any verb changed; the
  developer loop in the proofs image ran the drift check, `lake build`, the
  axiom audit (3346 theorems) and law and claims coverage, and calibrated
  the new mutants and the earlier ones of `plan/premise.rs`,
  `plan/recheck.rs`, `plan::current` and the sorts. The claims record is
  written by `scripts/release claims` on `main`.
- **The model.** `spec/Loop.tla` with `Loop.adopt.cfg` (two clones, three
  edits, a crash): complete, no error, 48,404,321 states generated
  (1,663,904 distinct, depth 31); `Loop.adopt-same.cfg`: 755,768 distinct.
  The three mutants fail their property and the probe is reachable; the
  four earlier configurations run as before.
- **Wiring.** `crates/writfold-kb/src/plan/adoption.rs` (the file: name,
  bytes, parse, read, next ordinal) and `plan/adopt.rs` (the verb, the
  refusals, the rendered line, the re-check under the lock, a new
  `Decided::Adoption` beside the plan's other decisions). `Loaded::open`
  reads the run's adoptions with its events, lists an invalid adoption with
  the invalid events, and `premise::judge` reads each recorded premise
  through `adopt::in_force` and `adopt::read`; the pin it keeps is the one
  in force, so `premise::stale`, the plan's summary and `resume`'s line take
  it unchanged. The run accounting judges `plan/adoptions/*.json`.
- **CLI.** `--step`, `--premise` and `--revision` are taken by `plan repin`
  only; all three or none. `--revision` is eight to 64 hex digits, compared
  as a prefix of the present blob (text, tested).
- **Tests:** `crates/writfold-kb/tests/plan_adopt.rs` (status reads adopt
  nothing; the adoption file, both revisions, the done event's blob before
  and after; `[adopted]` and `[adopted, moved]`; a second adoption in force;
  every refusal; an adoption changes its own step only; the policy repin
  takes no premise) and `plan_adopt_faults.rs` (every kill point of the
  write: no adoption or a whole one, the done event's blob unchanged, a
  rerun writes it or finds nothing to adopt; another session's adoption
  between read and lock refused by the re-check). Reading premises without
  their adoptions fails two tests; dropping the named-revision comparison
  fails one. The journey replays it (stage 5).

## Unresolved questions

None blocks the kernels. For the owner to amend:

1. **`plan repin` as a rebinding.** Settled by the
   [adoption amendment](#adoption-implementation-amendment-327) (#327):
   not every moved premise at once, as sketched here, but one premise of
   one step per command, at a revision the person names, in a file of its
   own; the policy repin is unchanged and its `repin_check` gains no input.
   The rule for the revision in force is `plan::adopt::in_force` (the
   newest adoption naming the premise), not `policy::repin::in_force`,
   because it selects by step and record, not by a flag the caller computes.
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
- 2026-12-03: the gate-premises implementation amendment (#326) accepted
  under the standing acceptance, before wiring: the law
  `Calculus.premised`, three kernels in `gate::premise` (the composition
  that `gate/pins.rs` made in caller code moves into the proved core), the
  five conformance statements of the journey RFC as theorems with their
  mutants, the observed-input snapshot contract (the checker is handed
  nothing; the receipt's revision is the one read before and after the
  command), `spec/KbWriteGated.tla` extended, and the additive receipt key
  under the unchanged schema `writfold-gate-receipt/1`.
- 2026-12-03: gate premises built (#326, v0.6.0-dev.57) as amended; as
  built above. The model's receipts are now filed by gate runs, bounded by
  `MaxReceipts` so that the check with the premise completes.
- 2026-12-03: the adoption amendment (#327) accepted under the standing
  acceptance, before wiring: the law `Calculus.adopt`, four kernels in
  `plan::adopt`, the six theorems of the journey RFC with their mutants,
  `spec/Loop.tla` extended with the adoption append, edits of the record,
  merges and a crash, and a new file and schema,
  `writfold-plan-adoption/1`, beside the done event. The command is
  `plan repin --step --premise --revision`: one premise of one step, at
  the revision the person names; `--by` is reported, not authenticated.
  Chosen over a premise form of the policy repin that adopted every moved
  premise at once, which would silently adopt revisions nobody reviewed.
- 2026-12-03: adoption built (#327, v0.6.0-dev.58) as amended; as built
  above. Implementation marked `complete`: step premises, gate premises and
  adoption are all built.
