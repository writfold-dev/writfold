import Calculus.PlanPart
import Writfold.PlanPart

/-! # Conformance of `writfold_core::plan::part` to `Calculus.PlanPart` (#1812) -/

namespace Writfold.Core.Conform

open Aeneas Aeneas.Std Result
open writfold_core

/-- Abstraction from `plan.part.Whole` to `Calculus.PlanPart.Whole`. -/
def planWholeOf : plan.part.Whole → Calculus.PlanPart.Whole
  | .Whole => .whole
  | .Part => .part

theorem planWholeOf_onto (w : Calculus.PlanPart.Whole) :
    ∃ r : plan.part.Whole, planWholeOf r = w := by
  cases w with
  | whole => exact ⟨.Whole, rfl⟩
  | part => exact ⟨.Part, rfl⟩

/-- Abstraction from `policy.Summary` to `Calculus.PlanPart.Outcome`. -/
def planOutcomeOf : policy.Summary → Calculus.PlanPart.Outcome
  | .NoPlan => .noPlan
  | .Incomplete => .incomplete
  | .ClosedIncomplete => .closedIncomplete
  | .PolicyMoved => .policyMoved
  | .CompleteStale => .completeStale
  | .CompleteWithExceptions => .completeWithExceptions
  | .Complete => .complete

/-- Pure model of `policy.summary` in `Calculus.PlanPart.Outcome`. -/
def summaryOutcome (cs : List policy.Close) (f : policy.Facts) : Calculus.PlanPart.Outcome :=
  if cs.isEmpty then .noPlan
  else if (∃ c ∈ cs, c = .Open) ∨ f.required_present = false then
    if f.run_closed then .closedIncomplete else .incomplete
  else if f.pin = .Moved then .policyMoved
  else if f.stale = true then .completeStale
  else if f.repinned = true ∨ ∃ c ∈ cs, c ≠ .Passed then .completeWithExceptions
  else .complete

private theorem summarySpec_outcome (cs : List policy.Close) (f : policy.Facts) (r : policy.Summary)
    (h : Writfold.Core.Policy.SummarySpec cs f r) :
    planOutcomeOf r = summaryOutcome cs f := by
  unfold Writfold.Core.Policy.SummarySpec at h
  unfold summaryOutcome
  by_cases h1 : cs = []
  · simp [h1] at h ⊢; rw [h]; rfl
  · have he : cs.isEmpty = false := by cases cs with | nil => exact absurd rfl h1 | cons _ _ => rfl
    simp only [h1, ↓reduceIte] at h
    simp only [he, Bool.false_eq_true, ↓reduceIte]
    split_ifs at h ⊢
    all_goals try (subst h; rfl)

/-- `plan::part::whole` implements `Calculus.PlanPart.whole`. -/
theorem plan_part_whole_implements (covered : Slice Bool) :
    plan.part.whole covered ⦃ r => planWholeOf r = Calculus.PlanPart.whole covered.val ⦄ := by
  apply WP.spec_mono (Writfold.Core.PlanPart.whole_spec covered)
  intro r ⟨hw, hp⟩
  cases r with
  | Whole =>
    have hall := hw.mp rfl
    have hc := Calculus.PlanPart.all_present_is_whole covered.val hall
    simp [planWholeOf, hc]
  | Part =>
    have hex := hp.mp rfl
    have hc := Calculus.PlanPart.missing_makes_part covered.val hex
    simp [planWholeOf, hc]

/-- `plan::part::admits_work` implements `Calculus.PlanPart.admitsWork`. -/
theorem plan_part_admits_work_implements (w : plan.part.Whole) :
    plan.part.admits_work w ⦃ b => b = Calculus.PlanPart.admitsWork (planWholeOf w) ⦄ := by
  cases w <;> simp [plan.part.admits_work, planWholeOf, Calculus.PlanPart.admitsWork, WP.spec_ok]

/-- `plan::part::summary_over` implements `Calculus.PlanPart.summaryOver`. -/
theorem plan_part_summary_over_implements (w : plan.part.Whole)
    (cs : Slice policy.Close) (f : policy.Facts) :
    plan.part.summary_over w cs f ⦃ r =>
      planOutcomeOf r =
        Calculus.PlanPart.summaryOver (planWholeOf w) (summaryOutcome cs.val f) f.run_closed ⦄ := by
  apply WP.spec_mono (Writfold.Core.PlanPart.summary_over_spec w cs f)
  intro r hr
  cases w with
  | Whole =>
    simpa [planWholeOf, Calculus.PlanPart.summaryOver] using summarySpec_outcome cs.val f r hr
  | Part =>
    cases hc : f.run_closed <;> simp [hc] at hr <;> subst hr <;>
      simp [planWholeOf, planOutcomeOf, Calculus.PlanPart.summaryOver]

end Writfold.Core.Conform
