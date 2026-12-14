import Calculus.Word
/-!
# Adjacent recorded loop exits (#111)

An observation is already bound to a mechanical receipt. Empty bytes are
missing, not the encoding of an empty inventory. No field measures progress.
-/
namespace Calculus

/-- Equality of one observed dimension, where it can be told. -/
inductive Delta where
  | same | changed | unknown
  deriving DecidableEq

variable {α : Type} [DecidableEq α]

/-- Compare nonempty identities, never two absences. -/
def exitDelta (a b : List α) : Delta :=
  if a = [] then .unknown
  else if b = [] then .unknown
  else if a = b then .same else .changed

/-- Both identities must be present for either claim of equality or difference. -/
theorem exit_delta_exact (a b : List α) :
    exitDelta a b = (if a ≠ [] ∧ b ≠ [] then if a = b then .same else .changed
                     else .unknown) := by
  cases a <;> cases b <;> simp [exitDelta]

/-- Only results under one known definition speak the same language. -/
def exitOutcome (binding : Delta) (a b : Tri) : Delta :=
  if binding ≠ .same then .unknown
  else if a = .unknown ∨ b = .unknown then .unknown
  else if a = b then .same else .changed

/-- Only two known answers under the same checker can agree or disagree. -/
theorem exit_outcome_exact (d : Delta) (a b : Tri) :
    exitOutcome d a b = match d, a, b with
      | .same, .yes, .yes | .same, .no, .no => .same
      | .same, .yes, .no | .same, .no, .yes => .changed
      | _, _, _ => .unknown := by
  cases d <;> cases a <;> cases b <;> decide

/-- A body round and the exit evidence it began on. -/
structure ExitObservation (α : Type) where
  round : Nat
  context : List α
  receipt : List α
  subject : List α
  inputs : List α
  definition : List α
  outcome : Tri

/-- Receipt reuse is separate from every semantic dimension. -/
structure ExitComparison where
  reused : Bool
  subject : Delta
  inputs : Delta
  definition : Delta
  outcome : Delta

/-- Compare the supplied boundaries only; never search back over a gap. -/
def compareExits : Option (ExitObservation α) → Option (ExitObservation α) → Option ExitComparison
  | some p, some c =>
    if 2 ≤ p.round ∧ c.round = p.round + 1 ∧
        p.context ≠ [] ∧ p.context = c.context ∧ p.receipt ≠ [] ∧ c.receipt ≠ [] then
      let d := exitDelta p.definition c.definition
      some ⟨decide (p.receipt = c.receipt), exitDelta p.subject c.subject,
        exitDelta p.inputs c.inputs, d, exitOutcome d p.outcome c.outcome⟩
    else none
  | _, _ => none

/-- A pair requires two consecutive snapshots after the first body, in one
known context, each naming evidence. -/
theorem exit_pair_exact (prior current : Option (ExitObservation α)) :
    (compareExits prior current).isSome = true ↔
      ∃ p c, prior = some p ∧ current = some c ∧ 2 ≤ p.round ∧ c.round = p.round + 1 ∧
        p.context ≠ [] ∧ p.context = c.context ∧ p.receipt ≠ [] ∧ c.receipt ≠ [] := by
  cases prior <;> cases current <;> simp [compareExits]

/-- Receipt identity is visible but cannot substitute for any compared field. -/
theorem exit_fields_exact (p c : ExitObservation α) (r : ExitComparison)
    (h : compareExits (some p) (some c) = some r) :
    (r.reused = true ↔ p.receipt = c.receipt) ∧ r.subject = exitDelta p.subject c.subject ∧
    r.inputs = exitDelta p.inputs c.inputs ∧ r.definition = exitDelta p.definition c.definition ∧
    r.outcome = exitOutcome r.definition p.outcome c.outcome := by
  simp only [compareExits] at h
  split at h
  · cases h; simp
  · contradiction

end Calculus
