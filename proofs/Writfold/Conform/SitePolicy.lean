import Calculus.SitePolicy
import Calculus.Checkpoint
import Calculus.KindScope
import Extracted.WritfoldCore.Native.Policy
import Extracted.WritfoldCore.Guard.Checkpoint
import Extracted.WritfoldCore.Rulescope.Kind
import Writfold.Conform.Site
import Writfold.Conform.Links

/-!
# Core's policy at the harness's sites, `checkpoint.fresh` and the `kinds`
key (#483, #466, #474, #476)

Each translated kernel is linked to the calculus for every input: every
fact, posture, basis, decision, count, ledger line and kind. Which rule
file applies, what the pinned identity is, how ledger lines are classified
and which kind a host reports are the caller's (tested, not proved).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- A harness site's decision is the calculus's closed, pinned judgement. -/
theorem site_judge_implements (pin : guard.Fact) (kb : site.Posture) (b : site.Basis) :
    native.policy.judge pin kb b ⦃ d =>
      decisionOf d = Calculus.SitePolicy.judge (factTri pin) (postureOf kb) (basisOf b) ⦄ := by
  unfold native.policy.judge
  cases pin <;> cases kb <;> cases b <;> (try (rename_i d; cases d)) <;>
    simp [guard.met, site.stricter, site.decide, decisionOf, factTri, postureOf, basisOf,
      Calculus.SitePolicy.judge, Calculus.Site.decide, Calculus.Posture.stricter,
      Calculus.Posture.undecided]

/-- Why a call was refused. -/
def refusalOf : native.policy.Refusal → Calculus.SitePolicy.Refusal
  | .Rule => .rule
  | .Owed => .owed

theorem refusalOf_onto (r : Calculus.SitePolicy.Refusal) : ∃ x, refusalOf x = r := by
  cases r
  · exact ⟨.Rule, rfl⟩
  · exact ⟨.Owed, rfl⟩

/-- Escalation after repeated refusals, for every decision, reason, count
and bound. -/
theorem escalate_implements (d : guard.Decision) (why : native.policy.Refusal)
    (refused limit : Usize) :
    native.policy.escalate d why refused limit ⦃ e =>
      decisionOf e = Calculus.SitePolicy.escalate (decisionOf d) (refusalOf why)
        refused.val limit.val ⦄ := by
  unfold native.policy.escalate
  cases d <;> cases why <;> simp [decisionOf, refusalOf, Calculus.SitePolicy.escalate]
  split <;> rename_i h <;> simp [decisionOf] <;> scalar_tac

/-- What the host does with one prerequisite. -/
def prereqOf : native.policy.Prereq → Calculus.SitePolicy.Prereq
  | .Pass => .pass
  | .SatisfyThenRefuse => .satisfyThenRefuse
  | .SatisfyThenJudge => .satisfyThenJudge
  | .Owed => .owed

theorem prereqOf_onto (p : Calculus.SitePolicy.Prereq) : ∃ r, prereqOf r = p := by
  cases p
  · exact ⟨.Pass, rfl⟩
  · exact ⟨.SatisfyThenRefuse, rfl⟩
  · exact ⟨.SatisfyThenJudge, rfl⟩
  · exact ⟨.Owed, rfl⟩

/-- One prerequisite, for every fact and flag. -/
theorem prerequisite_implements (f : guard.Fact) (s d o : Bool) :
    native.policy.prerequisite f s d o ⦃ p =>
      prereqOf p = Calculus.SitePolicy.prerequisite (factTri f) s d o ⦄ := by
  unfold native.policy.prerequisite
  cases f <;> cases s <;> cases d <;> cases o <;>
    simp [prereqOf, factTri, Calculus.SitePolicy.prerequisite]

/-- One requirement, as the host sees it. -/
def needOf : native.policy.Need → Calculus.SitePolicy.Need
  | .DeclaredSkill => .declaredSkill
  | .Other => .other

theorem needOf_onto (n : Calculus.SitePolicy.Need) : ∃ r, needOf r = n := by
  cases n
  · exact ⟨.DeclaredSkill, rfl⟩
  · exact ⟨.Other, rfl⟩

/-- One requirement, for every flag and fact. -/
theorem policy_need_implements (s : Bool) (f : guard.Fact) :
    native.policy.need s f ⦃ n => needOf n = Calculus.SitePolicy.need s (factTri f) ⦄ := by
  unfold native.policy.need
  cases s <;> cases f <;> simp [needOf, factTri, Calculus.SitePolicy.need]

theorem host_satisfiable_loop_spec (needs : Slice native.policy.Need) (all : Bool) :
    native.policy.host_satisfiable_loop needs all 0#usize ⦃ r =>
      r = (needs.val.map needOf).foldl Calculus.SitePolicy.allStep all ⦄ := by
  unfold native.policy.host_satisfiable_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => needs.val.length - p.2.val)
    (fun p : Bool × Usize => ((needs.val.drop p.2.val).map needOf).foldl
      Calculus.SitePolicy.allStep p.1 =
      (needs.val.map needOf).foldl Calculus.SitePolicy.allStep all)
  · rintro ⟨c, i⟩ inv
    unfold native.policy.host_satisfiable_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < needs.val.length := by scalar_tac
      step as ⟨row, hx⟩
      rw [List.drop_eq_getElem_cons hil, ← hx, List.map_cons, List.foldl_cons] at inv
      cases row <;> simp only <;> step as ⟨j, hj⟩ <;> refine ⟨?_, by scalar_tac⟩ <;>
        simpa [hj, needOf, Calculus.SitePolicy.allStep] using inv
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp

/-- Whether the host may satisfy a refusal, for every flag and need list. -/
theorem host_satisfiable_implements (clear : Bool) (needs : Slice native.policy.Need) :
    native.policy.host_satisfiable clear needs ⦃ b =>
      b = Calculus.SitePolicy.hostSatisfiable clear (needs.val.map needOf) ⦄ := by
  unfold native.policy.host_satisfiable
  cases clear
  · simp [Calculus.SitePolicy.hostSatisfiable]
  · simp only [ite_true]
    step as ⟨e, he⟩
    split
    · simp_all [Calculus.SitePolicy.hostSatisfiable]
    · step with host_satisfiable_loop_spec as ⟨r, hr⟩
      subst hr
      simp_all [Calculus.SitePolicy.hostSatisfiable]

/-- A ledger line, as freshness reads it. -/
def lineOf : guard.checkpoint.Line → Calculus.Checkpoint.Line
  | .Quiet => .quiet
  | .Write => .write
  | .Shell => .shell
  | .Publish => .publish
  | .Checkpoint => .checkpoint

theorem lineOf_onto (l : Calculus.Checkpoint.Line) : ∃ r, lineOf r = l := by
  cases l
  · exact ⟨.Quiet, rfl⟩
  · exact ⟨.Write, rfl⟩
  · exact ⟨.Shell, rfl⟩
  · exact ⟨.Publish, rfl⟩
  · exact ⟨.Checkpoint, rfl⟩

theorem checkpoint_loop_spec (lines : Slice guard.checkpoint.Line) (fresh : Bool) :
    guard.checkpoint.checkpoint_fresh_loop lines fresh 0#usize ⦃ r =>
      r = (lines.val.map lineOf).foldl Calculus.Checkpoint.step fresh ⦄ := by
  unfold guard.checkpoint.checkpoint_fresh_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => lines.val.length - p.2.val)
    (fun p : Bool × Usize => ((lines.val.drop p.2.val).map lineOf).foldl Calculus.Checkpoint.step p.1 =
      (lines.val.map lineOf).foldl Calculus.Checkpoint.step fresh)
  · rintro ⟨c, i⟩ inv
    unfold guard.checkpoint.checkpoint_fresh_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < lines.val.length := by scalar_tac
      step as ⟨row, hx⟩
      rw [List.drop_eq_getElem_cons hil, ← hx, List.map_cons, List.foldl_cons] at inv
      cases row <;> simp only <;> step as ⟨j, hj⟩ <;> refine ⟨?_, by scalar_tac⟩ <;>
        simpa [hj, lineOf, Calculus.Checkpoint.step] using inv
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp

/-- `checkpoint.fresh` over every ledger and every line list. -/
theorem checkpoint_fresh_implements (l : guard.require.Ledger) (lines : Slice guard.checkpoint.Line) :
    guard.checkpoint.checkpoint_fresh l lines ⦃ f =>
      factTri f = Calculus.Checkpoint.fresh (match l with | .Whole => true | _ => false)
        (lines.val.map lineOf) ⦄ := by
  unfold guard.checkpoint.checkpoint_fresh
  cases l
  case Whole =>
    simp only [Calculus.Checkpoint.fresh, ite_true]
    step with checkpoint_loop_spec as ⟨r, hr⟩
    subst hr
    split <;> simp_all [factTri]
  all_goals simp [factTri, Calculus.Checkpoint.fresh]

/-- A rule file's kind, as the calculus's kind of call. -/
def kindOf : rulescope.kind.Kind → Calculus.Kind
  | .Read => .fileRead
  | .Write => .fileWrite
  | .Shell => .shell
  | .Skill => .skill
  | .Spawn => .spawn
  | .Tool => .tool

theorem kindOf_injective (a b : rulescope.kind.Kind) : kindOf a = kindOf b ↔ a = b := by
  cases a <;> cases b <;> simp [kindOf]

/-- A kind's stable number. -/
def codeOf : rulescope.kind.Kind → U8
  | .Read => 0#u8
  | .Write => 1#u8
  | .Shell => 2#u8
  | .Skill => 3#u8
  | .Spawn => 4#u8
  | .Tool => 5#u8

theorem code_eq (k : rulescope.kind.Kind) : rulescope.kind.code k = ok (codeOf k) := by
  cases k <;> rfl

theorem codeOf_same (a b : rulescope.kind.Kind) : codeOf a = codeOf b ↔ a = b := by
  cases a <;> cases b <;> simp [codeOf] <;> decide

theorem kind_loop_spec (listed : Slice rulescope.kind.Kind) (k : rulescope.kind.Kind) :
    rulescope.kind.kind_fact_loop listed (codeOf k) 0#usize ⦃ f =>
      factTri f = Calculus.kindFact (listed.val.map kindOf) (some (kindOf k)) ⦄ := by
  unfold rulescope.kind.kind_fact_loop
  apply loop.spec_decr_nat (fun i : Usize => listed.val.length - i.val)
    (fun i : Usize => (kindOf k ∈ (listed.val.drop i.val).map kindOf) =
      (kindOf k ∈ listed.val.map kindOf))
  · intro i inv
    unfold rulescope.kind.kind_fact_loop.body
    by_cases hil : i.val < listed.val.length
    · have hl : i < Slice.len listed := by scalar_tac
      simp only [Slice.len] at hl
      simp only [hl, ite_true]
      step as ⟨x, hx⟩
      rw [List.drop_eq_getElem_cons hil, ← hx, List.map_cons] at inv
      simp only [code_eq, bind_ok]
      by_cases h : codeOf x = codeOf k
      · have e := (codeOf_same x k).mp h
        subst e
        simp only [ite_true, WP.spec_ok]
        have hm : kindOf x ∈ listed.val.map kindOf := by rw [← inv]; simp
        simp [factTri, Calculus.kindFact, hm]
      · simp only [h, ite_false]
        have hne : x ≠ k := fun e => h (by rw [e])
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        rw [hj, ← inv]
        have : kindOf x ≠ kindOf k := fun e => hne ((kindOf_injective x k).mp e)
        simp [Ne.symm this]
    · have hl : ¬ (i < Slice.len listed) := by scalar_tac
      simp only [Slice.len] at hl
      simp only [hl, ite_false, WP.spec_ok]
      rw [List.drop_of_length_le (by scalar_tac)] at inv
      have : kindOf k ∉ listed.val.map kindOf := by rw [← inv]; simp
      simp [factTri, Calculus.kindFact, this]
  · simp

/-- What a `kinds` key says of a reported kind, for every list. -/
theorem kind_fact_implements (listed : Slice rulescope.kind.Kind) (r : Option rulescope.kind.Kind) :
    rulescope.kind.kind_fact listed r ⦃ f =>
      factTri f = Calculus.kindFact (listed.val.map kindOf) (r.map kindOf) ⦄ := by
  unfold rulescope.kind.kind_fact
  cases r with
  | none => simp [factTri, Calculus.kindFact]
  | some k =>
    simp only [Option.map_some, code_eq, bind_ok]
    exact kind_loop_spec listed k

/-- Whether a rule judges a call under its `kinds` key, for every host. -/
theorem in_kind_scope_implements (keyed : Bool) (listed : Slice rulescope.kind.Kind)
    (r : Option rulescope.kind.Kind) :
    rulescope.kind.in_kind_scope keyed listed r ⦃ b =>
      b = Calculus.inKindScope keyed (listed.val.map kindOf) (r.map kindOf) ⦄ := by
  unfold rulescope.kind.in_kind_scope
  cases keyed
  · simp [guard.applies, Calculus.inKindScope, Calculus.Site.applies]
  · simp only [ite_true, Calculus.inKindScope]
    step with kind_fact_implements as ⟨f, hf⟩
    apply WP.spec_mono (applies_implements f .Unmet)
    intro b hb; rw [hb, hf]; rfl

end Writfold.Core.Conform
