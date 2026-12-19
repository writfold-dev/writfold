/-!
# Retrying a failed model request (#541)

A request is sent again only when nothing of a response arrived, fewer than
three attempts were made, and the failure is one where the provider provably
did not start the work. The wait is the provider's `Retry-After` capped at
30 seconds, else a fixed doubling.
-/
namespace Calculus.Retry

/-- Requests made at most, the first included. -/
def attempts : Nat := 3

/-- The longest wait the provider can ask for, in seconds. -/
def maxWait : Nat := 30

inductive Failure where
  | connect
  | status (code : Nat) (quota : Bool) (wait : Option Nat)
  | other
  deriving DecidableEq

/-- A status that says the provider did not start the work. -/
def safeStatus (code : Nat) (quota : Bool) : Bool :=
  (code == 429 && !quota) || code == 500 || code == 502 || code == 503 || code == 504

/-- The fixed doubling after `made` attempts, in seconds. -/
def backoff (made : Nat) : Nat := 2 ^ (min made 5)

/-- Seconds to wait before attempt `made + 1`, or `none` for final. -/
def admit (made : Nat) (f : Failure) (bodyStarted : Bool) : Option Nat :=
  if bodyStarted = true ∨ attempts ≤ made then none
  else match f with
    | .connect => some (backoff made)
    | .status code quota wait =>
        if safeStatus code quota then some (match wait with
          | none => backoff made
          | some asked => min asked maxWait)
        else none
    | .other => none

/-- A byte of a response body ends retrying, whatever the failure. -/
theorem no_retry_after_body (made : Nat) (f : Failure) : admit made f true = none := by
  simp [admit]

/-- Three attempts at most: a fourth is never admitted. -/
theorem attempts_bounded (made : Nat) (f : Failure) (b : Bool) (w : Nat)
    (h : admit made f b = some w) : made < attempts := by
  unfold admit at h; split at h
  · cases h
  · omega

/-- The statuses that say the work did not start are exactly the five named,
a 429 only when it is not an exhausted quota. -/
theorem safe_status_exact (code : Nat) (quota : Bool) :
    safeStatus code quota = true ↔
      (code = 429 ∧ quota = false) ∨ code = 500 ∨ code = 502 ∨ code = 503 ∨ code = 504 := by
  simp only [safeStatus, Bool.or_eq_true, Bool.and_eq_true, beq_iff_eq, Bool.not_eq_true', or_assoc]

/-- The fixed doubling never exceeds 32 seconds, whatever the count. -/
theorem backoff_bounded (made : Nat) : backoff made ≤ 32 := by
  unfold backoff
  calc 2 ^ min made 5 ≤ 2 ^ 5 := Nat.pow_le_pow_right (by omega) (Nat.min_le_right _ _)
    _ = 32 := by decide

/-- An exhausted quota is final, even as a 429. -/
theorem quota_is_final (made : Nat) (wait : Option Nat) (b : Bool) :
    admit made (.status 429 true wait) b = none := by
  unfold admit; split <;> simp [safeStatus]

/-- Only the five named statuses are retried. -/
theorem unsafe_status_final (made code : Nat) (quota : Bool) (wait : Option Nat) (b : Bool)
    (w : Nat) (h : admit made (.status code quota wait) b = some w) :
    code = 429 ∨ code = 500 ∨ code = 502 ∨ code = 503 ∨ code = 504 := by
  unfold admit at h; split at h
  · cases h
  · by_cases hs : safeStatus code quota = true
    · simp only [safeStatus, Bool.or_eq_true, Bool.and_eq_true, beq_iff_eq] at hs
      omega
    · simp [hs] at h

/-- A failure that may have reached the provider is never retried. -/
theorem other_is_final (made : Nat) (b : Bool) : admit made .other b = none := by
  unfold admit; split <;> rfl

/-- The only failures retried are a connect failure or a status that
says the work did not start. -/
theorem retry_only_before_the_response (made : Nat) (f : Failure) (b : Bool) (w : Nat)
    (h : admit made f b = some w) :
    b = false ∧ made < attempts ∧
      (f = .connect ∨ ∃ code quota wait, f = .status code quota wait ∧
        safeStatus code quota = true) := by
  refine ⟨?_, attempts_bounded made f b w h, ?_⟩
  · cases b
    · rfl
    · simp [no_retry_after_body] at h
  · unfold admit at h; split at h
    · cases h
    · cases f with
      | connect => exact Or.inl rfl
      | status code quota wait =>
        right; refine ⟨code, quota, wait, rfl, ?_⟩
        by_cases hs : safeStatus code quota = true
        · exact hs
        · simp [hs] at h
      | other => simp at h

/-- A wait never exceeds the cap: the fixed doubling is 1, 2 or 4 seconds
within three attempts. -/
theorem wait_bounded (made : Nat) (f : Failure) (b : Bool) (w : Nat)
    (h : admit made f b = some w) : w ≤ maxWait := by
  have hmade := attempts_bounded made f b w h
  have hm : backoff made ≤ maxWait := by
    have : made = 0 ∨ made = 1 ∨ made = 2 := by simp [attempts] at hmade; omega
    rcases this with rfl | rfl | rfl <;> decide
  unfold admit at h; split at h
  · cases h
  · cases f with
    | connect => simp at h; omega
    | other => simp at h
    | status code quota wait =>
      simp only at h; split at h
      · cases wait with
        | none => simp at h; omega
        | some asked => simp at h; omega
      · cases h

/-- When the provider names a wait, it is honoured up to the cap. -/
theorem honours_retry_after (made code : Nat) (quota : Bool) (asked : Nat)
    (hm : made < attempts) (hs : safeStatus code quota = true) :
    admit made (.status code quota (some asked)) false = some (min asked maxWait) := by
  simp [admit, hs, Nat.not_le.mpr hm]

end Calculus.Retry
