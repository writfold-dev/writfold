import Extracted.WritfoldCore.Gate
import Extracted.WritfoldCore.Gate.Premise
import Extracted.WritfoldCore.Pin
import Extracted.WritfoldCore.Types
import Writfold.Current
import Writfold.Pin
import Writfold.Premise
import Writfold.Command

/-!
# Gate premises (#326)

Theorems over the Aeneas translation of `writfold_core::gate::premise`
(`docs/rfcs/2026-12-02-premise-pins.md`, "Gate premises: implementation
amendment"): a gate may declare the KB records its check is about, a
receipt records each one's revision as `gate run` observed it, and a
premise is one more pin of the receipt.

- `pin_spec`, `gate_premise_unresolved`: a declared premise's pin is
  `pin::revision`'s; one that does not resolve here is unreadable, so it
  never counts as held (and never as moved, law R).
- `same_set_spec`: a receipt recorded the declared premise set exactly
  when its recorded IDs are the declared ones, in order, byte for byte.
- `evidence_spec`: the model of `evidence`.
- `gate_premises_current`: a receipt decides exactly when it decides
  without premises (bound, the current definition, the current non-empty
  content), it recorded the declared set, and every pin holds.
- `gate_premise_set_bound`: a receipt is about the current definition only
  when it recorded the declared set: adding or removing a declared premise
  (which also changes the definition digest, a tested boundary) unbinds
  every earlier receipt.
- `gate_premises_no_bypass`: premises only withhold: the outcome and the
  binding are the receipt's, and a receipt that decides is about the
  present subject and definition whatever its premises say.
- `gate_no_premises_refines`: with no pin and the (empty) set recorded,
  `evidence` is `gate::evidence` exactly: a gate that declares no premise
  decides as before.
- `gate_premise_unheld_never_current`: one pin that does not hold (a
  premise that moved or does not resolve, or a receipt that aged) is
  enough.

Each of the five named theorems unfolds the function it is about, so a
mutant of that function breaks the theorem itself (`proofs/mutants.py`).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.GatePremise

open Writfold.Core.Gate (evid About isCurrent)

/-! ## `pin` -/

/-- A declared premise's pin is `pin::revision` of what the receipt
recorded against the present revision, read only when it resolves. -/
theorem pin_spec (r : Slice U8) (res : Bool) (n : Slice U8) :
    gate.premise.pin r res n ⦃ q =>
      q = Premise.revisionOf r.val (if res then some n.val else none) ⦄ := by
  unfold gate.premise.pin
  cases res
  · simp only [Bool.false_eq_true, ite_false]
    exact Premise.revision_spec r none
  · simp only [ite_true]
    exact Premise.revision_spec r (some n)

/-- A premise that does not resolve here (no record, two records, a file
that cannot be read) is unreadable: it never counts as held, and never
claims that the record moved. -/
theorem gate_premise_unresolved (r n : Slice U8) :
    gate.premise.pin r false n ⦃ q => q = .Unreadable ⦄ := by
  unfold gate.premise.pin
  simp only [Bool.false_eq_true, ite_false]
  exact Premise.revision_unresolved r

/-- `pin` never fails, for any input. -/
theorem pin_total (r : Slice U8) (res : Bool) (n : Slice U8) :
    gate.premise.pin r res n ⦃ _ => True ⦄ :=
  WP.spec_mono (pin_spec r res n) (fun _ _ => trivial)

/-! ## `same_set` -/

theorem map_val_eq_iff (a b : List (alloc.vec.Vec U8)) :
    a.map (·.val) = b.map (·.val) ↔
      a.length = b.length ∧ ∀ i (h1 : i < a.length) (h2 : i < b.length), a[i].val = b[i].val := by
  constructor
  · intro h
    have hl : a.length = b.length := by simpa using congrArg List.length h
    refine ⟨hl, fun i h1 h2 => ?_⟩
    have := congrArg (fun l => l[i]?) h
    simpa [List.getElem?_map, h1, h2] using this
  · rintro ⟨hl, hpt⟩
    apply List.ext_getElem (by simp [hl])
    intro i h1 h2
    simp only [List.getElem_map]
    exact hpt i (by simpa using h1) (by simpa using h2)

/-- A receipt recorded the declared premise set exactly when its recorded
IDs are the declared ones, in order, byte for byte. -/
theorem same_set_spec (dl rl : Slice (alloc.vec.Vec U8)) :
    gate.premise.same_set dl rl ⦃ b => b = true ↔ dl.val.map (·.val) = rl.val.map (·.val) ⦄ := by
  unfold gate.premise.same_set
  rw [map_val_eq_iff]
  dsimp only
  split
  · rename_i heq
    have hl : dl.val.length = rl.val.length := by
      have := congrArg (fun x : Usize => x.val) heq
      simpa [Slice.len, Slice.length] using this
    apply WP.spec_mono (Command.named_spec dl rl)
    intro b hb
    rw [hb]
    constructor
    · rintro ⟨⟨_, hpt⟩, _⟩
      exact ⟨hl, hpt⟩
    · rintro ⟨_, hpt⟩
      exact ⟨⟨by omega, hpt⟩, fun ⟨h, _⟩ => by omega⟩
  · rename_i hne
    simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_and]
    intro hl
    apply absurd _ hne
    apply UScalar.eq_of_val_eq
    simpa [Slice.len, Slice.length] using hl

/-- `same_set` never fails, for any input. -/
theorem same_set_total (dl rl : Slice (alloc.vec.Vec U8)) :
    gate.premise.same_set dl rl ⦃ _ => True ⦄ :=
  WP.spec_mono (same_set_spec dl rl) (fun _ _ => trivial)

/-! ## `evidence` -/

/-- Every pin holds. -/
def allHeld (ps : List pin.Pin) : Bool := ps.all Pin.heldB

theorem allHeld_iff (ps : List pin.Pin) : allHeld ps = true ↔ ∀ p ∈ ps, p = .Held := by
  simp [allHeld, List.all_eq_true, Pin.heldB_iff]

/-- `evidence` on the model: `gate::evidence`'s flags, about the current
definition only with the declared set, and about the present only while
every pin holds. -/
def premisedEvid (d c : List U8) (s : Bool) (ps : List pin.Pin) (r : gate.Recorded) :
    gate.Evidence :=
  { outcome := r.outcome,
    same_definition := decide (r.definition.val = d) && s,
    same_scope := decide (c ≠ [] ∧ r.content.val = c) && allHeld ps,
    bound := r.bound }

/-- `current_under`'s answer as `allHeld`. -/
theorem current_under_allHeld (about : Bool) (ps : Slice pin.Pin) :
    pin.current_under about ps ⦃ b => b = (about && allHeld ps.val) ⦄ := by
  apply WP.spec_mono (Pin.current_under_spec about ps)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Bool.and_eq_true, allHeld_iff]

theorem evidence_spec (r : gate.Recorded) (d c : Slice U8) (s : Bool) (ps : Slice pin.Pin) :
    gate.premise.evidence r d c s ps ⦃ e => e = premisedEvid d.val c.val s ps.val r ⦄ := by
  unfold gate.premise.evidence
  step with Gate.evidence_spec as ⟨ e, he ⟩
  subst he
  split
  all_goals
    step with current_under_allHeld as ⟨ b, hb ⟩
    subst hb
    simp_all [premisedEvid, evid]

/-- `evidence` never fails, for any input. -/
theorem evidence_total (r : gate.Recorded) (d c : Slice U8) (s : Bool) (ps : Slice pin.Pin) :
    gate.premise.evidence r d c s ps ⦃ _ => True ⦄ :=
  WP.spec_mono (evidence_spec r d c s ps) (fun _ _ => trivial)

theorem isCurrent_premisedEvid (d c : List U8) (s : Bool) (ps : List pin.Pin) (r : gate.Recorded) :
    isCurrent (premisedEvid d c s ps r) = true ↔
      About d c r ∧ s = true ∧ ∀ p ∈ ps, p = .Held := by
  simp only [isCurrent, premisedEvid, About, Bool.and_eq_true, decide_eq_true_eq, allHeld_iff]
  tauto

attribute [local step] Gate.evidence_spec current_under_allHeld

/-- A receipt of a gate with premises decides exactly when it decides
without them (bound, the current definition, the current non-empty
content), it recorded the declared premise set, and every pin holds. -/
theorem gate_premises_current (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (ps : Slice pin.Pin) :
    gate.premise.evidence r d c s ps ⦃ e => isCurrent e = true ↔
      About d.val c.val r ∧ s = true ∧ ∀ p ∈ ps.val, p = .Held ⦄ := by
  unfold gate.premise.evidence
  repeat' (first | step | split)
  all_goals
    simp only [WP.spec_ok, evid, isCurrent, About, Bool.and_eq_true, decide_eq_true_eq, allHeld_iff] at *
    try simp_all [allHeld_iff]
    try tauto

/-- A receipt is about the current definition only when it recorded the
premise set the definition declares now: a receipt taken before a premise
was added or removed is never about it. -/
theorem gate_premise_set_bound (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (ps : Slice pin.Pin) :
    gate.premise.evidence r d c s ps ⦃ e => e.same_definition = true ↔
      r.definition.val = d.val ∧ s = true ⦄ := by
  unfold gate.premise.evidence
  repeat' (first | step | split)
  all_goals
    simp only [WP.spec_ok, evid, decide_eq_true_eq] at *
    try simp_all [allHeld_iff]

/-- Premises only withhold: the outcome and the binding are the receipt's
own, and a receipt that decides is about the present subject, definition
and content, whatever its premises say. A held premise never stands in for
the subject, the run, the content or the check's answer. -/
theorem gate_premises_no_bypass (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (ps : Slice pin.Pin) :
    gate.premise.evidence r d c s ps ⦃ e => e.outcome = r.outcome ∧ e.bound = r.bound ∧
      (isCurrent e = true → About d.val c.val r) ⦄ := by
  unfold gate.premise.evidence
  repeat' (first | step | split)
  all_goals
    simp only [WP.spec_ok, evid, isCurrent, About, Bool.and_eq_true, decide_eq_true_eq, allHeld_iff] at *
    try simp_all [allHeld_iff]
    try tauto

/-- With no pin and the (empty) declared set recorded, `evidence` is
`gate::evidence` exactly: a gate that declares no premise decides as
before premises existed. -/
theorem gate_no_premises_refines (r : gate.Recorded) (d c : Slice U8) (ps : Slice pin.Pin)
    (h : ps.val = []) :
    gate.premise.evidence r d c true ps ⦃ e => e = evid d.val c.val r ⦄ := by
  unfold gate.premise.evidence
  repeat' (first | step | split)
  all_goals
    simp only [WP.spec_ok, evid, allHeld, h] at *
    try simp_all [allHeld_iff]

/-- One pin that does not hold is enough: a premise that moved or does not
resolve (or a receipt that aged) never lets the receipt decide. -/
theorem gate_premise_unheld_never_current (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (ps : Slice pin.Pin) (p : pin.Pin) (hp : p ∈ ps.val) (hne : p ≠ .Held) :
    gate.premise.evidence r d c s ps ⦃ e => isCurrent e = false ⦄ := by
  apply WP.spec_mono (evidence_spec r d c s ps)
  intro e he
  subst he
  cases h : isCurrent (premisedEvid d.val c.val s ps.val r)
  · rfl
  · exact absurd (((isCurrent_premisedEvid _ _ _ _ _).mp h).2.2 p hp) hne

end Writfold.Core.GatePremise
