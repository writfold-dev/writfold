import Calculus.Reroute
import Writfold.Reroute
/-! # Linking revision decisions to their route laws (#110) -/
open Aeneas Aeneas.Std Result
open writfold_core Writfold.Core.Reroute
namespace Writfold.Core.Conform

def routeBasisOf (b : reroute.Basis) : Calculus.RouteBasis :=
  ⟨b.open, b.clean, b.flat, b.pinned, b.policy_same, b.permutation, b.changed⟩

theorem replan_admit_implements (b : reroute.Basis) (e : Slice U8) (p : Option (Slice U8)) :
    reroute.admit b e p ⦃ r => r = Calculus.reviseOrder (routeBasisOf b) e.val (p.map (·.val)) ⦄ := by
  apply WP.spec_mono (admit_spec b e p)
  intro r hr
  apply Bool.eq_iff_iff.mpr
  rw [Calculus.replan_requires_current_parent]
  exact hr

theorem replan_next_implements (n k : Usize) (ok : Bool) :
    reroute.next n k ok ⦃ r => r = Calculus.routeNext n.val k.val ok ⦄ :=
  next_spec n k ok

end Writfold.Core.Conform
