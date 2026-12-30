import Calculus.Word
/-!
# Sealed gates, local caught-share weak-gate floor, retry disclosure, and held-out visibility (#1889)

Pure specification for sealed gates (RFC `2026-12-27-followed-flows`, #1889):

- **Sealed check integrity (`sealVerdict`, `sealedPass`):**
  - Any modification or count mismatch of a sealed check voids the seal (`seal_intact_iff`,
    `seal_voided_on_edit`).
  - A voided seal never lets a passing outcome through (`voided_seal_never_passes`), while
    preserving failures (`voided_seal_keeps_fail`).
- **Local caught-share weak-gate floor (`catchFloor`):**
  - Caught share strictly below 25% (`4 * caught < planted`) flags `weakFloor` (`catch_floor_weak_iff`).
  - Zero planted mistakes or invalid `caught > planted` is `unmeasured` (`catch_floor_unmeasured_iff`).
- **Retry disclosure (`retryNote`):**
  - Every pass after prior failed attempts discloses the exact failure count (`retry_discloses_prior_failures`).
- **Held-out check visibility (`showDetails`):**
  - Held-out check bodies/details are hidden from non-operators (`held_out_hides_from_agent`).
-/
namespace Calculus.SealedGate

open Calculus

/-- Integrity verdict for sealed check files. -/
inductive SealVerdict where
  | intact | voided | unsealed
  deriving DecidableEq

/-- Honest weak-gate floor classification of local caught share. -/
inductive CatchFloor where
  | unmeasured | weakFloor | aboveFloor
  deriving DecidableEq

/-- Retry-count disclosure beside a gate verdict. -/
inductive RetryNote where
  | clean
  | afterFailures (n : Nat)
  | notPassed
  deriving DecidableEq

/-- Verify all `sealedCount` sealed checks remained intact. -/
def sealVerdict (sealedCount : Nat) (intact : List Bool) : SealVerdict :=
  if sealedCount = 0 then .unsealed
  else if intact.length ≠ sealedCount then .voided
  else if intact.all id then .intact
  else .voided

/-- Sealed checks are intact iff at least one check was sealed, the count matches, and every check is intact. -/
theorem seal_intact_iff (sealedCount : Nat) (intact : List Bool) :
    sealVerdict sealedCount intact = .intact ↔
      sealedCount ≠ 0 ∧ intact.length = sealedCount ∧ ∀ b ∈ intact, b = true := by
  unfold sealVerdict
  by_cases h0 : sealedCount = 0
  · simp [h0]
  · by_cases hlen : intact.length = sealedCount
    · simp only [h0, ite_false, hlen, ne_eq, not_true_eq_false]
      cases hall : intact.all id with
      | true =>
        simp only [ite_true, true_iff, not_false_eq_true, true_and]
        intro b hb
        have := (List.all_eq_true.mp hall) b hb
        simpa using this
      | false =>
        simp only [Bool.false_eq_true, ite_false, reduceCtorEq, false_iff, not_and]
        intro _ _ hmem
        have : intact.all id = true := List.all_eq_true.mpr (fun b hb => by simpa using hmem b hb)
        rw [this] at hall
        contradiction
    · simp [h0, hlen]

/-- Any modification of a sealed check voids the seal. -/
theorem seal_voided_on_edit (sealedCount : Nat) (intact : List Bool) (h0 : sealedCount ≠ 0)
    (hfalse : false ∈ intact) :
    sealVerdict sealedCount intact = .voided := by
  unfold sealVerdict
  simp only [h0, ite_false]
  by_cases hlen : intact.length = sealedCount
  · simp only [hlen, ne_eq, not_true_eq_false, ite_false]
    have hall : intact.all id = false := by
      cases h : intact.all id with
      | false => rfl
      | true =>
        have := (List.all_eq_true.mp h) false hfalse
        simp at this
    simp [hall]
  · simp [hlen]

/-- Apply seal integrity to an outcome: a voided seal turns `yes` (pass) into `unknown`. -/
def sealedPass (outcome : Tri) (sv : SealVerdict) : Tri :=
  match sv with
  | .voided =>
    match outcome with
    | .yes => .unknown
    | .no => .no
    | .unknown => .unknown
  | .intact | .unsealed => outcome

/-- A voided seal never lets a passing outcome through. -/
theorem voided_seal_never_passes (outcome : Tri) :
    sealedPass outcome .voided ≠ .yes := by
  cases outcome <;> simp [sealedPass]

/-- A voided seal never softens a failing check. -/
theorem voided_seal_keeps_fail :
    sealedPass .no .voided = .no := rfl

/-- Classify local caught share against the 25% weak-gate floor (`4 * caught < planted`). -/
def catchFloor (caught planted : Nat) : CatchFloor :=
  if planted = 0 ∨ caught > planted then .unmeasured
  else if 4 * caught < planted then .weakFloor
  else .aboveFloor

/-- Zero planted mistakes or `caught > planted` is unmeasured. -/
theorem catch_floor_unmeasured_iff (caught planted : Nat) :
    catchFloor caught planted = .unmeasured ↔ planted = 0 ∨ caught > planted := by
  unfold catchFloor
  by_cases h1 : planted = 0 ∨ caught > planted
  · simp [h1]
  · by_cases h2 : 4 * caught < planted
    · simp [h1, h2]
    · simp [h1, h2]

/-- A valid measurement is flagged `weakFloor` iff caught share is strictly below 25%. -/
theorem catch_floor_weak_iff (caught planted : Nat) (hp : planted > 0) (hle : caught ≤ planted) :
    catchFloor caught planted = .weakFloor ↔ 4 * caught < planted := by
  have hnot : ¬ (planted = 0 ∨ caught > planted) := by omega
  unfold catchFloor
  simp [hnot]

/-- Disclose prior failed attempts beside a passing gate. -/
def retryNote (passed : Bool) (priorFailures : Nat) : RetryNote :=
  if !passed then .notPassed
  else if priorFailures = 0 then .clean
  else .afterFailures priorFailures

/-- Passing after `n > 0` prior failed attempts discloses the exact failure count. -/
theorem retry_discloses_prior_failures (n : Nat) (hn : n > 0) :
    retryNote true n = .afterFailures n := by
  have hne : n ≠ 0 := by omega
  simp [retryNote, hne]

/-- Held-out checks reveal body/details only to the operator. -/
def showDetails (heldOut isOperator : Bool) : Bool :=
  !heldOut || isOperator

/-- A held-out check never exposes details to a non-operator agent. -/
theorem held_out_hides_from_agent :
    showDetails true false = false := rfl

end Calculus.SealedGate
