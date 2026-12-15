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

theorem replan_segment_implements (p s e : U64) (f : Bool) :
    reroute.segment p s e f ⦃ r => r = Calculus.routeSegment p.val s.val e.val f ⦄ := by
  apply WP.spec_mono (segment_spec p s e f)
  intro r hr
  apply Bool.eq_iff_iff.mpr
  rw [Calculus.route_segment_exact]
  exact hr

theorem replan_inherit_implements (a b c : Bool) :
    reroute.inherit a b c ⦃ r => r = Calculus.routeInherit a b c ⦄ := by
  apply WP.spec_mono (inherit_spec a b c)
  intro r hr
  apply Bool.eq_iff_iff.mpr
  rw [Calculus.route_inherit_exact]
  exact hr

theorem replan_settled_implements (p r c : Bool) :
    reroute.settled p r c ⦃ v => v = Calculus.routeSettled p r c ⦄ := by
  apply WP.spec_mono (settled_spec p r c)
  intro v hv
  apply Bool.eq_iff_iff.mpr
  rw [Calculus.route_pending_exact]
  exact hv

end Writfold.Core.Conform
