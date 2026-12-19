import Calculus.Retry
import Extracted.WritfoldCore.Native.Retry
import Writfold.Conform.Words

/-!
# Retrying a failed model request (#541)

`native::retry::admit` implements `Calculus.Retry.admit` for every attempt
count, failure and body state. Reading the status, the error body and the
`Retry-After` header, and sleeping, are the adapter's.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def retryFailureOf : native.retry.Failure → Calculus.Retry.Failure
  | .Connect => .connect
  | .Status code quota wait => .status code.val quota (wait.map (·.val))
  | .Other => .other

theorem retry_max_wait_value : native.retry.MAX_WAIT_S.val = Calculus.Retry.maxWait := by
  simp [native.retry.MAX_WAIT_S, Calculus.Retry.maxWait]

theorem retry_attempts_value : native.retry.ATTEMPTS.val = Calculus.Retry.attempts := by
  simp [native.retry.ATTEMPTS, Calculus.Retry.attempts]

@[step]
theorem retry_backoff_implements (made : Std.U8) :
    native.retry.backoff made ⦃ w => w.val = Calculus.Retry.backoff made.val ⦄ := by
  unfold native.retry.backoff Calculus.Retry.backoff
  split
  all_goals simp only [WP.spec_ok]
  · rfl
  · rfl
  · rfl
  · rfl
  · rfl
  · rename_i n0 n1 n2 n3 n4
    have h0 : made.val ≠ 0 := by intro h; exact n0 (UScalar.val_eq_imp_iff.mpr h)
    have h1 : made.val ≠ 1 := by intro h; exact n1 (UScalar.val_eq_imp_iff.mpr h)
    have h2 : made.val ≠ 2 := by intro h; exact n2 (UScalar.val_eq_imp_iff.mpr h)
    have h3 : made.val ≠ 3 := by intro h; exact n3 (UScalar.val_eq_imp_iff.mpr h)
    have h4 : made.val ≠ 4 := by intro h; exact n4 (UScalar.val_eq_imp_iff.mpr h)
    have h5 : min made.val 5 = 5 := by omega
    rw [h5]; rfl

/-- The statuses that say the provider did not start the work. -/
@[step]
theorem retry_safe_status_implements (code : Std.U16) (quota : Bool) :
    native.retry.safe_status code quota ⦃ b => b = Calculus.Retry.safeStatus code.val quota ⦄ := by
  unfold native.retry.safe_status Calculus.Retry.safeStatus
  split
  all_goals simp only [WP.spec_ok]
  · cases quota <;> decide
  · cases quota <;> decide
  · cases quota <;> decide
  · cases quota <;> decide
  · cases quota <;> decide
  · rename_i n0 n1 n2 n3 n4
    have h0 : code.val ≠ 429 := by intro h; exact n0 (UScalar.val_eq_imp_iff.mpr h)
    have h1 : code.val ≠ 500 := by intro h; exact n1 (UScalar.val_eq_imp_iff.mpr h)
    have h2 : code.val ≠ 502 := by intro h; exact n2 (UScalar.val_eq_imp_iff.mpr h)
    have h3 : code.val ≠ 503 := by intro h; exact n3 (UScalar.val_eq_imp_iff.mpr h)
    have h4 : code.val ≠ 504 := by intro h; exact n4 (UScalar.val_eq_imp_iff.mpr h)
    simp [h0, h1, h2, h3, h4]

theorem retry_admit_implements (made : Std.U8) (failure : native.retry.Failure)
    (body_started : Bool) :
    native.retry.admit made failure body_started ⦃ r =>
      r.map (·.val) = Calculus.Retry.admit made.val (retryFailureOf failure) body_started ⦄ := by
  unfold native.retry.admit Calculus.Retry.admit
  have hA : native.retry.ATTEMPTS.val = 3 := retry_attempts_value
  cases body_started
  · by_cases hge : 3 ≤ made.val
    · have h1 : native.retry.ATTEMPTS ≤ made := by scalar_tac
      simp [h1, Calculus.Retry.attempts, hge]
    · have h1 : ¬ native.retry.ATTEMPTS ≤ made := by scalar_tac
      simp only [Bool.false_eq_true, false_or, ge_iff_le, h1, ↓reduceIte,
        Calculus.Retry.attempts, hge]
      cases failure with
      | Connect =>
        simp only [retryFailureOf]
        step as ⟨i, hi⟩
        simp [hi]
      | Status code quota wait =>
        simp only [retryFailureOf]
        step as ⟨b, hb⟩
        rw [← hb]
        have hM := retry_max_wait_value
        cases b
        · simp
        · cases wait with
          | none =>
            simp only [Option.map_none, ite_true]
            step as ⟨i, hi⟩
            simp [hi]
          | some asked =>
            by_cases hlt : asked.val < Calculus.Retry.maxWait
            · have h2 : asked < native.retry.MAX_WAIT_S := by scalar_tac
              simp [h2]
              omega
            · have h2 : ¬ asked < native.retry.MAX_WAIT_S := by scalar_tac
              have h3 : Calculus.Retry.maxWait ≤ asked.val := by omega
              simp [h2, h3, hM]
      | Other => simp [retryFailureOf]
  · simp

end Writfold.Core.Conform
