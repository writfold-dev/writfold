import Writfold.Conform.Words
import Writfold.Decision
import Writfold.Policy
import Writfold.Plan
import Calculus.Life
import Calculus.Referent
import Calculus.Vocabulary
import Writfold.Vocab
import Writfold.Life
import Writfold.Runs
import Writfold.Conform.Links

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

/-! ## #270: law T's edge, a run's state and its changes, a conclusion -/

def lifeWayOf : life.Way → Calculus.Way
  | .None => .none
  | .Clean => .clean
  | .Past => .past
  | .Either => .either

theorem lifeWayOf_onto (w : Calculus.Way) : ∃ x, lifeWayOf x = w := by
  cases w
  · exact ⟨.None, rfl⟩
  · exact ⟨.Clean, rfl⟩
  · exact ⟨.Past, rfl⟩
  · exact ⟨.Either, rfl⟩

def runStateOf : runs.State → Calculus.RunState
  | .Open => .open
  | .Closed => .closed
  | .Other => .other

theorem runStateOf_onto (s : Calculus.RunState) : ∃ x, runStateOf x = s := by
  cases s
  · exact ⟨.Open, rfl⟩
  · exact ⟨.Closed, rfl⟩
  · exact ⟨.Other, rfl⟩

/-- One edge as a lifecycle of one state: the edge from it to itself. -/
def edgeLife (w : Calculus.Way) : Calculus.Life Unit where
  way _ _ := w
  final _ := false
  final_absorbs := by intro s t h; simp at h

theorem change_implements (w : life.Way) (a : passage.Passage) :
    life.change w a ⦃ r =>
      passageOf r = Calculus.Life.change (edgeLife (lifeWayOf w)) () () (passageOf a) ⦄ := by
  apply WP.spec_mono (Core.Life.change_spec w a)
  intro r hr; subst hr
  cases w <;> cases a <;> rfl

theorem runs_way_implements (f t : runs.State) :
    runs.way f t ⦃ r =>
      lifeWayOf r = Calculus.Life.way Calculus.Life.run (runStateOf f) (runStateOf t) ⦄ := by
  apply WP.spec_mono (Core.Runs.way_spec f t)
  intro r hr; subst hr
  cases f <;> cases t <;> rfl

/-- Is the run open: the run's state as a word of law R. -/
def runOpen : runs.State → Calculus.Tri
  | .Open => .yes
  | .Closed => .no
  | .Other => .unknown

/-- Which file says a run's state, as a resolution: a readable sidecar, or
the manifest without one; an unreadable sidecar resolves nothing. -/
def sidecarRes (m : runs.State) : runs.Sidecar → Calculus.Resolution runs.State
  | .Says s => .one s
  | .Unreadable => .ambiguous
  | .Absent => .one m

theorem runs_state_implements (sc : runs.Sidecar) (m : runs.State) :
    runs.state sc m ⦃ r => runOpen r = Calculus.about (sidecarRes m sc) runOpen ⦄ := by
  apply WP.spec_mono (Core.Runs.state_spec sc m)
  intro r hr; subst hr
  cases sc <;> rfl

/-- What concluding an investigation requires, each as a word. -/
def concludeReqs (c s : Bool) (hs : List investigation.Hypothesis) : List Calculus.Tri :=
  (if c then .yes else .no) :: (if s then .yes else .no) ::
    hs.map (fun h => if Core.Decision.isOpen h then .no else .yes)

theorem conclude_implements (c s : Bool) (hs : Slice investigation.Hypothesis) :
    investigation.conclude c s hs ⦃ m =>
      (m.checked_against = false ∧ m.scope_and_limits = false ∧ m.open.val = 0) ↔
        Calculus.Tri.all (concludeReqs c s hs.val) = .yes ⦄ := by
  apply WP.spec_mono (Core.Decision.conclude_spec c s hs)
  intro m ⟨hc, hsl, ho⟩
  rw [hc, hsl, ho, Calculus.Tri.all_eq_yes, List.countP_eq_zero]
  simp only [concludeReqs, List.mem_cons, List.mem_map, forall_eq_or_imp]
  cases c <;> cases s <;> simp


/-! ## #275: law V and a user's table -/

def fitOf : vocab.Fit → Calculus.Fit
  | .Free => .free
  | .Fits => .fits
  | .Misfit => .misfit
  | .Untyped => .untyped

theorem fitOf_onto (f : Calculus.Fit) : ∃ x, fitOf x = f := by
  cases f
  · exact ⟨.Free, rfl⟩
  · exact ⟨.Fits, rfl⟩
  · exact ⟨.Misfit, rfl⟩
  · exact ⟨.Untyped, rfl⟩

theorem fitOf_inj {a b : vocab.Fit} (h : fitOf a = fitOf b) : a = b := by
  cases a <;> cases b <;> simp_all [fitOf]

theorem mem_fitOf (ps : List vocab.Fit) (x : vocab.Fit) : fitOf x ∈ ps.map fitOf ↔ x ∈ ps := by
  constructor
  · intro h
    obtain ⟨y, hy, he⟩ := List.mem_map.mp h
    rw [← fitOf_inj he]; exact hy
  · intro h; exact List.mem_map.mpr ⟨x, h, rfl⟩

theorem placed_implements (d l : guard.Fact) :
    vocab.placed d l ⦃ r => fitOf r = Calculus.placed (factTri d) (factTri l) ⦄ := by
  apply WP.spec_mono (Core.Vocab.placed_spec d l)
  intro r hr; subst hr
  cases d <;> cases l <;> rfl

theorem fit_all_implements (ps : Slice vocab.Fit) :
    vocab.all ps ⦃ r => fitOf r = Calculus.Fit.all (ps.val.map fitOf) ⦄ := by
  apply WP.spec_mono (Core.Vocab.all_spec ps)
  intro r hr; subst hr
  have hm := mem_fitOf ps.val .Misfit
  have hu := mem_fitOf ps.val .Untyped
  have hf := mem_fitOf ps.val .Fits
  simp only [fitOf] at hm hu hf
  unfold Core.Vocab.allOf Calculus.Fit.all
  by_cases h1 : vocab.Fit.Misfit ∈ ps.val <;> by_cases h2 : vocab.Fit.Untyped ∈ ps.val <;>
    by_cases h3 : vocab.Fit.Fits ∈ ps.val <;> simp [h1, h2, h3, hm, hu, hf, fitOf]

theorem fit_admits_implements (f : vocab.Fit) :
    vocab.admits f ⦃ b => b = Calculus.Fit.admits (fitOf f) ⦄ := by
  apply WP.spec_mono (Core.Vocab.admits_spec f)
  intro b hb; subst hb
  cases f <;> rfl

theorem conforms_implements (f m u : Usize) :
    vocab.conforms f m u ⦃ r => ∀ rs : List Calculus.Fit, rs.count .fits = f.val →
      rs.count .misfit = m.val → rs.count .untyped = u.val → factTri r = Calculus.conforms rs ⦄ := by
  apply WP.spec_mono (Core.Vocab.conforms_spec f m u)
  intro r hr rs hf hm hu; subst hr
  have em : Calculus.Fit.misfit ∈ rs ↔ m.val > 0 := by rw [← hm, gt_iff_lt, List.count_pos_iff]
  have eu : Calculus.Fit.untyped ∈ rs ↔ u.val > 0 := by rw [← hu, gt_iff_lt, List.count_pos_iff]
  have ef : Calculus.Fit.fits ∈ rs ↔ f.val ≠ 0 := by
    rw [← hf, ← Nat.pos_iff_ne_zero, List.count_pos_iff]
  rw [Calculus.conforms_table]
  unfold Core.Vocab.conformsOf
  by_cases h1 : m.val > 0 <;> by_cases h2 : u.val > 0 <;> by_cases h3 : f.val = 0 <;>
    simp [h1, h2, h3, em, eu, ef, factTri]

theorem way_of_implements (a s l p : Bool) :
    life.way_of a s l p ⦃ r => lifeWayOf r =
      Calculus.Life.way (Calculus.Life.ofTable (fun _ _ => l) (fun _ _ => p) (fun _ => a)) false (!s) ⦄ := by
  apply WP.spec_mono (Core.Life.way_of_spec a s l p)
  intro r hr; subst hr
  cases a <;> cases s <;> cases l <;> cases p <;> rfl

end Writfold.Core.Conform
