import Writfold.Conform.Words
import Writfold.Decision
import Writfold.Policy
import Writfold.Plan
import Calculus.Life

/-!
# Law T: the transition kernels linked (#269)

`decision.step` is the edge table of `Calculus.Life.decision`;
`decision.writes` is `Tri.all` over the requirements of an edge;
`policy.close` is `Manner.joinAll` over a done step's standings;
`policy.all_passed` is `Manner.clean` of every step; `plan.closed` is
`Life.final` at `Life.step`; `plan.current` is `Life.firstOpen`; and
`plan.stale` is a reading refreshed against the present. Each link is
derived from the kernel's existing spec theorem.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-! ## Words -/

def decisionStateOf : decision.State → Calculus.DecisionState
  | .Draft => .draft
  | .Proposed => .proposed
  | .Accepted => .accepted
  | .Deferred => .deferred
  | .Rejected => .rejected
  | .Landing => .landing
  | .Applied => .applied
  | .Verified => .verified
  | .Regressed => .regressed
  | .Superseded => .superseded
  | .Other => .other

theorem decisionStateOf_onto (s : Calculus.DecisionState) : ∃ x, decisionStateOf x = s := by
  cases s
  · exact ⟨.Draft, rfl⟩
  · exact ⟨.Proposed, rfl⟩
  · exact ⟨.Accepted, rfl⟩
  · exact ⟨.Deferred, rfl⟩
  · exact ⟨.Rejected, rfl⟩
  · exact ⟨.Landing, rfl⟩
  · exact ⟨.Applied, rfl⟩
  · exact ⟨.Verified, rfl⟩
  · exact ⟨.Regressed, rfl⟩
  · exact ⟨.Superseded, rfl⟩
  · exact ⟨.Other, rfl⟩

/-- A step's close as its state: done in any manner, skipped, or open. -/
def closeState : policy.Close → Calculus.StepState
  | .Open => .open
  | .Passed | .Attested | .Waived => .done
  | .Skipped => .skipped

theorem closeState_onto (s : Calculus.StepState) : ∃ x, closeState x = s := by
  cases s
  · exact ⟨.Open, rfl⟩
  · exact ⟨.Passed, rfl⟩
  · exact ⟨.Skipped, rfl⟩

def placeState : delivery.Place → Calculus.CandidateState
  | .Open => .open
  | .Bound => .bound
  | .Withdrawn => .withdrawn

theorem placeState_onto (s : Calculus.CandidateState) : ∃ x, placeState x = s := by
  cases s
  · exact ⟨.Open, rfl⟩
  · exact ⟨.Bound, rfl⟩
  · exact ⟨.Withdrawn, rfl⟩

/-! ## `decision.step` and `decision.writes` -/

/-- A change the table writes is an edge; one it does not is off the table. -/
def needsWay : Option decision.Needs → Calculus.Way
  | none => .none
  | some _ => .clean

theorem decision_step_implements (f t : decision.State) :
    decision.step f t ⦃ r =>
      needsWay r = Calculus.Life.way Calculus.Life.decision (decisionStateOf f) (decisionStateOf t) ⦄ := by
  apply WP.spec_mono (Core.Decision.step_spec f t)
  intro r hr; subst hr
  cases f <;> cases t <;> rfl

/-- A requirement of an edge: asked and held, asked and not held, or not
asked. -/
def need (asked held : Bool) : Calculus.Tri :=
  if asked then (if held then .yes else .no) else .yes

/-- The requirements of an edge, against the facts. -/
def edgeReqs (n : decision.Needs) (f : decision.Facts) : List Calculus.Tri :=
  [need n.ready f.ready, need n.commit f.on_ref, need n.evidence f.grounded,
    need n.successor f.successor]

theorem decision_writes_implements (n : decision.Needs) (f : decision.Facts) :
    decision.writes n f ⦃ b => b = (Calculus.Tri.all (edgeReqs n f)).admits ⦄ := by
  apply WP.spec_mono (Core.Decision.writes_spec n f)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.Tri.admits_iff, Calculus.Tri.all_eq_yes]
  rcases n with ⟨r, a, c, e, s⟩
  rcases f with ⟨fr, fo, fg, fs⟩
  cases r <;> cases fr <;> cases c <;> cases fo <;> cases e <;> cases fg <;> cases s <;>
    cases fs <;> simp [Core.Decision.Writes, edgeReqs, need]

/-! ## `policy.close` and `policy.all_passed` -/

/-- The manner a recorded standing closes on. -/
def howManner : policy.How → Calculus.Manner
  | .Passed => .on .checked
  | .Attested => .on .attested
  | .Waived => .on .waived

/-- The manner of a close, when it is closed. -/
def closeManner : policy.Close → Option Calculus.Manner
  | .Open => none
  | .Passed => some (.on .checked)
  | .Attested => some (.on .attested)
  | .Waived => some (.on .waived)
  | .Skipped => some .past

theorem joinAll_hows (met : List policy.How) :
    Calculus.Manner.joinAll (met.map howManner) =
      if policy.How.Waived ∈ met then .on .waived
      else if policy.How.Attested ∈ met then .on .attested else .on .checked := by
  induction met with
  | nil => rfl
  | cons h t ih =>
    simp only [List.map_cons, Calculus.Manner.joinAll, ih, List.mem_cons]
    by_cases hw : policy.How.Waived ∈ t <;> by_cases ha : policy.How.Attested ∈ t <;>
      cases h <;> simp [hw, ha, howManner, Calculus.Manner.join, Calculus.Manner.rank]

theorem policy_close_implements (done skipped : Bool) (met : Slice policy.How) :
    policy.close done skipped met ⦃ c =>
      closeManner c = if done then some (Calculus.Manner.joinAll (met.val.map howManner))
        else if skipped then some .past else none ⦄ := by
  apply WP.spec_mono (Core.Policy.close_spec done skipped met)
  intro c hc; subst hc
  rw [joinAll_hows]
  unfold Core.Policy.closeOf
  cases done <;> cases skipped <;> simp only [Bool.false_eq_true, ↓reduceIte] <;>
    (try split) <;> (try split) <;> rfl

theorem all_passed_implements (xs : Slice policy.Close) :
    policy.all_passed xs ⦃ b =>
      b = xs.val.all (fun c => (closeManner c).any Calculus.Manner.clean) ⦄ := by
  apply WP.spec_mono (Core.Policy.all_passed_spec xs)
  intro b hb
  rw [Bool.eq_iff_iff, hb, List.all_eq_true]
  apply forall_congr'; intro c; apply imp_congr_right; intro _
  cases c <;> simp [closeManner, Calculus.Manner.clean]

/-! ## `plan.closed`, `plan.current` and `plan.stale` -/

/-- A plan node's state: done wins over skipped (a merge may carry both). -/
def nodeState (n : plan.Node) : Calculus.StepState :=
  if n.done then .done else if n.skipped then .skipped else .open

theorem closedB_final (n : plan.Node) :
    Core.Plan.closedB n = Calculus.Life.final Calculus.Life.step (nodeState n) := by
  rcases n with ⟨d, s⟩
  cases d <;> cases s <;> rfl

theorem plan_closed_implements (n : plan.Node) :
    plan.closed n ⦃ b => b = Calculus.Life.final Calculus.Life.step (nodeState n) ⦄ := by
  apply WP.spec_mono (Core.Plan.closed_spec n)
  intro b hb; rw [hb, closedB_final]

theorem leastFailing_firstOpen (l : List plan.Node) :
    Core.Plan.leastFailing Core.Plan.closedB l =
      Calculus.Life.firstOpen Calculus.Life.step (l.map nodeState) := by
  induction l with
  | nil => rfl
  | cons x xs ih =>
    simp only [Core.Plan.leastFailing, List.map_cons, Calculus.Life.firstOpen, ih, closedB_final]

theorem plan_current_implements (nodes : Slice plan.Node) :
    plan.current nodes ⦃ r =>
      r.map (·.val) = Calculus.Life.firstOpen Calculus.Life.step (nodes.val.map nodeState) ⦄ := by
  apply WP.spec_mono (Core.Plan.current_spec nodes)
  intro r hr; rw [hr, Core.Plan.cur, leastFailing_firstOpen]

/-- Whether every gate of a step still holds. -/
def metTri (met : List Bool) : Calculus.Tri := if false ∈ met then .no else .yes

theorem plan_stale_implements (node : plan.Node) (met : Slice Bool) :
    plan.stale node met ⦃ b => b = true ↔
      (Calculus.Reading.refresh ⟨nodeState node, none, .yes⟩ (metTri met.val)).state = .done ∧
      (Calculus.Reading.refresh ⟨nodeState node, none, .yes⟩ (metTri met.val)).current = .no ⦄ := by
  apply WP.spec_mono (Core.Plan.stale_spec node met)
  intro b hb
  rw [hb]
  rcases node with ⟨d, s⟩
  by_cases hf : false ∈ met.val <;> cases d <;> cases s <;>
    simp [Calculus.Reading.refresh, nodeState, metTri, hf]

end Writfold.Core.Conform
