import Extracted.WritfoldCore.Flow
import Writfold.Guard
import Writfold.Passage
import Calculus.Flow

/-!
# A flow row compiled to a rule (#710)

Theorems over the Aeneas translation of `writfold_core::flow`
(`docs/rfcs/2026-12-19-flows.md`): one row to one rule, and what a compiled
rule decides.

- `copied_spec`: the scope keys and the requirements are copied as they are.
- `act_of_spec`: a stop row blocks; a `before` row asks only when it says so.
- `row_rule_spec`: the compile is `Calculus.Flow.rowRule`.
- `rule_decision_spec`: a compiled rule that matched passes exactly when
  every requirement is met.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Flow

def placeOf : flow.Place → Calculus.Flow.Place
  | .Before => .before
  | .Stop => .stop

def sayOf : flow.Say → Calculus.Flow.Say
  | .Default => .default
  | .Deny => .deny
  | .Ask => .ask

def actOf : flow.Act → Calculus.Flow.Act
  | .Deny => .deny
  | .Ask => .ask
  | .Block => .block

def modeOf : guard.Mode → Calculus.Flow.Mode
  | .Enforce => .enforce
  | .Audit => .audit

/-- The calculus's rule. -/
def ruleOf (r : flow.Rule) : Calculus.Flow.Rule :=
  { place := placeOf r.place, act := actOf r.act, agents := r.agents, mode := modeOf r.mode
    bound := r.«until».map (·.val), scope := r.scope.val.map (·.val)
    require := r.require.val.map (·.val) }

theorem copied_loop_spec (src : Slice U32) (out : alloc.vec.Vec U32) (i : Usize)
    (hi : i.val ≤ src.val.length) (hout : out.val = src.val.take i.val)
    (hlen : out.val.length ≤ i.val) :
    flow.copied_loop src out i ⦃ r => r.val = src.val ⦄ := by
  unfold flow.copied_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec U32 × Usize => src.val.length - p.2.val)
    (fun p : alloc.vec.Vec U32 × Usize => p.2.val ≤ src.val.length ∧
      p.1.val = src.val.take p.2.val ∧ p.1.val.length ≤ p.2.val)
  · intro ⟨out, i⟩ ⟨hi, hout, hlen⟩
    dsimp only at hi hout hlen
    unfold flow.copied_loop.body
    dsimp only
    split
    · rename_i hlt
      have hil : i.val < src.val.length := by scalar_tac
      step as ⟨ x, hx ⟩
      have hmax : out.val.length < Usize.max := by scalar_tac
      apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hmax)
      intro out1 hout1
      step as ⟨ i2, hi2 ⟩
      have hi2' : i2.val = i.val + 1 := by scalar_tac
      refine ⟨by scalar_tac, ?_, by simp [hout1]; scalar_tac, by scalar_tac⟩
      rw [hout1, hout, hi2', List.take_succ]
      simp [List.getElem?_eq_getElem hil, hx]
    · rename_i hge
      have : i.val = src.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout, hlen⟩

/-- The scope keys and the requirements are copied as they are. -/
theorem copied_spec (src : Slice U32) :
    flow.copied src ⦃ r => r.val = src.val ⦄ := by
  unfold flow.copied
  exact copied_loop_spec src (alloc.vec.Vec.new U32) 0#usize (by simp)
    (by simp [alloc.vec.Vec.new]) (by simp [alloc.vec.Vec.new])

/-- A stop row blocks; a `before` row asks only when it says so. -/
theorem act_of_spec (p : flow.Place) (s : flow.Say) :
    flow.act_of p s ⦃ a => actOf a = Calculus.Flow.actOf (placeOf p) (sayOf s) ⦄ := by
  unfold flow.act_of
  cases p <;> cases s <;> simp [WP.spec_ok, actOf, Calculus.Flow.actOf, placeOf, sayOf]

/-- What a compiled rule that matched decides, as the calculus has it. -/
def decisionOf : guard.Decision → Calculus.Decision
  | .Pass => .pass
  | .Ask => .ask
  | .Deny => .deny

theorem rule_decision_spec (rule : flow.Rule) (matched : Bool) (facts : Slice guard.Fact) :
    flow.rule_decision rule matched facts ⦃ d =>
      decisionOf d = Calculus.Flow.ruleDecision (ruleOf rule) matched
        (facts.val.all Writfold.Core.Guard.metF) ⦄ := by
  unfold flow.rule_decision
  by_cases hm : matched = true
  · simp only [hm, Bool.not_true, Bool.false_or, if_true, ite_true, Bool.false_eq_true, if_false, ite_false, ↓reduceIte]
    step with Writfold.Core.Passage.all_met_all as ⟨ b, hb ⟩
    subst hb
    cases hall : facts.val.all Writfold.Core.Guard.metF
    · simp only [Bool.false_eq_true, if_false]
      cases hact : rule.act <;>
        simp [WP.spec_ok, decisionOf, Calculus.Flow.ruleDecision, ruleOf, actOf, hact, Bool.not_true]
    · simp [WP.spec_ok, decisionOf, Calculus.Flow.ruleDecision]
  · have : matched = false := by simpa using hm
    subst this
    simp [WP.spec_ok, decisionOf, Calculus.Flow.ruleDecision]

/-- The row the translation's arguments make, in the calculus. -/
def rowOf (place : flow.Place) (say : flow.Say) (agents : Bool) (scope require : Slice U32)
    (audited : Bool) (bound : Option U32) : Calculus.Flow.Row :=
  { place := placeOf place, say := sayOf say, agents := agents
    scope := scope.val.map (·.val), require := require.val.map (·.val)
    audited := audited, bound := bound.map (·.val) }

/-- The compile is `Calculus.Flow.rowRule`. -/
theorem row_rule_spec (place : flow.Place) (say : flow.Say) (agents : Bool)
    (scope require : Slice U32) (audited : Bool) (bound : Option U32)
    (hs : scope.val.length + 1 < Usize.max) (hr : require.val.length + 1 < Usize.max) :
    flow.row_rule place say agents scope require audited bound ⦃ r =>
      r.map ruleOf = Calculus.Flow.rowRule (rowOf place say agents scope require audited bound) ⦄ := by
  unfold flow.row_rule
  step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
  have hE : (e = true) ↔ (require.val = []) := by
    rw [he]; simp [Slice.length]
  by_cases h0 : e = true
  · simp [h0, WP.spec_ok, Calculus.Flow.rowRule, rowOf, hE.mp h0]
  · have hne : require.val ≠ [] := fun h => h0 (hE.mpr h)
    have hne' : require.val.map (·.val) ≠ [] := by simpa using hne
    simp only [h0, if_false, Bool.false_eq_true]
    cases place <;> cases agents <;> cases audited <;> cases bound <;>
      simp [Calculus.Flow.rowRule, rowOf, hne', placeOf, sayOf]
    all_goals
      step with copied_spec as ⟨ s1, hs1 ⟩
      step with copied_spec as ⟨ s2, hs2 ⟩
      step with act_of_spec as ⟨ a, ha ⟩
      refine ⟨_, rfl, ?_⟩
      simp [ruleOf, placeOf, modeOf, hs1, hs2, ha, Calculus.Flow.actOf, placeOf, sayOf]

end Writfold.Core.Flow