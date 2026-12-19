import Extracted.WritfoldCore.Gate
import Extracted.WritfoldCore.Gate.Base
import Extracted.WritfoldCore.Gate.Premise
import Extracted.WritfoldCore.Pin
import Extracted.WritfoldCore.Types
import Writfold.Bytes
import Writfold.Current
import Writfold.Gate
import Writfold.GateInput
import Writfold.GatePremise
import Writfold.Pin
import Writfold.Premise

/-!
# A gate's change base (#507)

Theorems over the Aeneas translation of `writfold_core::gate::base`
(`docs/rfcs/2026-12-18-gate-change-base.md`): a gate may declare a `base`,
the receipt records the commit it resolved to, and the base is one more pin
beside the premises. Whether the pin is required is the definition's word
(`declared`), never what a caller supplied.

- `base_held_iff`: the pin is held exactly when the base resolved to one
  commit and that commit is the recorded one (and one was recorded).
- `base_moved_never_current`, `base_unresolved_never_current`: a declared
  base whose pin moved, or does not resolve, never lets the receipt decide,
  whatever its outcome. An unresolved base is never "moved" and never held
  (`base_unresolved_pin`).
- `declared_base_requires_pin`: a definition that declares a base and a
  receipt that recorded none (or the reverse) never decides, whatever pin
  the caller supplies. A reader that leaves the pin out cannot get a
  current answer from a definition that declares one.
- `base_only_withholds`: the outcome and the binding are the receipt's own,
  and a receipt that decides is one the premises alone would let decide.
- `no_base_unchanged`: with no base declared or recorded, `evidence` is
  `premise::evidence` exactly, whatever pin is passed.
- `base_moved_during_run_unknown`: a base that resolved differently after
  the command than before gives `Unknown`, whatever the ending.

Each theorem unfolds the function it is about, so a mutant of that function
breaks the theorem itself (`proofs/mutants.py`).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.GateBase

open Writfold.Core.Gate (evid About isCurrent keptOf outcomeOf)
open Writfold.Core.GatePremise (premisedEvid)

/-! ## `pin` -/

/-- The base's pin is `pin::revision` of the recorded commit against the
one commit it resolves to now, read only when it resolves. -/
theorem pin_spec (r : Slice U8) (res : Bool) (n : Slice U8) :
    gate.base.pin r res n ⦃ q =>
      q = Premise.revisionOf r.val (if res then some n.val else none) ⦄ := by
  unfold gate.base.pin
  exact GatePremise.pin_spec r res n

/-- The pin is held exactly when the base resolved to one commit and it is
the recorded one, a commit having been recorded. -/
theorem base_held_iff (r : Slice U8) (res : Bool) (n : Slice U8) :
    gate.base.pin r res n ⦃ q =>
      q = .Held ↔ res = true ∧ r.val ≠ [] ∧ n.val = r.val ⦄ := by
  apply WP.spec_mono (pin_spec r res n)
  intro q hq; subst hq
  cases res
  · simp [Premise.revisionOf]
  · by_cases h0 : r.val = []
    · simp [Premise.revisionOf, h0]
    · by_cases h1 : r.val = n.val
      · simp [Premise.revisionOf, h0, h1]
      · have h2 : ¬ n.val = r.val := fun e => h1 e.symm
        simp [Premise.revisionOf, h0, h1, h2]

/-- A base that does not resolve to one commit is unreadable: never held,
and never a claim that the base moved (law R). -/
theorem base_unresolved_pin (r n : Slice U8) :
    gate.base.pin r false n ⦃ q => q = .Unreadable ⦄ := by
  unfold gate.base.pin
  exact GatePremise.gate_premise_unresolved r n

theorem pin_total (r : Slice U8) (res : Bool) (n : Slice U8) :
    gate.base.pin r res n ⦃ _ => True ⦄ :=
  WP.spec_mono (pin_spec r res n) (fun _ _ => trivial)

/-! ## `evidence` -/

/-- Whether the base pin is satisfied: held, or not required. -/
def holdsB (b : gate.base.Base) : Bool :=
  match b.pin with
  | .Held => true
  | _ => !b.declared

theorem pins_hold_spec (b : gate.base.Base) :
    gate.base.pins_hold b ⦃ r => r = holdsB b ⦄ := by
  unfold gate.base.pins_hold
  rcases b with ⟨d, rc, p⟩
  cases p <;> cases d <;> simp [holdsB]

/-- `evidence` on the model: the premises' flags, about the current
definition only when the definition declares a base exactly when the
receipt recorded one, and about the present only while a declared base
holds. -/
def baseEvid (d c : List U8) (s : Bool) (ps : List pin.Pin) (b : gate.base.Base)
    (r : gate.Recorded) : gate.Evidence :=
  { outcome := r.outcome,
    same_definition := (premisedEvid d c s ps r).same_definition && decide (b.declared = b.recorded),
    same_scope := (premisedEvid d c s ps r).same_scope && holdsB b,
    bound := r.bound }

theorem evidence_spec (r : gate.Recorded) (d c : Slice U8) (s : Bool) (b : gate.base.Base)
    (ps : Slice pin.Pin) :
    gate.base.evidence r d c s b ps ⦃ e => e = baseEvid d.val c.val s ps.val b r ⦄ := by
  unfold gate.base.evidence
  step with GatePremise.evidence_spec as ⟨ e, he ⟩
  subst he
  split
  all_goals
    split
    all_goals
      first
      | (step with pins_hold_spec as ⟨ h, hh ⟩; subst hh; simp_all [baseEvid, premisedEvid])
      | simp_all [baseEvid, premisedEvid]

theorem evidence_total (r : gate.Recorded) (d c : Slice U8) (s : Bool) (b : gate.base.Base)
    (ps : Slice pin.Pin) :
    gate.base.evidence r d c s b ps ⦃ _ => True ⦄ :=
  WP.spec_mono (evidence_spec r d c s b ps) (fun _ _ => trivial)

theorem isCurrent_baseEvid (d c : List U8) (s : Bool) (ps : List pin.Pin) (b : gate.base.Base)
    (r : gate.Recorded) :
    isCurrent (baseEvid d c s ps b r) = true ↔
      isCurrent (premisedEvid d c s ps r) = true ∧ b.declared = b.recorded ∧
        holdsB b = true := by
  simp only [isCurrent, baseEvid, Bool.and_eq_true, decide_eq_true_eq]
  tauto

theorem holdsB_iff (b : gate.base.Base) :
    holdsB b = true ↔ (b.declared = true → b.pin = .Held) := by
  rcases b with ⟨d, rc, p⟩
  cases p <;> cases d <;> simp [holdsB]

/-- A declared base whose pin moved never lets the receipt decide,
whatever its outcome. -/
theorem base_moved_never_current (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (b : gate.base.Base) (ps : Slice pin.Pin) (hd : b.declared = true) (hp : b.pin = .Moved) :
    gate.base.evidence r d c s b ps ⦃ e => isCurrent e = false ⦄ := by
  apply WP.spec_mono (evidence_spec r d c s b ps)
  intro e he; subst he
  cases h : isCurrent (baseEvid d.val c.val s ps.val b r)
  · rfl
  · have := (holdsB_iff b).mp ((isCurrent_baseEvid _ _ _ _ _ _).mp h).2.2 hd
    simp [hp] at this

/-- A declared base that does not resolve (never held, never moved) never
lets the receipt decide. -/
theorem base_unresolved_never_current (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (b : gate.base.Base) (ps : Slice pin.Pin) (hd : b.declared = true)
    (hp : b.pin = .Unreadable) :
    gate.base.evidence r d c s b ps ⦃ e => isCurrent e = false ⦄ := by
  apply WP.spec_mono (evidence_spec r d c s b ps)
  intro e he; subst he
  cases h : isCurrent (baseEvid d.val c.val s ps.val b r)
  · rfl
  · have := (holdsB_iff b).mp ((isCurrent_baseEvid _ _ _ _ _ _).mp h).2.2 hd
    simp [hp] at this

/-- The pin is required by the definition: one that declares a base and a
receipt that recorded none (or the reverse) never decides, whatever pin the
caller supplies. -/
theorem declared_base_requires_pin (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (b : gate.base.Base) (ps : Slice pin.Pin) (hne : b.declared ≠ b.recorded) :
    gate.base.evidence r d c s b ps ⦃ e => isCurrent e = false ⦄ := by
  apply WP.spec_mono (evidence_spec r d c s b ps)
  intro e he; subst he
  cases h : isCurrent (baseEvid d.val c.val s ps.val b r)
  · rfl
  · exact absurd ((isCurrent_baseEvid _ _ _ _ _ _).mp h).2.1 hne

/-- A base only withholds: the outcome and the binding are the receipt's
own, and a receipt that decides is one the premises alone would let
decide. -/
theorem base_only_withholds (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (b : gate.base.Base) (ps : Slice pin.Pin) :
    gate.base.evidence r d c s b ps ⦃ e => e.outcome = r.outcome ∧ e.bound = r.bound ∧
      (isCurrent e = true → isCurrent (premisedEvid d.val c.val s ps.val r) = true) ⦄ := by
  apply WP.spec_mono (evidence_spec r d c s b ps)
  intro e he; subst he
  refine ⟨rfl, rfl, fun h => ((isCurrent_baseEvid _ _ _ _ _ _).mp h).1⟩

/-- With no base declared or recorded, `evidence` is the premises' exactly,
whatever pin is passed. -/
theorem no_base_unchanged (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (b : gate.base.Base) (ps : Slice pin.Pin) (hd : b.declared = false) (hr : b.recorded = false) :
    gate.base.evidence r d c s b ps ⦃ e => e = premisedEvid d.val c.val s ps.val r ⦄ := by
  apply WP.spec_mono (evidence_spec r d c s b ps)
  intro e he; subst he
  rcases b with ⟨d0, rc, p⟩
  simp only at hd hr
  subst hd hr
  cases p <;> simp [baseEvid, holdsB, premisedEvid]

/-! ## During the run -/

/-- The base moved while the command ran: an answer missing on either side,
or not the same commit. -/
def movedOf (before after : List U8) : Bool :=
  decide (before = [] ∨ after = [] ∨ before ≠ after)

theorem moved_during_spec (before after : Slice U8) :
    gate.base.moved_during before after ⦃ m => m = movedOf before.val after.val ⦄ := by
  unfold gate.base.moved_during
  step with core.slice.Slice.is_empty_spec as ⟨ e1, he1 ⟩
  split
  · rename_i h1
    have : before.val = [] := by
      have : before.length = 0 := by simpa [h1] using he1.symm
      simpa [Slice.length] using this
    simp [movedOf, this]
  · rename_i h1
    step with core.slice.Slice.is_empty_spec as ⟨ e2, he2 ⟩
    split
    · rename_i h2
      have : after.val = [] := by
        have : after.length = 0 := by simpa [h2] using he2.symm
        simpa [Slice.length] using this
      simp [movedOf, this]
    · rename_i h2
      step with same_spec as ⟨ b3, hb3 ⟩
      simp only [movedOf, WP.spec_ok]
      have hb : before.val ≠ [] := by
        intro h0; apply h1; rw [he1]; simp [Slice.length, h0]
      have ha : after.val ≠ [] := by
        intro h0; apply h2; rw [he2]; simp [Slice.length, h0]
      by_cases hs : before.val = after.val
      · simp [hb, ha, hs] at hb3 ⊢
        simp [hb3]
      · have : ¬ b3 = true := fun h => hs (hb3.mp h)
        simp [hb, ha, hs, this]

theorem moved_during_total (before after : Slice U8) :
    gate.base.moved_during before after ⦃ _ => True ⦄ :=
  WP.spec_mono (moved_during_spec before after) (fun _ _ => trivial)

/-- `outcome` on the model: `input::outcome` with inputs that held only
while the base stayed the same commit. -/
theorem outcome_spec (e : gate.Ending) (sm answered : Bool) (k : gate.Kept) (ih : Bool)
    (before after : Slice U8) :
    gate.base.outcome e sm answered k ih before after ⦃ o =>
      o = keptOf (outcomeOf e (sm || !(ih && !movedOf before.val after.val)) answered) k ⦄ := by
  unfold gate.base.outcome
  cases ih
  · simpa using GateInput.outcome_spec e sm answered k false
  · simp only [ite_true]
    step with moved_during_spec as ⟨ m, hm ⟩
    have := GateInput.outcome_spec e sm answered k (decide (¬ m = true))
    subst hm
    simpa using this

theorem outcome_total (e : gate.Ending) (sm answered : Bool) (k : gate.Kept) (ih : Bool)
    (before after : Slice U8) :
    gate.base.outcome e sm answered k ih before after ⦃ _ => True ⦄ :=
  WP.spec_mono (outcome_spec e sm answered k ih before after) (fun _ _ => trivial)

/-- A base that resolved differently after the command than before gives
`Unknown`, whatever the ending, the answer or the evidence kept. -/
theorem base_moved_during_run_unknown (e : gate.Ending) (sm answered : Bool) (k : gate.Kept)
    (before after : Slice U8) (h : before.val = [] ∨ after.val = [] ∨ before.val ≠ after.val) :
    gate.base.outcome e sm answered k true before after ⦃ o => o = .Unknown ⦄ := by
  apply WP.spec_mono (outcome_spec e sm answered k true before after)
  intro o ho
  have hm : movedOf before.val after.val = true := by simp [movedOf, h]
  rw [ho, hm]
  cases k <;> simp [keptOf, outcomeOf]

/-- A base that did not move changes nothing: the outcome is
`input::outcome`'s. -/
theorem no_base_move_unchanged (e : gate.Ending) (sm answered : Bool) (k : gate.Kept) (ih : Bool)
    (before after : Slice U8) (h : before.val ≠ [] ∧ after.val ≠ [] ∧ before.val = after.val) :
    gate.base.outcome e sm answered k ih before after ⦃ o =>
      o = keptOf (outcomeOf e (sm || !ih) answered) k ⦄ := by
  apply WP.spec_mono (outcome_spec e sm answered k ih before after)
  intro o ho
  have hm : movedOf before.val after.val = false := by simp [movedOf, h.1, h.2.1, h.2.2]
  rw [ho, hm]
  simp

/-- A receiver's base binds a gate that declares one and only the same
commit the receipt recorded; with nothing declared or nothing named it binds
nothing (#507). -/
def bindsOf (declared named : Bool) (recorded receiver : List U8) : Bool :=
  decide (declared = false ∨ named = false ∨
    (recorded ≠ [] ∧ receiver ≠ [] ∧ recorded = receiver))

theorem receiver_binds_spec (declared named : Bool) (recorded receiver : Slice U8) :
    gate.base.receiver_binds declared named recorded receiver ⦃ b =>
      b = bindsOf declared named recorded.val receiver.val ⦄ := by
  unfold gate.base.receiver_binds
  cases declared
  · simp [bindsOf]
  · cases named
    · simp [bindsOf]
    · simp only [ite_true]
      step with core.slice.Slice.is_empty_spec as ⟨ e1, he1 ⟩
      split
      · rename_i h1
        have : recorded.val = [] := by
          have : recorded.length = 0 := by simpa [h1] using he1.symm
          simpa [Slice.length] using this
        simp [bindsOf, this]
      · rename_i h1
        step with core.slice.Slice.is_empty_spec as ⟨ e2, he2 ⟩
        split
        · rename_i h2
          have : receiver.val = [] := by
            have : receiver.length = 0 := by simpa [h2] using he2.symm
            simpa [Slice.length] using this
          simp [bindsOf, this]
        · rename_i h2
          step with same_spec as ⟨ b3, hb3 ⟩
          simp only [bindsOf, WP.spec_ok]
          have hb : recorded.val ≠ [] := by
            intro h0; apply h1; rw [he1]; simp [Slice.length, h0]
          have ha : receiver.val ≠ [] := by
            intro h0; apply h2; rw [he2]; simp [Slice.length, h0]
          by_cases hs : recorded.val = receiver.val
          · simp [hb, ha, hs] at hb3 ⊢
            simp [hb3]
          · have : ¬ b3 = true := fun h => hs (hb3.mp h)
            simp [hb, ha, hs, this]

theorem receiver_binds_total (declared named : Bool) (recorded receiver : Slice U8) :
    gate.base.receiver_binds declared named recorded receiver ⦃ _ => True ⦄ :=
  WP.spec_mono (receiver_binds_spec declared named recorded receiver) (fun _ _ => trivial)

/-- Under a receiver's base, a gate that declares one is bound exactly when
its receipt recorded a commit and it is the receiver's. -/
theorem receiver_base_binds (declared named : Bool) (recorded receiver : Slice U8)
    (hd : declared = true) (hn : named = true) :
    gate.base.receiver_binds declared named recorded receiver ⦃ b =>
      b = true ↔ (recorded.val ≠ [] ∧ receiver.val ≠ [] ∧ recorded.val = receiver.val) ⦄ := by
  apply WP.spec_mono (receiver_binds_spec declared named recorded receiver)
  intro b hb
  rw [hb]
  simp [bindsOf, hd, hn]

/-- A receipt that recorded another commit than the receiver's is not bound. -/
theorem receiver_base_differs_unbound (declared named : Bool) (recorded receiver : Slice U8)
    (hd : declared = true) (hn : named = true) (h : recorded.val ≠ receiver.val) :
    gate.base.receiver_binds declared named recorded receiver ⦃ b => b = false ⦄ := by
  apply WP.spec_mono (receiver_binds_spec declared named recorded receiver)
  intro b hb
  rw [hb]
  simp [bindsOf, hd, hn, h]

/-- With no base declared, or none named by the receiver, nothing is bound,
whatever the receipt recorded. -/
theorem no_receiver_base_unchanged (declared named : Bool) (recorded receiver : Slice U8)
    (h : declared = false ∨ named = false) :
    gate.base.receiver_binds declared named recorded receiver ⦃ b => b = true ⦄ := by
  apply WP.spec_mono (receiver_binds_spec declared named recorded receiver)
  intro b hb
  rw [hb]
  rcases h with h | h <;> simp [bindsOf, h]

end Writfold.Core.GateBase
