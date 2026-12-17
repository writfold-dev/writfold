import Calculus.Native
import Extracted.WritfoldCore.Native
import Writfold.Conform.Words

/-!
# The broker's start question (#452)

The trusted reader interns full identities and retains the source of every
unresolved row. No hypotheses on the order, keys, seal or gaps are needed
for the search itself. We never interpret an index as a hash.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- Preserve each evidence class, including the exact key of a start. -/
def observationOf : native.Observation → Calculus.Native.Observation Usize
  | .Grant => .grant
  | .Denied => .denied
  | .Pending => .pending
  | .Gap => .gap
  | .Started k => .started k

theorem observationOf_onto (x : Calculus.Native.Observation Usize) :
    ∃ r, observationOf r = x := by
  cases x with
  | grant => exact ⟨.Grant, rfl⟩
  | denied => exact ⟨.Denied, rfl⟩
  | pending => exact ⟨.Pending, rfl⟩
  | gap => exact ⟨.Gap, rfl⟩
  | started k => exact ⟨.Started k, rfl⟩

/-- Until the first hit, searching the unread suffix with the remaining
completeness flag gives the same answer as the full inventory. -/
theorem called_loop_spec (rows : Slice native.Observation) (k : Usize) (closed : Bool) :
    native.called_loop rows k closed 0#usize ⦃ r =>
      factTri r = Calculus.Native.called (some k) closed (rows.val.map observationOf) ⦄ := by
  unfold native.called_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => rows.val.length - p.2.val)
    (fun p : Bool × Usize => Calculus.Native.called (some k) p.1
      ((rows.val.drop p.2.val).map observationOf) =
        Calculus.Native.called (some k) closed (rows.val.map observationOf))
  · rintro ⟨c, i⟩ inv
    unfold native.called_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < rows.val.length := by scalar_tac
      step as ⟨row, hx⟩
      rw [List.drop_eq_getElem_cons hil, ← hx, List.map_cons] at inv
      rw [← inv]
      cases row with
      | Started actual =>
        dsimp only
        split
        · rename_i h
          simp [WP.spec_ok, observationOf, Calculus.Native.called, Calculus.search, h, factTri]
        · rename_i h
          step as ⟨j, hj⟩
          refine ⟨?_, by scalar_tac⟩
          simp [observationOf, Calculus.Native.called, hj, Ne.symm h]
      | Grant | Denied | Pending | Gap =>
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        simp [observationOf, Calculus.Native.called, hj]
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      rw [← inv]
      cases c <;> simp [WP.spec_ok, Calculus.Native.called, Calculus.search, factTri]
  · simp

/-- The actual Rust operation implements the start question for every
inventory, including a missing query and an empty or open scope. -/
theorem called_implements (key : Option Usize) (closed : Bool) (rows : Slice native.Observation) :
    native.called key closed rows ⦃ r =>
      factTri r = Calculus.Native.called key closed (rows.val.map observationOf) ⦄ := by
  cases key with
  | none => simp [native.called, WP.spec_ok, Calculus.Native.called, factTri]
  | some k => exact called_loop_spec rows k closed

end Writfold.Core.Conform
