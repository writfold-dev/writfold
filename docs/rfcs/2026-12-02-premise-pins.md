---
rfc: "2026-12-02-premise-pins"
title: "Premise pins: a plan step pins the KB record revisions it relies on"
status: accepted
implementation: partial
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
