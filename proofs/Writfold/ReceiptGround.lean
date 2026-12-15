import Writfold.ReceiptTime
import Writfold.Conform.EvidenceGround

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Ground

/-- Exactly the original five conditions plus the cited filing's own time.
No condition requires this particular receipt to be the gate winner. -/
theorem ground_receipt_exact (f : ground.ReceiptFacts) (t : receipt.ReceiptTime) :
    receipt.of_receipt f t ⦃ g => g ≠ .Attested ∧ (g = .Grounded ↔
      f.same_subject = true ∧ f.same_definition = true ∧ f.same_content = true ∧
      f.passed = true ∧ f.gate_met = true ∧ Pin.own t = .Held) ⦄ := by
  unfold receipt.of_receipt
  step with Pin.time_pin_exact as ⟨p, hp⟩
  unfold Pin.own
  rw [← hp]
  cases p <;> simp
  exact WP.spec_and (of_receipt_never_attested f) (of_receipt_grounded_iff f)

/-- No value of aggregate standing can renew a citation that expired. -/
theorem another_pass_cannot_renew (f : ground.ReceiptFacts) (t : receipt.ReceiptTime)
    (expired : Pin.own t = .Aged) (standing : Bool) :
    receipt.of_receipt { f with gate_met := standing } t ⦃ g => g = .Ungrounded ⦄ := by
  apply WP.spec_mono (ground_receipt_exact _ t)
  rintro g ⟨na, hg⟩; cases g <;> simp_all

end Writfold.Core.Ground

namespace Writfold.Core.Conform

/-- The class remains checked, but a stale or unreadable filing gives no standing. -/
theorem cited_pass_implements (f : ground.ReceiptFacts) (t : receipt.ReceiptTime) :
    receipt.of_receipt f t ⦃ g => groundingOf g = Calculus.citedPass
      (f.same_subject && f.same_definition && f.same_content) f.passed f.gate_met
      (premiseTri (Core.Pin.own t)) ⦄ := by
  apply WP.spec_mono (Core.Ground.ground_receipt_exact f t)
  rintro g ⟨na, hg⟩
  have hh : ∀ p, premiseTri p = .yes ↔ p = .Held := by intro p; cases p <;> simp [premiseTri]
  have iff : g = .Grounded ↔ Calculus.citedPass
      (f.same_subject && f.same_definition && f.same_content) f.passed f.gate_met
      (premiseTri (Core.Pin.own t)) = .satisfied := by
    rw [hg, Calculus.ground_receipt_exact, hh]; simp [and_assoc]
  unfold Calculus.citedPass at iff ⊢
  generalize (f.same_subject && f.same_definition && f.same_content && f.gate_met &&
    (premiseTri (Core.Pin.own t)).admits) = about at iff ⊢
  generalize f.passed = passed at iff ⊢
  clear hg
  cases about <;> cases passed <;> cases g <;> simp_all [Calculus.stand, groundingOf]

end Writfold.Core.Conform
