import Writfold.PlanFresh
import Writfold.Conform.Words
import Calculus.PlanFresh

/-!
# The plan's standing at a guard, linked (#377)

`planfresh.plan_fact` is `Calculus.planFresh`: law U over the run's done
steps of the newest round, the empty universe allowed (`Calculus.universal
true` over `Calculus.doneSteps`). Derived from the kernel's spec theorem
(`WP.spec_mono`), so the kernel mutants calibrate unchanged.
-/

open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.PlanFresh (planOf)

namespace Writfold.Core.Conform

/-- Whether the plan was read: only `Looked::Read` is. -/
def lookedRead : guard.require.Looked → Bool
  | .Read => true
  | .No => false
  | .Failed => false

theorem lookedRead_onto (b : Bool) : ∃ r, lookedRead r = b := by
  cases b
  · exact ⟨.No, rfl⟩
  · exact ⟨.Read, rfl⟩

theorem planOf_tri (r : guard.require.Looked) (stale unread : Nat) :
    factTri (planOf r stale unread) = Calculus.planFresh (lookedRead r) stale unread := by
  cases r
  · simp [planOf, factTri, lookedRead, Calculus.unread_plan_unknown]
  · simp [planOf, factTri, lookedRead, Calculus.unread_plan_unknown]
  · by_cases hs : 0 < stale
    · simp [planOf, factTri, lookedRead, hs, Calculus.stale_step_witness stale unread hs]
    · have h0 : stale = 0 := by omega
      subst h0
      by_cases hu : 0 < unread
      · simp [planOf, factTri, lookedRead, hu, Calculus.unread_only_unknown unread hu]
      · have h1 : unread = 0 := by omega
        subst h1
        simp [planOf, factTri, lookedRead, Calculus.empty_plan_fresh]

/-- `plan_fact` is `Calculus.planFresh` over the done steps it was told of. -/
theorem plan_fact_implements (r : guard.require.Looked) (stale unread : Usize) :
    planfresh.plan_fact r stale unread ⦃ f =>
      factTri f = Calculus.planFresh (lookedRead r) stale.val unread.val ⦄ := by
  apply WP.spec_mono (PlanFresh.plan_fact_spec r stale unread)
  intro f hf
  rw [hf, planOf_tri]

end Writfold.Core.Conform
