import Calculus.Exits
/-!
# Reconstructing a recorded round (#429, #111)

Use all sibling positions to validate the history. Body ranks alone select the
observation. A comparison can be complete without saying anything about progress.
-/
namespace Calculus

/-- Check the ordinal before selecting on the running body count. -/
def exitSlot (ordinal position : Nat) (body : Bool) (rank wanted : Nat) : Option Bool :=
  if ordinal = 0 ∨ ordinal ≠ position then none
  else some (body && rank == wanted)

/-- Even a non-body must occupy its own positive slot. Only a matching body
rank can be selected, regardless of intervening non-body siblings. -/
theorem exit_slot_exact (o p : Nat) (body : Bool) (r n : Nat) :
    (exitSlot o p body r n = none ↔ o = 0 ∨ o ≠ p) ∧
    (exitSlot o p body r n = some true ↔ o ≠ 0 ∧ o = p ∧ body = true ∧ r = n) := by
  by_cases h : o = 0 <;> simp [exitSlot, h]

/-- Counts over a whole folded history, including the static first use. -/
structure ExitHistory where
  invalid : Nat
  disorder : Nat
  conflictingCloses : Nat
  badSlots : Nat
  loops : Nat
  gates : Nat
  bodies : Nat
  maximum : Nat
  again : Bool

/-- Require an unambiguous history, not a permission to run a new round. -/
def exitHistory (h : ExitHistory) : Bool :=
  h.invalid == 0 && h.disorder == 0 && h.conflictingCloses == 0 && h.badSlots == 0 &&
  h.loops == 1 && h.gates == 1 && h.bodies ≤ h.maximum && h.again

/-- The bound is inclusive for a reading. An ambiguous close, missing slot,
non-unique declaration or unintended repeat cannot supply the reading. -/
theorem exit_history_exact (h : ExitHistory) : exitHistory h = true ↔
    h.invalid = 0 ∧ h.disorder = 0 ∧ h.conflictingCloses = 0 ∧ h.badSlots = 0 ∧
    h.loops = 1 ∧ h.gates = 1 ∧ h.bodies ≤ h.maximum ∧ h.again = true := by
  simp [exitHistory, and_assoc]

/-- An unavailable pair or a missing dimension leaves a gap. -/
def exitPartial : Option ExitComparison → Bool
  | none => true
  | some c => c.subject == .unknown || c.inputs == .unknown ||
              c.definition == .unknown || c.outcome == .unknown

/-- Completeness requires every dimension, not a particular result or reuse. -/
theorem exit_partial_exact (r : Option ExitComparison) : exitPartial r = false ↔
    ∃ c, r = some c ∧ c.subject ≠ .unknown ∧ c.inputs ≠ .unknown ∧
      c.definition ≠ .unknown ∧ c.outcome ≠ .unknown := by
  cases r <;> simp [exitPartial, and_assoc]

end Calculus
