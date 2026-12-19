import Writfold.GateBase
import Writfold.GatePremise
import Writfold.ReceiptTime

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.GatePremise

/-- Selection sees the original outcome and binding, even on expiry. A
receipt decides only while the definition declares a change base exactly
when the receipt recorded one, and a declared base holds (#507). -/
theorem eligible_spec (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (ps : Slice pin.Pin) (t : receipt.ReceiptTime) (b : gate.base.Base) :
    receipt.eligible r d c s ps t b ⦃ e => e.outcome = r.outcome ∧ e.bound = r.bound ∧
      (Gate.isCurrent e = true ↔ Gate.About d.val c.val r ∧ s = true ∧
        (∀ p ∈ ps.val, p = .Held) ∧ Pin.own t = .Held ∧ b.declared = b.recorded ∧
        (b.declared = true → b.pin = .Held)) ⦄ := by
  unfold receipt.eligible
  step with GateBase.evidence_spec as ⟨e, he⟩
  step with Pin.time_pin_exact as ⟨age, ha⟩
  have hc := GateBase.isCurrent_baseEvid d.val c.val s ps.val b r
  have hc2 := isCurrent_premisedEvid d.val c.val s ps.val r
  rw [← he, hc2, GateBase.holdsB_iff] at hc
  have ho : e.outcome = r.outcome := by rw [he]; rfl
  have hb : e.bound = r.bound := by rw [he]; rfl
  unfold Pin.own
  rw [← ha]
  cases hs : e.same_scope <;> cases age <;>
    simp [ho, hb, Gate.isCurrent, hs] at hc ⊢ <;> tauto

theorem eligible_total (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (ps : Slice pin.Pin) (t : receipt.ReceiptTime) (b : gate.base.Base) :
    receipt.eligible r d c s ps t b ⦃ _ => True ⦄ :=
  WP.spec_mono (eligible_spec r d c s ps t b) (fun _ _ => trivial)

end Writfold.Core.GatePremise

namespace Writfold.Core.Conform

/-- The premise list does not decide whether to supply a time pin, and the
definition decides whether a base pin is required (#507). -/
theorem eligible_implements (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (ps : Slice pin.Pin) (t : receipt.ReceiptTime) (b : gate.base.Base) :
    receipt.eligible r d c s ps t b ⦃ e => Core.Gate.isCurrent e =
      Calculus.receiptCounts (Core.Gate.isCurrent (Core.Gate.evid d.val c.val r))
        (s && decide (b.declared = b.recorded))
        (ps.val.map premiseTri ++ (if b.declared = true then [premiseTri b.pin] else []))
        (premiseTri (Core.Pin.own t)) ⦄ := by
  apply WP.spec_mono (Core.GatePremise.eligible_spec r d c s ps t b)
  rintro e ⟨_, _, hc⟩
  have hp : ∀ p : pin.Pin, premiseTri p = .yes ↔ p = .Held := by
    intro p; cases p <;> simp [premiseTri]
  rw [Bool.eq_iff_iff, hc, Calculus.receipt_counts_iff, Core.Gate.isCurrent_evid]
  by_cases hd : b.declared = true
  · simp only [hd, if_true, List.mem_append, List.mem_map, List.mem_singleton, Bool.and_eq_true,
      decide_eq_true_eq, true_implies]
    constructor
    · rintro ⟨ha, hs, hh, hown, hdr, hb⟩
      refine ⟨ha, ⟨hs, hdr⟩, ?_, (hp _).mpr hown⟩
      rintro t' (⟨p, hpm, rfl⟩ | rfl)
      · exact (hp p).mpr (hh p hpm)
      · exact (hp _).mpr hb
    · rintro ⟨ha, ⟨hs, hdr⟩, hall, hown⟩
      exact ⟨ha, hs, fun p hpm => (hp p).mp (hall _ (Or.inl ⟨p, hpm, rfl⟩)), (hp _).mp hown, hdr,
        (hp _).mp (hall _ (Or.inr rfl))⟩
  · have hd' : b.declared = false := by simpa using hd
    simp only [hd', Bool.false_eq_true, if_false, List.append_nil, List.mem_map, Bool.and_eq_true,
      decide_eq_true_eq, false_implies, and_true, forall_exists_index, and_imp,
      forall_apply_eq_imp_iff₂, hp]
    tauto

end Writfold.Core.Conform
