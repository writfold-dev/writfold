import Calculus.Compact
import Extracted.WritfoldCore.Native.Compact

/-!
# Where a conversation may be cut (#457)

`native::compact::{cut_at, plan}` choose where a conversation is cut and
refuse a cut mid-turn or one whose owed rows do not fit. Each is linked to
`Calculus.Compact` for every conversation and every number, and neither
fails. Reading the provider's items as kinds, and the engine's use of the
plan, are tested, not proved.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def compactItemOf : native.compact.Item → Calculus.Compact.Item
  | .Prompt => .prompt
  | .Said => .said
  | .Call => .call
  | .Output => .output

def compactPlanOf : native.compact.Plan → Calculus.Compact.Plan
  | .Cut n => .cut n.val
  | .Open => .open_
  | .Tiny => .tiny

theorem compact_is_output_spec (i : native.compact.Item) :
    native.compact.is_output i ⦃ b => b = true ↔ compactItemOf i = .output ⦄ := by
  cases i <;> simp [native.compact.is_output, compactItemOf]

theorem compact_cut_at_spec (items : Slice native.compact.Item) (keep : Usize) :
    native.compact.cut_at items keep ⦃ r =>
      r.val = Calculus.Compact.cutAt (items.val.map compactItemOf) keep.val ⦄ := by
  unfold native.compact.cut_at
  have hlen : (Slice.len items).val = items.val.length := by simp [Slice.len]
  have hml : (items.val.map compactItemOf).length = items.val.length := by simp
  unfold Calculus.Compact.cutAt Calculus.Compact.want
  rw [hml]
  by_cases hk : keep < Slice.len items
  · have hk' : keep.val < items.val.length := by scalar_tac
    simp only [hk, ite_true, hk']
    step as ⟨want, hw⟩
    have hw' : want.val = items.val.length - keep.val := by scalar_tac
    by_cases h0 : want > 0#usize
    · have h0' : 0 < want.val := by scalar_tac
      simp only [h0, ite_true]
      by_cases h1 : want < items.len
      · have h1' : want.val < items.val.length := by scalar_tac
        simp only [h1, ite_true]
        step as ⟨i, hi⟩
        step with compact_is_output_spec as ⟨b, hb⟩
        rw [← hw']
        have hget : (List.map compactItemOf items.val)[want.val]? = some (compactItemOf i) := by
          simp [List.getElem?_map, h1', ← hi]
        by_cases hbt : b = true
        · have ho : compactItemOf i = .output := hb.mp hbt
          simp only [hbt, ite_true]
          step as ⟨j, hj⟩
          simp [h0', hget, ho, hj]
        · have ho : ¬ compactItemOf i = .output := fun h => hbt (hb.mpr h)
          simp only [hbt, ite_false]
          simp [hget, ho]
      · have h1' : ¬ want.val < items.val.length := by scalar_tac
        simp only [h1, ite_false, WP.spec_ok]
        rw [← hw']
        have hget : (List.map compactItemOf items.val)[want.val]? = none := by
          simp [List.getElem?_map, h1']
        simp [hget]
    · have h0' : ¬ 0 < want.val := by scalar_tac
      simp only [h0, ite_false, WP.spec_ok]
      rw [← hw']
      simp [h0']
  · have hk' : ¬ keep.val < items.val.length := by scalar_tac
    simp only [hk, ite_false, hk']
    simp

theorem compact_plan_spec (items : Slice native.compact.Item) (keep owed budget : Usize)
    (op : Bool) :
    native.compact.plan items keep owed budget op ⦃ r =>
      compactPlanOf r = Calculus.Compact.plan (items.val.map compactItemOf) keep.val owed.val
        budget.val op ⦄ := by
  unfold native.compact.plan
  by_cases ho : op = true
  · simp [ho, WP.spec_ok, compactPlanOf, Calculus.Compact.plan]
  · have ho' : op = false := by simpa using ho
    subst ho'
    by_cases hb : owed > budget
    · simp [hb, WP.spec_ok, compactPlanOf, Calculus.Compact.plan]
      scalar_tac
    · have hb' : ¬ budget.val < owed.val := by scalar_tac
      simp only [hb, ite_false, Bool.false_eq_true]
      step with compact_cut_at_spec as ⟨i, hi⟩
      simp [compactPlanOf, Calculus.Compact.plan, hb', hi]

theorem compact_due_spec (context limit : U64) :
    native.compact.due context limit ⦃ b =>
      b = Calculus.Compact.due context.val limit.val ⦄ := by
  unfold native.compact.due
  by_cases h : limit > 0#u64
  · have h' : 0 < limit.val := by scalar_tac
    simp only [h, ite_true]
    by_cases h2 : context >= limit
    · have h2' : limit.val ≤ context.val := by scalar_tac
      simp [h2, WP.spec_ok, Calculus.Compact.due, h', h2']
    · have h2' : ¬ limit.val ≤ context.val := by scalar_tac
      simp [h2, WP.spec_ok, Calculus.Compact.due, h2']
  · have h' : ¬ 0 < limit.val := by scalar_tac
    simp [h, WP.spec_ok, Calculus.Compact.due, h']

end Writfold.Core.Conform
