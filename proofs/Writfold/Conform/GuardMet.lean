import Writfold.Conform.Words
import Writfold.Guard

/-!
# Every guard fact met, as `Tri.all` (#389)

Moved from `Conform/Links.lean`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

theorem all_metF (fs : List guard.Fact) :
    (Calculus.Tri.all (fs.map factTri)).admits = fs.all Core.Guard.metF := by
  rw [Bool.eq_iff_iff, Calculus.Tri.admits_iff, Calculus.Tri.all_eq_yes, List.all_eq_true]
  constructor
  · intro h f hf
    have := h (factTri f) (List.mem_map_of_mem hf)
    cases f <;> simp_all [factTri, Core.Guard.metF]
  · intro h t ht
    obtain ⟨f, hf, rfl⟩ := List.mem_map.mp ht
    have := h f hf
    cases f <;> simp_all [factTri, Core.Guard.metF]

end Writfold.Core.Conform
