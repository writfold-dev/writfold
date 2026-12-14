import Writfold.Exits
import Writfold.Conform.Words
import Calculus.Exits
/-!
# Adjacent recorded loop exits linked (#111)

The calculus compares lists of bytes. The bridge preserves both receipt
references separately from all four semantic dimensions.
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.Exits

namespace Writfold.Core.Conform

def deltaOf : exits.Delta → Calculus.Delta
  | .Same => .same
  | .Changed => .changed
  | .Unknown => .unknown

theorem deltaOf_onto (d : Calculus.Delta) : ∃ x, deltaOf x = d := by
  cases d
  · exact ⟨.Same, rfl⟩
  · exact ⟨.Changed, rfl⟩
  · exact ⟨.Unknown, rfl⟩

theorem field_delta (a b : List U8) : deltaOf (field a b) = Calculus.exitDelta a b := by
  unfold field Calculus.exitDelta
  split_ifs <;> rfl

theorem delta_implements (a b : Slice U8) :
    exits.delta a b ⦃ d => deltaOf d = Calculus.exitDelta a.val b.val ⦄ := by
  apply WP.spec_mono (delta_spec a b)
  intro d h; rw [h, field_delta]

theorem result_delta (d : exits.Delta) (a b : gate.Outcome) :
    deltaOf (resultOf d a b) = Calculus.exitOutcome (deltaOf d) (outcomeTri a) (outcomeTri b) := by
  cases d <;> cases a <;> cases b <;> rfl

theorem outcome_delta_implements (d : exits.Delta) (a b : gate.Outcome) :
    exits.outcome_delta d a b ⦃ r =>
      deltaOf r = Calculus.exitOutcome (deltaOf d) (outcomeTri a) (outcomeTri b) ⦄ := by
  apply WP.spec_mono (outcome_delta_spec d a b)
  intro r h; rw [h, result_delta]

def exitOf (x : exits.Observation) : Calculus.ExitObservation U8 :=
  ⟨x.round.val, x.context.val, x.receipt.val, x.subject.val,
    x.inputs.val, x.definition.val, outcomeTri x.outcome⟩

def comparisonOf (r : exits.Comparison) : Calculus.ExitComparison :=
  ⟨r.reused, deltaOf r.subject, deltaOf r.inputs, deltaOf r.definition, deltaOf r.outcome⟩

theorem compare_implements (p c : Option exits.Observation) :
    exits.compare p c ⦃ r => r.map comparisonOf =
      Calculus.compareExits (p.map exitOf) (c.map exitOf) ⦄ := by
  apply WP.spec_mono (Exits.compare_spec p c)
  intro r h; rw [h]
  cases p <;> cases c <;> simp [compared, exitOf, Calculus.compareExits]
  split <;> simp [comparisonOf, result_delta, field_delta]

end Writfold.Core.Conform
