import Writfold.ExitInputs
/-!
# Exact premise binding for a recorded exit (#429)

The identities are interned by the caller, with zero reserved for errors.
The conclusion for `Known` concerns the actual output vector, not a set.
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.ExitInputs

namespace Writfold.Core.Conform

theorem exit_inputs_implements (ids : Slice Usize) (ordered : Bool) (rows : Slice Row) :
    exit_inputs.exit_inputs ids ordered rows ⦃ r =>
      inputsOf r = Calculus.exitInputs 0#usize ids.val ordered rows.val ∧
      ∀ pairs, r = .Known pairs ↔ ordered = true ∧ pairs.val.map Prod.fst = ids.val ∧
        ids.val.Nodup ∧ pairs.val.Perm rows.val ∧
        ∀ p ∈ pairs.val, p.1 ≠ 0#usize ∧ p.2 ≠ 0#usize ⦄ := by
  apply WP.spec_mono (exit_inputs_spec ids ordered rows)
  intro r hr
  refine ⟨hr, fun pairs => ?_⟩
  rw [← Calculus.exit_inputs_exact, ← hr]
  cases r <;> simp [inputsOf]
  exact ⟨fun h => congrArg alloc.vec.Vec.val h, alloc.vec.Vec.ext _ _⟩

end Writfold.Core.Conform
