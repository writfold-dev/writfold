import Calculus.Compact
import Extracted.WritfoldCore.Native.Compact

/-!
# Where a conversation may be cut (#457, #1597)

`native::compact::{cut_at, plan, before}` choose where a conversation is
cut, refuse a cut of items that are not grouped, one with a call open and
one whose owed rows do not fit, and say whether a cut is tried before a
request. Each is linked to `Calculus.Compact` for every conversation and
every number, and none fails. Reading the provider's items as kinds, and
the host's use of the plan, are tested, not proved.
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
  | .Parted => .parted

def compactBeforeOf : native.compact.Before → Calculus.Compact.Before
  | .Go => .go
  | .Cut s => .cut s

theorem compact_depth_append (a b : List Calculus.Compact.Item) (d : Nat) :
    Calculus.Compact.depth d (a ++ b)
      = Calculus.Compact.depth (Calculus.Compact.depth d a) b := by
  induction a generalizing d with
  | nil => simp [Calculus.Compact.depth]
  | cons x t ih => cases x <;> simp [Calculus.Compact.depth, ih]

theorem compact_after_spec («open» : Usize) (i : native.compact.Item)
    (h : «open».val < Usize.max) :
    native.compact.after «open» i ⦃ r =>
      r.val = Calculus.Compact.depth «open».val [compactItemOf i] ∧ r.val ≤ «open».val + 1 ⦄ := by
  unfold native.compact.after
  cases i
  · simp [compactItemOf, Calculus.Compact.depth]
  · simp [compactItemOf, Calculus.Compact.depth]
  · have hm : «open» < core.num.Usize.MAX := by scalar_tac
    simp only [hm, ite_true]
    step as ⟨j, hj⟩
    simp [compactItemOf, Calculus.Compact.depth, hj]
  · by_cases h0 : «open» > 0#usize
    · simp only [h0, ite_true]
      step as ⟨j, hj⟩
      simp only [compactItemOf, Calculus.Compact.depth]
      scalar_tac
    · have h0' : «open».val = 0 := by scalar_tac
      simp [h0, compactItemOf, Calculus.Compact.depth, h0']

theorem compact_after_total («open» : Usize) (i : native.compact.Item) :
    native.compact.after «open» i ⦃ _ => True ⦄ := by
  unfold native.compact.after
  cases i
  · simp
  · simp
  · by_cases hm : «open» < core.num.Usize.MAX
    · simp only [hm, ite_true]
      have : «open».val < Usize.max := by scalar_tac
      step as ⟨j, _⟩
    · simp [hm]
  · by_cases h0 : «open» > 0#usize
    · simp only [h0, ite_true]
      first
        | (simp; done)
        | step as ⟨j, _⟩
    · simp [h0]

theorem compact_orphan_spec («open» : Usize) (i : native.compact.Item) :
    native.compact.orphan «open» i ⦃ b =>
      b = true ↔ i = .Output ∧ «open».val = 0 ⦄ := by
  unfold native.compact.orphan
  cases i
  case Output =>
    simp only [WP.spec_ok, decide_eq_true_eq, true_and]
    constructor <;> intro _ <;> scalar_tac
  all_goals simp

theorem compact_open_calls_spec (items : Slice native.compact.Item) :
    native.compact.open_calls items ⦃ r =>
      r.map (·.val) =
        if Calculus.Compact.grouped 0 (items.val.map compactItemOf) = true
        then some (Calculus.Compact.depth 0 (items.val.map compactItemOf)) else none ⦄ := by
  unfold native.compact.open_calls native.compact.open_calls_loop
  apply loop.spec_decr_nat (fun s : Usize × Usize => items.val.length - s.1.val)
    (fun s : Usize × Usize => s.1.val ≤ items.val.length ∧ s.2.val ≤ s.1.val
      ∧ Calculus.Compact.grouped 0 (items.val.map compactItemOf)
        = Calculus.Compact.grouped s.2.val ((items.val.drop s.1.val).map compactItemOf)
      ∧ Calculus.Compact.depth 0 (items.val.map compactItemOf)
        = Calculus.Compact.depth s.2.val ((items.val.drop s.1.val).map compactItemOf))
  · rintro ⟨i, o⟩ ⟨hi, ho, hg, hd⟩
    dsimp only at hi ho hg hd
    unfold native.compact.open_calls_loop.body
    dsimp only
    have hlen : (Slice.len items).val = items.val.length := by simp [Slice.len]
    by_cases hlt : i < Slice.len items
    · have hil : i.val < items.val.length := by scalar_tac
      have hmax : o.val < Usize.max := by scalar_tac
      simp only [hlt, ite_true]
      step as ⟨item, hitem⟩
      rw [List.drop_eq_getElem_cons hil, ← hitem, List.map_cons] at hg hd
      step with compact_orphan_spec as ⟨b, hb⟩
      by_cases hbt : b = true
      · obtain ⟨hO, h0⟩ := hb.mp hbt
        simp only [hbt, ite_true, WP.spec_ok, Option.map_none]
        rw [hg, hO]
        simp [compactItemOf, Calculus.Compact.grouped, h0]
      · have hbf : b = false := Bool.eq_false_iff.mpr hbt
        have hout : item = .Output → 0 < o.val := fun h => by
          have : ¬ o.val = 0 := fun h0 => hbt (hb.mpr ⟨h, h0⟩)
          omega
        simp only [hbf, Bool.false_eq_true, ite_false]
        step with compact_after_spec as ⟨n, hn, hle⟩
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, by scalar_tac, ?_, ?_, by scalar_tac⟩
        · rw [hg, hj, hn]
          cases hc : item <;> simp [compactItemOf, Calculus.Compact.grouped,
            Calculus.Compact.depth]
          have := hout hc
          simp [this]
        · rw [hd, hj, hn]
          cases item <;> simp [compactItemOf, Calculus.Compact.depth]
    · have hge : items.val.length ≤ i.val := by scalar_tac
      simp only [hlt, ite_false, WP.spec_ok]
      rw [List.drop_of_length_le hge] at hg hd
      simp [hg, hd, Calculus.Compact.grouped, Calculus.Compact.depth]
  · simp

theorem compact_cut_at_spec (items : Slice native.compact.Item) (keep : Usize) :
    native.compact.cut_at items keep ⦃ r =>
      r.val = Calculus.Compact.cutAt (items.val.map compactItemOf) keep.val ⦄ := by
  unfold native.compact.cut_at
  have hlen : (Slice.len items).val = items.val.length := by simp [Slice.len]
  have walk : ∀ want : Usize,
      want.val = Calculus.Compact.want (items.val.map compactItemOf) keep.val →
      native.compact.cut_at_loop items want 0#usize 0#usize 0#usize ⦃ r =>
        r.val = Calculus.Compact.cutAt (items.val.map compactItemOf) keep.val ⦄ := by
    intro want hw
    have hwl : want.val ≤ items.val.length := by
      have := (Calculus.Compact.want_keeps (items.val.map compactItemOf) keep.val).1
      rw [hw]; simpa using this
    unfold native.compact.cut_at_loop
    apply loop.spec_decr_nat (fun s : Usize × Usize × Usize => want.val - s.1.val)
      (fun s : Usize × Usize × Usize => s.1.val ≤ want.val ∧ s.2.1.val ≤ s.1.val
        ∧ s.2.1.val = Calculus.Compact.depth 0 ((items.val.map compactItemOf).take s.1.val)
        ∧ s.2.2.val = Calculus.Compact.latest (items.val.map compactItemOf) s.1.val)
    · rintro ⟨i, o, l⟩ ⟨hi, ho, hd, hl⟩
      dsimp only at hi ho hd hl
      unfold native.compact.cut_at_loop.body
      dsimp only
      by_cases hlt : i < want
      · have hil : i.val < items.val.length := by scalar_tac
        have hmax : o.val < Usize.max := by scalar_tac
        simp only [hlt, ite_true]
        step as ⟨item, hitem⟩
        step with compact_after_spec as ⟨n, hn, hle⟩
        step as ⟨j, hj⟩
        have hml : i.val < (items.val.map compactItemOf).length := by simpa using hil
        have htake : (items.val.map compactItemOf).take (i.val + 1)
            = (items.val.map compactItemOf).take i.val ++ [compactItemOf item] := by
          rw [List.take_succ_eq_append_getElem hml]
          simp [← hitem]
        have hdepth : n.val
            = Calculus.Compact.depth 0 ((items.val.map compactItemOf).take (i.val + 1)) := by
          rw [htake, compact_depth_append, ← hd, hn]
        have hlatest : Calculus.Compact.latest (items.val.map compactItemOf) (i.val + 1)
            = if n.val = 0 then i.val + 1 else l.val := by
          simp [Calculus.Compact.latest, Calculus.Compact.whole, ← hdepth, ← hl]
        have hj' : j.val = i.val + 1 := by scalar_tac
        by_cases h0 : n = 0#usize
        · have h0' : n.val = 0 := by scalar_tac
          simp only [h0, ite_true, WP.spec_ok]
          refine ⟨by scalar_tac, by scalar_tac, ?_, ?_, by scalar_tac⟩
          · rw [hj', ← hdepth, h0']; simp
          · rw [hj', hlatest]; simp [h0']
        · have h0' : n.val ≠ 0 := fun h => h0 (by scalar_tac)
          simp only [h0, ite_false, WP.spec_ok]
          refine ⟨by scalar_tac, by scalar_tac, ?_, ?_, by scalar_tac⟩
          · rw [hj', hdepth]
          · rw [hj', hlatest]; simp [h0']
      · have he : i.val = want.val := by scalar_tac
        simp only [hlt, ite_false, WP.spec_ok]
        rw [hl, he, hw]
        rfl
    · simp [Calculus.Compact.depth, Calculus.Compact.latest]
  by_cases hk : keep < Slice.len items
  · have hk' : keep.val < items.val.length := by scalar_tac
    simp only [hk, ite_true]
    step as ⟨want, hw⟩
    exact walk want (by simp [Calculus.Compact.want, hk']; scalar_tac)
  · have hk' : ¬ keep.val < items.val.length := by scalar_tac
    simp only [hk, ite_false]
    refine WP.spec_bind (Pₘ := fun w : Usize => w = 0#usize) (by simp) (fun w hw => ?_)
    subst hw
    exact walk 0#usize (by simp [Calculus.Compact.want, hk'])

theorem compact_plan_spec (items : Slice native.compact.Item) (keep owed budget : Usize) :
    native.compact.plan items keep owed budget ⦃ r =>
      compactPlanOf r = Calculus.Compact.plan (items.val.map compactItemOf) keep.val owed.val
        budget.val ⦄ := by
  unfold native.compact.plan
  step with compact_open_calls_spec as ⟨o, ho⟩
  unfold Calculus.Compact.plan
  cases hg : Calculus.Compact.grouped 0 (items.val.map compactItemOf)
  · simp only [hg, Bool.false_eq_true, ite_false, Option.map_eq_none_iff] at ho
    subst ho
    simp [compactPlanOf]
  · simp only [hg, ite_true, Option.map_eq_some_iff] at ho
    obtain ⟨n, hn, hd⟩ := ho
    subst hn
    simp only [Bool.true_eq_false, ite_false, ← hd]
    by_cases h0 : n > 0#usize
    · have h0' : n.val ≠ 0 := by scalar_tac
      simp [h0, h0', compactPlanOf]
    · have h0' : n.val = 0 := by scalar_tac
      by_cases hb : owed > budget
      · have hb' : budget.val < owed.val := by scalar_tac
        simp [h0, h0', hb, hb', compactPlanOf]
      · have hb' : ¬ budget.val < owed.val := by scalar_tac
        simp only [h0, hb, ite_false]
        step with compact_cut_at_spec as ⟨i, hi⟩
        simp [compactPlanOf, h0', hb', hi]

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

theorem compact_reached_spec (reported added mark : U64) :
    native.compact.reached reported added mark ⦃ b =>
      b = (decide (0 < mark.val) && decide (mark.val ≤ reported.val + added.val)) ⦄ := by
  unfold native.compact.reached
  by_cases h : mark > 0#u64
  · have h' : 0 < mark.val := by scalar_tac
    simp only [h, ite_true]
    by_cases h2 : added >= mark
    · have h2' : mark.val ≤ reported.val + added.val := by scalar_tac
      simp [h2, h', h2']
    · simp only [h2, ite_false]
      step as ⟨i, hi⟩
      have h3 : (reported >= i) ↔ mark.val ≤ reported.val + added.val := by
        constructor <;> intro _ <;> scalar_tac
      simp [h', h3]
  · have h' : ¬ 0 < mark.val := by scalar_tac
    simp [h, h']

theorem compact_before_spec (reported added limit hard : U64) (since gap left : Usize) :
    native.compact.before reported added limit hard since gap left ⦃ r =>
      compactBeforeOf r = Calculus.Compact.before reported.val added.val limit.val hard.val
        since.val gap.val left.val ⦄ := by
  unfold native.compact.before Calculus.Compact.before
  by_cases h0 : left = 0#usize
  · have h0' : left.val = 0 := by scalar_tac
    simp [h0', h0, compactBeforeOf]
  · have h0' : left.val ≠ 0 := fun h => h0 (by scalar_tac)
    simp only [h0, h0', ite_false]
    have hs : (gap <= since) ↔ gap.val ≤ since.val := by scalar_tac
    have hr : decide (2#usize <= left) = decide (2 ≤ left.val) := by
      apply decide_eq_decide.mpr; constructor <;> intro _ <;> scalar_tac
    step with compact_reached_spec as ⟨b, hb⟩
    have ho : Calculus.Compact.over (reported.val + added.val) hard.val = b := by
      simp [Calculus.Compact.over, hb]
    rw [ho]
    cases b
    · simp only [Bool.false_eq_true, ite_false]
      step with compact_reached_spec as ⟨c, hc⟩
      have hd : Calculus.Compact.due (reported.val + added.val) limit.val = c := by
        simp [Calculus.Compact.due, hc]
      rw [hd]
      cases c
      · simp [compactBeforeOf]
      · by_cases hg : gap <= since
        · simp [hg, hs.mp hg, hr, compactBeforeOf]
        · have hg' : ¬ gap.val ≤ since.val := fun h => hg (hs.mpr h)
          simp [hg, hg', compactBeforeOf]
    · simp only [ite_true]
      by_cases hg : gap <= since
      · simp [hg, hs.mp hg, hr, compactBeforeOf]
      · have hg' : ¬ gap.val ≤ since.val := fun h => hg (hs.mpr h)
        simp [hg, hg', compactBeforeOf]

end Writfold.Core.Conform
