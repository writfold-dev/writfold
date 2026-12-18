import Extracted.WritfoldCore.Receipt
import Writfold.Conform.WordsPin
import Calculus.Receipt

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Pin

/-- No requirement, a complete reading, or a required reading that failed. -/
def timeOf (required : Bool) (life : Option (verdict.Lifetime I64))
    (recorded now : Option I64) : pin.Pin :=
  if required then
    match life, recorded, now with
    | some l, some r, some n => timedOf l r n
    | _, _, _ => .Unreadable
  else .Held

abbrev own (t : receipt.ReceiptTime) := timeOf t.required t.life t.recorded t.now

/-- Total, with the same integer expiry rule as ordinary citations. -/
theorem time_pin_exact (req : Bool) (life : Option (verdict.Lifetime I64)) (r n : Option I64) :
    receipt.receipt_time req life r n ⦃ p => p = timeOf req life r n ⦄ := by
  unfold receipt.receipt_time
  cases req
  · simp [timeOf]
  cases life <;> cases r <;> cases n <;> simp [timeOf]
  exact timed_spec _ _ _

theorem no_age_identity (life : Option (verdict.Lifetime I64)) (r n : Option I64) :
    receipt.receipt_time false life r n ⦃ p => p = .Held ⦄ :=
  time_pin_exact false life r n

theorem time_missing_never_holds (life : Option (verdict.Lifetime I64)) (r n : Option I64)
    (h : life = none ∨ r = none ∨ n = none) :
    receipt.receipt_time true life r n ⦃ p => p = .Unreadable ⦄ := by
  apply WP.spec_mono (time_pin_exact true life r n)
  intro p hp
  cases life <;> cases r <;> cases n <;> simp_all [timeOf]

end Writfold.Core.Pin

namespace Writfold.Core.Conform

def secondsOf : verdict.Lifetime I64 → Option Int
  | .Token ttl | .Default ttl => some ttl.val
  | .Immutable | .Never => none

/-- A failed catalog read is distinct from an unbounded lifetime. -/
theorem receipt_time_implements (req : Bool) (life : Option (verdict.Lifetime I64)) (r n : Option I64) :
    receipt.receipt_time req life r n ⦃ p => premiseTri p =
      Calculus.receiptTime req (life.map secondsOf) (r.map (·.val)) (n.map (·.val)) ⦄ := by
  apply WP.spec_mono (Core.Pin.time_pin_exact req life r n)
  intro p hp; subst p
  cases req <;> cases life <;> cases r <;> cases n <;>
    simp [Core.Pin.timeOf, premiseTri, Calculus.receiptTime]
  rename_i l r n
  cases l <;> simp [secondsOf, Core.Pin.timedOf] <;> split_ifs <;> rfl

end Writfold.Core.Conform
