import Writfold.StopActor
import Writfold.Conform.Links

/-!
# Whose stop a stop rule judges, linked (#709)

`stopactor::stop_applies`, `count_of`, `with_count` and `spend_for` against
`Calculus.StopActor`. The counts are a list of entries; where the list is
kept, and the host's report of an actor, are the caller's. A count is
below `Usize.max` (`hcount`): a rule blocked that often is not held in
memory.
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.StopActor (cOf)

namespace Writfold.Core.Conform

/-- `stop_applies` is `Calculus.StopActor.stopApplies`. -/
theorem stop_applies_implements (hasAgents main : Bool) (i e : guard.Fact) :
    stopactor.stop_applies hasAgents main i e ⦃ r =>
      r = Calculus.StopActor.stopApplies hasAgents main (factTri i) (factTri e) ⦄ := by
  apply WP.spec_mono (StopActor.stop_applies_spec hasAgents main i e)
  intro r hr
  rw [hr]
  cases hasAgents
  · simp [Calculus.StopActor.stopApplies]
  · simp only [Calculus.StopActor.stopApplies, if_true]
    cases i <;> cases e <;> rfl

/-- `count_of` is `Calculus.StopActor.countOf`. -/
theorem count_of_implements (counts : Slice stopactor.Count) (a : U64) :
    stopactor.count_of counts a ⦃ r =>
      r.val = Calculus.StopActor.countOf (counts.val.map cOf) a.val ⦄ :=
  StopActor.count_of_spec counts a

/-- `with_count` is `Calculus.StopActor.withCount`. -/
theorem with_count_implements (counts : Slice stopactor.Count) (a : U64) (n : Usize)
    (hlen : counts.val.length + 1 < Usize.max) :
    stopactor.with_count counts a n ⦃ r =>
      r.val.map cOf = Calculus.StopActor.withCount (counts.val.map cOf) a.val n.val ⦄ :=
  StopActor.with_count_spec counts a n hlen

/-- The calculus's mode. -/
def stopModeOf : guard.Mode → Calculus.StopActor.Mode
  | .Enforce => .enforce
  | .Audit => .audit

/-- `spend_for` is `Calculus.StopActor.spendFor`. -/
theorem spend_for_implements (counts : Slice stopactor.Count) (a : U64) (m : guard.Mode)
    (here : Bool) (hlen : counts.val.length + 1 < Usize.max)
    (hcount : Calculus.StopActor.countOf (counts.val.map cOf) a.val < Usize.max) :
    stopactor.spend_for counts a m here ⦃ r =>
      r.val.map cOf = Calculus.StopActor.spendFor (counts.val.map cOf) a.val (stopModeOf m) here ⦄ := by
  apply WP.spec_mono (StopActor.spend_for_spec counts a m here hlen)
  intro r hr
  rw [hr]
  unfold Calculus.StopActor.spendFor
  congr 1
  cases m <;> cases here <;> simp [Writfold.Core.StopAudit.spendOf, Calculus.StopActor.spent, stopModeOf, hcount]

end Writfold.Core.Conform
