import Calculus.ExitHistory
import Writfold.ExitHistory
import Writfold.Conform.Exits
/-! # From counted history to the named exit comparison laws -/
open Aeneas Aeneas.Std Result
open writfold_core Writfold.Core.ExitHistory

namespace Writfold.Core.Conform

theorem exit_slot_implements (o p : U64) (b : Bool) (r n : U64) :
    exit_history.slot o p b r n ⦃ s => s = Calculus.exitSlot o.val p.val b r.val n.val ⦄ :=
  slot_spec o p b r n

def exitHistoryOf (h : exit_history.History) : Calculus.ExitHistory :=
  ⟨h.invalid.val, h.disorder.val, h.conflicting_closes.val, h.bad_slots.val,
   h.loops.val, h.gates.val, h.bodies.val, h.maximum.val, h.again⟩

theorem exit_history_implements (h : exit_history.History) :
    exit_history.history h ⦃ r => r = Calculus.exitHistory (exitHistoryOf h) ⦄ :=
  history_spec h

theorem exit_partial_implements (p : Option exits.Comparison) :
    exit_history.partial p ⦃ b => b = Calculus.exitPartial (p.map comparisonOf) ⦄ := by
  apply WP.spec_mono (ExitHistory.partial_spec p)
  intro b hb; rw [hb]
  have eq (d : exits.Delta) : missing d = (deltaOf d == .unknown) := by cases d <;> rfl
  cases p <;> simp [gap, comparisonOf, Calculus.exitPartial, eq]

end Writfold.Core.Conform
