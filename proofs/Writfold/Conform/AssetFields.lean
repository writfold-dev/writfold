import Writfold.AssetFields
import Writfold.Conform.Ontology
/-!
# Extra asset keys under injective interning (#419)

Use the vocabulary checker's reading of indices as names. Reading all
three lists through the same injection preserves counts and positions.
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.AssetFields

namespace Writfold.Core.Conform

theorem asset_fields_implements {σ : Nat → String} (hσ : Function.Injective σ)
    (listed : Bool) (hits : Usize) (rooted : Bool) (errors : Option Usize)
    (keys reserved declared : Slice Usize) :
    ontology.asset_fields.field_problem listed hits rooted errors keys reserved declared ⦃ r =>
      r.map problemOf = Calculus.assetFields listed hits.val rooted (errors.map (·.val))
        (keys.val.map (nm σ)) (reserved.val.map (nm σ)) (declared.val.map (nm σ)) ⦄ := by
  apply WP.spec_mono (field_problem_spec listed hits rooted errors keys reserved declared)
  intro r hr
  rw [hr.1]
  have key : Calculus.keyProblem (keys.val.map (nm σ)) (reserved.val.map (nm σ))
      (declared.val.map (nm σ)) ∘ Prod.map (nm σ) id =
      Calculus.keyProblem keys.val reserved.val declared.val := by
    funext arg
    simp [Calculus.keyProblem, List.mem_map, nm_eq hσ, count_map_nm hσ]
  simp [Calculus.assetFields, List.zipIdx_map, List.findSome?_map, key]

end Writfold.Core.Conform
