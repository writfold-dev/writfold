import Writfold.Conflict
import Writfold.Conform.Life
import Writfold.Conform.Search
import Calculus.Conflict
/-!
# Declared disputes linked (#139)

Use the decision lifecycle's state dictionary and the existential word of law U.
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.Conflict

namespace Writfold.Core.Conform

def disputeOriginOf : conflict.DisputeOrigin → Calculus.DisputeOrigin
  | .Authored => .authored
  | .Inferred => .inferred
  | .Retired => .retired
  | .Unknown => .unknown

theorem disputeOriginOf_onto (o : Calculus.DisputeOrigin) : ∃ x, disputeOriginOf x = o := by
  cases o
  · exact ⟨.Authored, rfl⟩
  · exact ⟨.Inferred, rfl⟩
  · exact ⟨.Retired, rfl⟩
  · exact ⟨.Unknown, rfl⟩

def findingOf : conflict.Finding → Calculus.Finding
  | .Declared => .declared
  | .Inferred => .inferred
  | .Unknown => .unknown
  | .Out => .out

theorem findingOf_onto (f : Calculus.Finding) : ∃ x, findingOf x = f := by
  cases f
  · exact ⟨.Declared, rfl⟩
  · exact ⟨.Inferred, rfl⟩
  · exact ⟨.Unknown, rfl⟩
  · exact ⟨.Out, rfl⟩

theorem conflict_live_implements (s : decision.State) :
    conflict.live s ⦃ f => factTri f = Calculus.decisionLive (decisionStateOf s) ⦄ := by
  apply WP.spec_mono (Conflict.live_spec s)
  intro f hf; rw [hf]; cases s <;> rfl

theorem conflict_scope_implements (a b : Option Bool) (u : Bool) :
    conflict.scope a b u ⦃ f => factTri f = Calculus.disputeScope a b u ⦄ := by
  apply WP.spec_mono (Conflict.scope_spec a b u)
  intro f hf; rw [hf]
  rcases a with _ | ⟨_|_⟩ <;> rcases b with _ | ⟨_|_⟩ <;> cases u <;> rfl

theorem conflict_resolve_implements (o : conflict.DisputeOrigin) (s : Bool) (l r a : guard.Fact) :
    conflict.resolve o s l r a ⦃ f => findingOf f =
      Calculus.dispute (disputeOriginOf o) s (factTri l) (factTri r) (factTri a) ⦄ := by
  apply WP.spec_mono (Conflict.resolve_spec o s l r a)
  intro f hf; rw [hf, Calculus.dispute_exact]
  cases o <;> cases s <;> cases l <;> cases r <;> cases a <;> rfl

def noticeOf (n : conflict.Notice) : Calculus.Finding × Bool := (findingOf n.finding, n.shown)

theorem conflict_report_implements (ns : Slice conflict.Notice) (cut : Bool) :
    conflict.report ns cut ⦃ r => (factTri r.found, r.partial) =
      Calculus.disputeReport (ns.val.map noticeOf) cut ⦄ := by
  apply WP.spec_mono (Conflict.report_spec ns cut)
  intro r hr; rw [hr]
  have d : (fun n => (noticeOf n).1 == .declared) = declared := by
    funext n; cases n with | mk f b => cases f <;> rfl
  have u : (fun n => (noticeOf n).1 == .unknown) = unknown := by
    funext n; cases n with | mk f b => cases f <;> rfl
  have h : (fun n => (noticeOf n).1 != .out && !(noticeOf n).2) = omitted := by
    funext n; cases n with | mk f b => cases f <;> rfl
  simp only [reportOf, searchF_tri, Calculus.disputeReport, List.any_map, Function.comp_def, d, u, h]

end Writfold.Core.Conform
