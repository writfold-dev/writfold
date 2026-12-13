import Extracted.WritfoldCore.Planfresh

/-!
# The plan's standing at a guard (#377)

Theorems over the Aeneas translation of `writfold_core::planfresh`
(`docs/rfcs/2026-12-05-plan-fresh.md`): `plan.fresh`, law U over the run's
done steps of the newest round.

- `plan_fact_spec`: the table (`planOf`); `plan_fact_total`.
- `stale_step_never_fresh`: a stale done step is never met, whatever
  else did not read.
- `unread_plan_never_fresh`: a plan that was not read, or a done step
  whose records did not read with nothing stale, is never met and never
  unmet on its own.
- `fresh_iff`: met exactly when the plan was read, nothing is stale
  and nothing is unread.

Each named theorem unfolds `plan_fact`, so a mutant of it breaks the
theorem itself (`proofs/mutants.py`).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.PlanFresh

/-- `plan.fresh` as a table: unknown unless the plan was read; then a
stale step is unmet, a step that did not read unknown, else met. -/
def planOf (r : guard.require.Looked) (stale unread : Nat) : guard.Fact :=
  match r with
  | .Read => if 0 < stale then .Unmet else if 0 < unread then .Unknown else .Met
  | .No => .Unknown
  | .Failed => .Unknown

theorem plan_fact_spec (r : guard.require.Looked) (stale unread : Usize) :
    planfresh.plan_fact r stale unread ⦃ f => f = planOf r stale.val unread.val ⦄ := by
  unfold planfresh.plan_fact
  cases r
  · simp [planOf]
  · simp [planOf]
  · by_cases hs : 0 < stale.val
    · have h1 : stale > 0#usize := by scalar_tac
      simp [planOf, h1, hs]
    · have h1 : ¬ stale > 0#usize := by scalar_tac
      by_cases hu : 0 < unread.val
      · have h2 : unread > 0#usize := by scalar_tac
        simp [planOf, h1, h2, hs, hu]
      · have h2 : ¬ unread > 0#usize := by scalar_tac
        simp [planOf, h1, h2, hs, hu]

theorem plan_fact_total (r : guard.require.Looked) (stale unread : Usize) :
    planfresh.plan_fact r stale unread ⦃ _ => True ⦄ :=
  WP.spec_mono (plan_fact_spec r stale unread) (fun _ _ => trivial)

/-- A stale done step is never fresh, whatever else did not read. -/
theorem stale_step_never_fresh (r : guard.require.Looked) (stale unread : Usize)
    (h : 0 < stale.val) :
    planfresh.plan_fact r stale unread ⦃ f => f ≠ .Met ⦄ := by
  unfold planfresh.plan_fact
  cases r
  · simp
  · simp
  · have h1 : stale > 0#usize := by scalar_tac
    simp [h1]

/-- A plan that was not read, or a done step whose records did not read
with nothing stale, is never met and never unmet: a doubt. -/
theorem unread_plan_never_fresh (r : guard.require.Looked) (stale unread : Usize)
    (h : r ≠ .Read ∨ (stale.val = 0 ∧ 0 < unread.val)) :
    planfresh.plan_fact r stale unread ⦃ f => f = .Unknown ⦄ := by
  unfold planfresh.plan_fact
  cases r
  · simp
  · simp
  · rcases h with h | ⟨hs, hu⟩
    · exact absurd rfl h
    · have h1 : ¬ stale > 0#usize := by scalar_tac
      have h2 : unread > 0#usize := by scalar_tac
      simp [h1, h2]

/-- Met exactly when the plan was read, no done step is stale and every
done step's records read. -/
theorem fresh_iff (r : guard.require.Looked) (stale unread : Usize) :
    planfresh.plan_fact r stale unread ⦃ f => f = .Met ↔
      r = .Read ∧ stale.val = 0 ∧ unread.val = 0 ⦄ := by
  unfold planfresh.plan_fact
  cases r
  · simp
  · simp
  · by_cases hs : 0 < stale.val
    · have h1 : stale > 0#usize := by scalar_tac
      simp [h1]
      omega
    · have h1 : ¬ stale > 0#usize := by scalar_tac
      by_cases hu : 0 < unread.val
      · have h2 : unread > 0#usize := by scalar_tac
        simp [h1, h2]
        omega
      · have h2 : ¬ unread > 0#usize := by scalar_tac
        simp [h1, h2]
        omega

end Writfold.Core.PlanFresh
