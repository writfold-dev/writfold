import Extracted.WritfoldCore.ExitHistory
/-!
# Complete history and coverage of an exit comparison (#429, #111)

The adapter supplies positions and counts over the full expansion, never
just the matching body splices. These theorems do not inspect a Git tree.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.ExitHistory

theorem slot_spec (o p : U64) (b : Bool) (r n : U64) :
    exit_history.slot o p b r n ⦃ s => s =
      if o.val = 0 ∨ o.val ≠ p.val then none else some (b && r.val == n.val) ⦄ := by
  unfold exit_history.slot
  split
  · rename_i h; simp [h]
  split
  · rename_i h; have hne : o.val ≠ p.val := by scalar_tac
    simp [hne]
  have he : o.val = p.val := by scalar_tac
  have hp : p.val ≠ 0 := by scalar_tac
  have hr : r = n ↔ r.val = n.val := ⟨by rintro rfl; rfl, UScalar.eq_of_val_eq⟩
  cases b <;> simp [he, hp, hr]
  apply Bool.eq_iff_iff.mpr
  simp

theorem slot_total (o p : U64) (b : Bool) (r n : U64) :
    exit_history.slot o p b r n ⦃ _ => True ⦄ :=
  WP.spec_mono (slot_spec o p b r n) (fun _ _ => trivial)

def intact (h : exit_history.History) : Bool :=
  h.invalid.val == 0 && h.disorder.val == 0 && h.conflicting_closes.val == 0 &&
  h.bad_slots.val == 0 && h.loops.val == 1 && h.gates.val == 1 &&
  h.bodies.val ≤ h.maximum.val && h.again

theorem history_spec (h : exit_history.History) :
    exit_history.history h ⦃ r => r = intact h ⦄ := by
  unfold exit_history.history
  split_ifs <;> simp only [WP.spec_ok] <;> apply Bool.eq_iff_iff.mpr <;>
    simp [intact] <;> scalar_tac

theorem history_total (h : exit_history.History) : exit_history.history h ⦃ _ => True ⦄ :=
  WP.spec_mono (history_spec h) (fun _ _ => trivial)

def missing : exits.Delta → Bool
  | .Unknown => true
  | .Same | .Changed => false

def gap : Option exits.Comparison → Bool
  | none => true
  | some c => missing c.subject || missing c.inputs || missing c.definition || missing c.outcome

theorem partial_spec (p : Option exits.Comparison) :
    exit_history.partial p ⦃ b => b = gap p ⦄ := by
  cases p with
  | none => simp [exit_history.partial, gap]
  | some c =>
    rcases c with ⟨u,s,i,d,o⟩
    cases s <;> cases i <;> cases d <;> cases o <;>
      simp only [exit_history.partial, gap, missing, bind_ok, Bool.true_or,
        Bool.false_or, ↓reduceIte, Bool.false_eq_true, WP.spec_ok]

theorem partial_total (p : Option exits.Comparison) : exit_history.partial p ⦃ _ => True ⦄ :=
  WP.spec_mono (partial_spec p) (fun _ _ => trivial)

end Writfold.Core.ExitHistory
