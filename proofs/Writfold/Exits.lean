import Extracted.WritfoldCore.Exits
import Writfold.Bytes
/-!
# Comparison of adjacent recorded loop exits (#111)

Total correctness on supplied observations. The byte comparisons do not
validate a history, authenticate a receipt or attribute it to a body.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Exits

def field (a b : List U8) : exits.Delta :=
  if a = [] then .Unknown
  else if b = [] then .Unknown
  else if a = b then .Same else .Changed

theorem delta_spec (a b : Slice U8) :
    exits.delta a b ⦃ d => d = field a.val b.val ⦄ := by
  unfold exits.delta
  step with core.slice.Slice.is_empty_spec as ⟨e, he⟩
  split
  · have : a.val = [] := by simp_all [Slice.length]
    simp [field, this]
  · rename_i ha
    have hna : a.val ≠ [] := by
      intro h; apply ha; rw [he]; simp [Slice.length, h]
    step with core.slice.Slice.is_empty_spec as ⟨f, hf⟩
    split
    · have : b.val = [] := by simp_all [Slice.length]
      simp [field, hna, this]
    · rename_i hb
      have hnb : b.val ≠ [] := by
        intro h; apply hb; rw [hf]; simp [Slice.length, h]
      step with same_spec as ⟨s, hs⟩
      simp [field, hna, hnb, hs]
      split <;> simp

theorem delta_total (a b : Slice U8) : exits.delta a b ⦃ _ => True ⦄ :=
  WP.spec_mono (delta_spec a b) (fun _ _ => trivial)

def resultOf : exits.Delta → gate.Outcome → gate.Outcome → exits.Delta
  | .Same, .Pass, .Pass | .Same, .Fail, .Fail => .Same
  | .Same, .Fail, .Pass | .Same, .Pass, .Fail => .Changed
  | _, _, _ => .Unknown

theorem outcome_delta_spec (d : exits.Delta) (a b : gate.Outcome) :
    exits.outcome_delta d a b ⦃ r => r = resultOf d a b ⦄ := by
  cases d <;> cases a <;> cases b <;> simp [exits.outcome_delta, resultOf]

theorem outcome_delta_total (d : exits.Delta) (a b : gate.Outcome) :
    exits.outcome_delta d a b ⦃ _ => True ⦄ :=
  WP.spec_mono (outcome_delta_spec d a b) (fun _ _ => trivial)

/-- Require actual consecutive round numbers, not adjacent readable files. -/
def compared : Option exits.Observation → Option exits.Observation → Option exits.Comparison
  | some p, some c =>
    if 2 ≤ p.round.val ∧ c.round.val = p.round.val + 1 ∧
        p.context.val ≠ [] ∧ p.context.val = c.context.val ∧
        p.receipt.val ≠ [] ∧ c.receipt.val ≠ [] then
      let d := field p.definition.val c.definition.val
      some ⟨decide (p.receipt.val = c.receipt.val), field p.subject.val c.subject.val,
        field p.inputs.val c.inputs.val, d, resultOf d p.outcome c.outcome⟩
    else none
  | _, _ => none

/-- Expose the domain of each answer for the two identity checks. -/
theorem field_cases (a b : List U8) (d : exits.Delta) :
    d = field a b → match d with
    | .Same => a ≠ [] ∧ b ≠ [] ∧ a = b
    | .Changed => a ≠ [] ∧ b ≠ [] ∧ a ≠ b
    | .Unknown => a = [] ∨ b = [] := by
  intro h
  subst d
  unfold field
  split_ifs <;> simp_all

theorem compare_spec (prior current : Option exits.Observation) :
    exits.compare prior current ⦃ r => r = compared prior current ⦄ := by
  unfold exits.compare
  cases prior with
  | none => simp [compared]
  | some p =>
    cases current with
    | none => simp [compared]
    | some c =>
      dsimp only
      split
      · have h : ¬(2 ≤ p.round.val ∧ c.round.val = p.round.val + 1) := by scalar_tac
        simp [compared, ← and_assoc, h]
      step as ⟨i, hi⟩
      split
      · have h : c.round.val ≠ p.round.val + 1 := by scalar_tac
        simp [compared, h]
      have hp : 2 ≤ p.round.val := by scalar_tac
      have hc : c.round.val = p.round.val + 1 := by scalar_tac
      step with delta_spec as ⟨k, hk⟩
      have hctx := field_cases _ _ _ hk
      simp only [alloc.vec.Vec.deref, Slice.from_val] at hctx
      cases k with
      | Unknown => rcases hctx with h | h <;> simp [compared, h]; tauto
      | Changed => simp [compared, hctx.2.2]
      | Same =>
        simp only [bind_ok, ↓reduceIte]
        step with delta_spec as ⟨r, hr⟩
        have href := field_cases _ _ _ hr
        simp only [alloc.vec.Vec.deref, Slice.from_val] at href
        cases r
        case Unknown => rcases href with h | h <;> simp [compared, h]
        all_goals
          step with delta_spec as ⟨d, hd⟩
          step with delta_spec as ⟨s, hs⟩
          step with delta_spec as ⟨a, ha⟩
          step with outcome_delta_spec as ⟨o, ho⟩
          simp [compared, hp, hc, hctx.2.1, hctx.2.2, href.1, href.2.1, href.2.2,
            hs, ha, hd, ho, alloc.vec.Vec.deref, Slice.from_val]

theorem compare_total (p c : Option exits.Observation) :
    exits.compare p c ⦃ _ => True ⦄ :=
  WP.spec_mono (compare_spec p c) (fun _ _ => trivial)

end Writfold.Core.Exits
