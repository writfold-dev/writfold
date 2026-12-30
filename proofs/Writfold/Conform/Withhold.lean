import Calculus.Withhold
import Extracted.WritfoldCore.Native.Withhold

/-!
# Withholding refused text (#1598)

`native::withhold::{classify_status, take, retry, read_witness_valid}` implement
`Calculus.Withhold` for every status code, unit, acceptance state, withheld
count, retry flag, and read-withhold flag, and none fails. HTTP parsing, JSON
formatting, journal fsync IO, and ledger/view updates are the host's and are
tested.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def withholdStatusOf : native.withhold.HttpStatus → Calculus.Withhold.Status
  | .Refused => .refused
  | .Other => .other

def withholdUnitOf : native.withhold.Unit → Calculus.Withhold.Unit
  | .Result => .result
  | .Attachment => .attachment
  | .Note => .note
  | .Call => .call
  | .Prompt => .prompt

@[step]
theorem withhold_classify_status_implements (code : U16) :
    native.withhold.classify_status code ⦃ r =>
      withholdStatusOf r = Calculus.Withhold.classifyStatus code.val ⦄ := by
  unfold native.withhold.classify_status Calculus.Withhold.classifyStatus
  by_cases h400 : code = 400#u16
  · have hv : code.val = 400 := by scalar_tac
    simp [WP.spec_ok, withholdStatusOf, h400, hv]
  · have hv400 : code.val ≠ 400 := by scalar_tac
    by_cases h413 : code = 413#u16
    · simp [WP.spec_ok, withholdStatusOf, h413]
    · have hv413 : code.val ≠ 413 := by scalar_tac
      by_cases h422 : code = 422#u16
      · simp [WP.spec_ok, withholdStatusOf, h422]
      · have hv422 : code.val ≠ 422 := by scalar_tac
        simp [WP.spec_ok, withholdStatusOf, h400, h413, h422, hv400, hv413, hv422]

theorem withhold_take_implements (unit : native.withhold.Unit) (accepted : Bool)
    (status_code : U16) :
    native.withhold.take unit accepted status_code ⦃ b =>
      b = Calculus.Withhold.take (withholdUnitOf unit) accepted status_code.val ⦄ := by
  unfold native.withhold.take Calculus.Withhold.take
  cases accepted
  · simp only [Bool.false_eq_true, ↓reduceIte]
    step with withhold_classify_status_implements as ⟨s, hs⟩
    rw [← hs]
    cases s <;> cases unit <;> simp [WP.spec_ok, withholdStatusOf, withholdUnitOf]
  · simp [WP.spec_ok]

theorem withhold_retry_implements (status_code : U16) (withheld_count : Usize)
    (already_retried : Bool) :
    native.withhold.retry status_code withheld_count already_retried ⦃ b =>
      b = Calculus.Withhold.retry status_code.val withheld_count.val already_retried ⦄ := by
  unfold native.withhold.retry Calculus.Withhold.retry
  cases already_retried
  · simp only [Bool.false_eq_true, ↓reduceIte]
    by_cases hz : withheld_count = 0#usize
    · simp [WP.spec_ok, hz]
    · have hv : withheld_count.val ≠ 0 := by scalar_tac
      simp only [hz, hv, ↓reduceIte]
      step with withhold_classify_status_implements as ⟨s, hs⟩
      rw [← hs]
      cases s <;> simp [WP.spec_ok, withholdStatusOf]
  · simp [WP.spec_ok]

theorem withhold_read_witness_valid_implements (withheld : Bool) :
    native.withhold.read_witness_valid withheld ⦃ b =>
      b = Calculus.Withhold.readWitnessValid withheld ⦄ := by
  unfold native.withhold.read_witness_valid Calculus.Withhold.readWitnessValid
  cases withheld <;> simp [WP.spec_ok]

end Writfold.Core.Conform
