import Extracted.WritfoldCore.Plan.Part
import Writfold.Plan
import Writfold.Policy

/-! # Plan parts (`writfold_core::plan::part`, #1812)

Functional specifications for `plan::part::{whole, admits_work, summary_over}`.
-/

namespace Writfold.Core.PlanPart

open Aeneas Aeneas.Std Result
open writfold_core

/-- `whole` returns `Whole.Whole` iff every covered splice is present (`true`). -/
theorem whole_spec (covered : Slice Bool) :
    plan.part.whole covered ⦃ r =>
      (r = .Whole ↔ ∀ b ∈ covered.val, b = true) ∧
      (r = .Part ↔ ∃ b ∈ covered.val, b = false) ⦄ := by
  unfold plan.part.whole
  apply WP.spec_bind (Writfold.Core.Plan.first_owed_spec covered)
  intro o ho
  cases o with
  | none =>
    simp only [Option.map_none] at ho
    have hall := (Writfold.Core.Plan.firstOwed_none_iff covered.val).mp ho.symm
    change ok plan.part.Whole.Whole ⦃ _ ⦄
    rw [WP.spec_ok]
    refine ⟨⟨fun _ => hall, fun _ => rfl⟩, ⟨(fun h => by cases h), ?_⟩⟩
    rintro ⟨b, hb, hbf⟩
    have := hall b hb
    rw [hbf] at this
    cases this
  | some idx =>
    simp only [Option.map_some] at ho
    have hne : Writfold.Core.Plan.firstOwed covered.val ≠ none := by
      rw [← ho]; simp
    have hnotall : ¬ ∀ b ∈ covered.val, b = true := by
      intro hall
      exact hne ((Writfold.Core.Plan.firstOwed_none_iff covered.val).mpr hall)
    have hex : ∃ b ∈ covered.val, b = false := by
      by_contra hno
      apply hnotall
      intro b hb
      cases hb' : b
      · exfalso; exact hno ⟨false, hb' ▸ hb, rfl⟩
      · rfl
    change ok plan.part.Whole.Part ⦃ _ ⦄
    rw [WP.spec_ok]
    exact ⟨⟨(fun h => by cases h), fun hall => absurd hall hnotall⟩, ⟨fun _ => hex, fun _ => rfl⟩⟩

/-- `admits_work` returns `true` iff the plan is `Whole`. -/
theorem admits_work_spec (w : plan.part.Whole) :
    plan.part.admits_work w ⦃ b => b = true ↔ w = .Whole ⦄ := by
  cases w <;> simp [plan.part.admits_work, WP.spec_ok]

/-- `summary_over` agrees with `policy.summary` on a whole plan and returns
`ClosedIncomplete` or `Incomplete` (never complete) on a part. -/
theorem summary_over_spec (w : plan.part.Whole) (cs : Slice policy.Close) (f : policy.Facts) :
    plan.part.summary_over w cs f ⦃ r =>
      match w with
      | .Whole => Writfold.Core.Policy.SummarySpec cs.val f r
      | .Part => r = if f.run_closed then .ClosedIncomplete else .Incomplete ⦄ := by
  cases w with
  | Whole =>
    simpa [plan.part.summary_over] using Writfold.Core.Policy.summary_spec cs f
  | Part =>
    cases hc : f.run_closed <;> simp [plan.part.summary_over, hc, WP.spec_ok]

end Writfold.Core.PlanPart
