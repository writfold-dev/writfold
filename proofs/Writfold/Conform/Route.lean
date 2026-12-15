import Writfold.Route
/-!
# A route is a permutation of whole steps (#110)
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.Route

namespace Writfold.Core.Conform

theorem permutation_implements (slots : Slice Slot) (order : Slice Usize) :
    route.permutation slots order ⦃ r =>
      (r = true ↔ Calculus.replan slots.val (indices order)) ∧
      (r = true ↔ (indices order).Perm (List.range slots.val.length) ∧
        ∀ i (hi : i < slots.val.length), ∃ j, (indices order)[i]? = some j ∧
          slots.val[j]?.map Prod.fst = some slots.val[i].1 ∧ (slots.val[i].2 = true → j = i)) ⦄ := by
  apply WP.spec_mono (permutation_spec slots order)
  intro r hr
  exact ⟨hr, hr.trans (Calculus.replan_preserves_obligations _ _)⟩

end Writfold.Core.Conform
