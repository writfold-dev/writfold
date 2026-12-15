import Writfold.GatePremise
import Writfold.ReceiptTime

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.GatePremise

/-- Selection sees the original outcome and binding, even on expiry. -/
theorem eligible_spec (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (ps : Slice pin.Pin) (t : receipt.ReceiptTime) :
    receipt.eligible r d c s ps t ⦃ e => e.outcome = r.outcome ∧ e.bound = r.bound ∧
      (Gate.isCurrent e = true ↔ Gate.About d.val c.val r ∧ s = true ∧
        (∀ p ∈ ps.val, p = .Held) ∧ Pin.own t = .Held) ⦄ := by
  unfold receipt.eligible
  step with evidence_spec as ⟨e, he⟩
  step with Pin.time_pin_exact as ⟨age, ha⟩
  have hc := isCurrent_premisedEvid d.val c.val s ps.val r
  rw [← he] at hc
  have ho : e.outcome = r.outcome := by rw [he]; rfl
  have hb : e.bound = r.bound := by rw [he]; rfl
  unfold Pin.own
  rw [← ha]
  cases hs : e.same_scope <;> cases age <;>
    simp [ho, hb, Gate.isCurrent, hs] at hc ⊢ <;> tauto

theorem eligible_total (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (ps : Slice pin.Pin) (t : receipt.ReceiptTime) :
    receipt.eligible r d c s ps t ⦃ _ => True ⦄ :=
  WP.spec_mono (eligible_spec r d c s ps t) (fun _ _ => trivial)

end Writfold.Core.GatePremise

namespace Writfold.Core.Conform

/-- The premise list does not decide whether to supply a time pin. -/
theorem eligible_implements (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (ps : Slice pin.Pin) (t : receipt.ReceiptTime) :
    receipt.eligible r d c s ps t ⦃ e => Core.Gate.isCurrent e =
      Calculus.receiptCounts (Core.Gate.isCurrent (Core.Gate.evid d.val c.val r)) s
        (ps.val.map premiseTri) (premiseTri (Core.Pin.own t)) ⦄ := by
  apply WP.spec_mono (Core.GatePremise.eligible_spec r d c s ps t)
  rintro e ⟨_, _, hc⟩
  have hp : ∀ p : pin.Pin, premiseTri p = .yes ↔ p = .Held := by
    intro p; cases p <;> simp [premiseTri]
  rw [Bool.eq_iff_iff, hc, Calculus.receipt_counts_iff, Core.Gate.isCurrent_evid]
  simp only [List.mem_map, forall_exists_index, and_imp, forall_apply_eq_imp_iff₂, hp]

end Writfold.Core.Conform
