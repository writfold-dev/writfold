import Calculus.Compact
import Extracted.WritfoldCore.Native.Compact

/-!
# Where a conversation may be cut (#457, #1597)

`native::compact::{cut_at, plan, due, before}` choose the latest whole cut
point over groups of calls, refuse ungrouped/open/tiny histories, decide
whether compaction is due, and decide whether to try a cut before a turn's
next request. Each is linked to `Calculus.Compact` for every conversation
and every number, and none fails.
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

private theorem depth_append (a b : List Calculus.Compact.Item) (d : Nat) :
    Calculus.Compact.depth d (a ++ b) =
      Calculus.Compact.depth (Calculus.Compact.depth d a) b := by
  induction a generalizing d with
  | nil => rfl
  | cons x t ih => cases x <;> simp [Calculus.Compact.depth, ih]

private theorem take_succ_eq_append (l : List Calculus.Compact.Item) (k : Nat)
    (hk : k < l.length) :
    l.take (k + 1) = l.take k ++ [l[k]] := by
  rw [List.take_add_one, List.getElem?_eq_getElem hk]
  simp

private theorem latest_step_zero (l : List Calculus.Compact.Item) (k : Nat)
    (h : Calculus.Compact.depth 0 (l.take (k + 1)) = 0) :
    Calculus.Compact.latest l (k + 1) = k + 1 := by
  unfold Calculus.Compact.latest Calculus.Compact.whole
  simp [h]

private theorem latest_step_nonzero (l : List Calculus.Compact.Item) (k : Nat)
    (h : Calculus.Compact.depth 0 (l.take (k + 1)) ≠ 0) :
    Calculus.Compact.latest l (k + 1) = Calculus.Compact.latest l k := by
  conv_lhs => unfold Calculus.Compact.latest
  simp [Calculus.Compact.whole, h]

theorem compact_cut_at_loop_spec (items : Slice native.compact.Item) (want i op last : Usize)
    (hw : want.val ≤ items.val.length)
    (hi : i.val ≤ want.val)
    (hop : op.val = Calculus.Compact.depth 0 ((items.val.map compactItemOf).take i.val))
    (hle : op.val ≤ i.val)
    (hlast : last.val = Calculus.Compact.latest (items.val.map compactItemOf) i.val) :
    native.compact.cut_at_loop items want i op last ⦃ r =>
      r.val = Calculus.Compact.latest (items.val.map compactItemOf) want.val ⦄ := by
  set l := items.val.map compactItemOf
  have hl_len : l.length = items.val.length := by simp [l]
  unfold native.compact.cut_at_loop
  apply loop.spec_decr_nat
    (fun s : Usize × Usize × Usize => want.val - s.1.val)
    (fun s : Usize × Usize × Usize =>
      s.1.val ≤ want.val ∧
      s.2.1.val = Calculus.Compact.depth 0 (l.take s.1.val) ∧
      s.2.1.val ≤ s.1.val ∧
      s.2.2.val = Calculus.Compact.latest l s.1.val)
  · rintro ⟨k, o, la⟩ ⟨hk, ho, hole, hla⟩
    unfold native.compact.cut_at_loop.body
    dsimp only at hk ho hole hla ⊢
    by_cases hlt : k < want
    · have hkv : k.val < want.val := by scalar_tac
      have hkl : k.val < items.val.length := by omega
      have hkl' : k.val < l.length := by omega
      have htake : l.take (k.val + 1) = l.take k.val ++ [l[k.val]] :=
        take_succ_eq_append l k.val hkl'
      simp only [hlt, ite_true]
      step as ⟨it, hit⟩
      have hlk : l[k.val] = compactItemOf it := by simp [l, hit]
      have hdep_step : Calculus.Compact.depth 0 (l.take (k.val + 1)) =
          Calculus.Compact.depth o.val [compactItemOf it] := by
        rw [htake, depth_append, ← ho, hlk]
      cases it with
      | Prompt =>
        dsimp only; simp only [Std.bind_ok]
        step as ⟨k1, hk1⟩
        have hk1v : k1.val = k.val + 1 := by scalar_tac
        have hdep : o.val = Calculus.Compact.depth 0 (l.take (k.val + 1)) := by
          simpa [compactItemOf, Calculus.Compact.depth] using hdep_step.symm
        split
        · rename_i hz
          have hzv : o.val = 0 := by rw [hz]; rfl
          rw [WP.spec_ok]; dsimp only
          refine ⟨by omega, ?_, by omega, ?_, by omega⟩
          · rw [hk1v]; exact hdep
          · rw [hk1v, latest_step_zero l k.val (by rw [← hdep, hzv])]
        · rename_i hz
          have hzv : o.val ≠ 0 := fun h => hz (by clear ho hdep; scalar_tac)
          rw [WP.spec_ok]; dsimp only
          refine ⟨by omega, ?_, by omega, ?_, by omega⟩
          · rw [hk1v]; exact hdep
          · rw [hk1v, latest_step_nonzero l k.val (by rw [← hdep]; exact hzv), hla]
      | Said =>
        dsimp only; simp only [Std.bind_ok]
        step as ⟨k1, hk1⟩
        have hk1v : k1.val = k.val + 1 := by scalar_tac
        have hdep : o.val = Calculus.Compact.depth 0 (l.take (k.val + 1)) := by
          simpa [compactItemOf, Calculus.Compact.depth] using hdep_step.symm
        split
        · rename_i hz
          have hzv : o.val = 0 := by rw [hz]; rfl
          rw [WP.spec_ok]; dsimp only
          refine ⟨by omega, ?_, by omega, ?_, by omega⟩
          · rw [hk1v]; exact hdep
          · rw [hk1v, latest_step_zero l k.val (by rw [← hdep, hzv])]
        · rename_i hz
          have hzv : o.val ≠ 0 := fun h => hz (by clear ho hdep; scalar_tac)
          rw [WP.spec_ok]; dsimp only
          refine ⟨by omega, ?_, by omega, ?_, by omega⟩
          · rw [hk1v]; exact hdep
          · rw [hk1v, latest_step_nonzero l k.val (by rw [← hdep]; exact hzv), hla]
      | Call =>
        have ho_bound : o.val + 1 ≤ Usize.max := by scalar_tac
        step as ⟨o1, ho1⟩
        step as ⟨k1, hk1⟩
        have ho1v : o1.val = o.val + 1 := by scalar_tac
        have hk1v : k1.val = k.val + 1 := by scalar_tac
        have hdep : o1.val = Calculus.Compact.depth 0 (l.take (k.val + 1)) := by
          simpa [compactItemOf, Calculus.Compact.depth, ho1v] using hdep_step.symm
        split
        · rename_i hz; exfalso; scalar_tac
        · rw [WP.spec_ok]; dsimp only
          refine ⟨by omega, ?_, by omega, ?_, by omega⟩
          · rw [hk1v]; exact hdep
          · rw [hk1v, latest_step_nonzero l k.val (by rw [← hdep]; omega), hla]
      | Output =>
        by_cases hpos : o > 0#usize
        · have hposv : 0 < o.val := by scalar_tac
          simp only [hpos, ite_true]
          step as ⟨o1, ho1⟩
          step as ⟨k1, hk1⟩
          have ho1v : o1.val = o.val - 1 := by scalar_tac
          have hk1v : k1.val = k.val + 1 := by scalar_tac
          have hdep : o1.val = Calculus.Compact.depth 0 (l.take (k.val + 1)) := by
            simpa [compactItemOf, Calculus.Compact.depth, ho1v] using hdep_step.symm
          split
          · rename_i hz
            have hzv : o1.val = 0 := by scalar_tac
            rw [WP.spec_ok]; dsimp only
            refine ⟨by omega, ?_, by omega, ?_, by omega⟩
            · rw [hk1v]; exact hdep
            · rw [hk1v, latest_step_zero l k.val (by rw [← hdep, hzv])]
          · rename_i hz
            have hzv : o1.val ≠ 0 := by scalar_tac
            rw [WP.spec_ok]; dsimp only
            refine ⟨by omega, ?_, by omega, ?_, by omega⟩
            · rw [hk1v]; exact hdep
            · rw [hk1v, latest_step_nonzero l k.val (by rw [← hdep]; exact hzv), hla]
        · have hposv : o.val = 0 := by scalar_tac
          simp only [hpos, ite_false]
          step as ⟨k1, hk1⟩
          have hk1v : k1.val = k.val + 1 := by scalar_tac
          have hdep : o.val = Calculus.Compact.depth 0 (l.take (k.val + 1)) := by
            simpa [compactItemOf, Calculus.Compact.depth, hposv] using hdep_step.symm
          split
          · rw [WP.spec_ok]; dsimp only
            refine ⟨by omega, ?_, by omega, ?_, by omega⟩
            · rw [hk1v]; exact hdep
            · rw [hk1v, latest_step_zero l k.val (by rw [← hdep, hposv])]
          · rename_i hz; exfalso; scalar_tac
    · have hkeq : k.val = want.val := by scalar_tac
      simp only [hlt, ite_false, WP.spec_ok]
      rw [hla, hkeq]
  · exact ⟨hi, hop, hle, hlast⟩

theorem compact_cut_at_spec (items : Slice native.compact.Item) (keep : Usize) :
    native.compact.cut_at items keep ⦃ r =>
      r.val = Calculus.Compact.cutAt (items.val.map compactItemOf) keep.val ⦄ := by
  unfold native.compact.cut_at
  have hml : (items.val.map compactItemOf).length = items.val.length := by simp
  by_cases hk : keep < Slice.len items
  · have hk' : keep.val < items.val.length := by scalar_tac
    simp only [hk, ite_true]
    step as ⟨want, hwant⟩
    have hwv : want.val = items.val.length - keep.val := by scalar_tac
    apply WP.spec_mono (compact_cut_at_loop_spec items want 0#usize 0#usize 0#usize
      (by omega) (Nat.zero_le _) rfl (Nat.le_refl _) rfl)
    intro r hr
    simpa [Calculus.Compact.cutAt, Calculus.Compact.want, hml, hk', hwv] using hr
  · have hk' : ¬ keep.val < items.val.length := by scalar_tac
    simp only [hk, ite_false]
    step with compact_cut_at_loop_spec items 0#usize 0#usize 0#usize 0#usize
      (Nat.zero_le _) (Nat.zero_le _) rfl (Nat.le_refl _) rfl as ⟨r, hr⟩
    simpa [Calculus.Compact.cutAt, Calculus.Compact.want, hml, hk'] using hr

theorem compact_plan_loop_spec (items : Slice native.compact.Item)
    (keep owed budget len i op : Usize)
    (hlen : len.val = items.val.length)
    (hi : i.val ≤ items.val.length)
    (hop : op.val = Calculus.Compact.depth 0 ((items.val.map compactItemOf).take i.val))
    (hle : op.val ≤ i.val)
    (hg : Calculus.Compact.grouped 0 ((items.val.map compactItemOf).take i.val) = true) :
    native.compact.plan_loop items keep owed budget len i op ⦃ r =>
      compactPlanOf r = Calculus.Compact.plan (items.val.map compactItemOf)
        keep.val owed.val budget.val ⦄ := by
  set l := items.val.map compactItemOf
  have hl_len : l.length = items.val.length := by simp [l]
  unfold native.compact.plan_loop
  apply loop.spec_decr_nat
    (fun s : Usize × Usize => items.val.length - s.1.val)
    (fun s : Usize × Usize =>
      s.1.val ≤ items.val.length ∧
      s.2.val = Calculus.Compact.depth 0 (l.take s.1.val) ∧
      s.2.val ≤ s.1.val ∧
      Calculus.Compact.grouped 0 (l.take s.1.val) = true)
  · rintro ⟨k, o⟩ ⟨hk, ho, hole, hgk⟩
    unfold native.compact.plan_loop.body
    dsimp only at hk ho hole hgk ⊢
    by_cases hlt : k < len
    · have hkv : k.val < items.val.length := by scalar_tac
      have hkl : k.val < l.length := by omega
      have htake : l.take (k.val + 1) = l.take k.val ++ [l[k.val]] :=
        take_succ_eq_append l k.val hkl
      simp only [hlt, ite_true]
      step as ⟨it, hit⟩
      have hlk : l[k.val] = compactItemOf it := by simp [l, hit]
      have hdep_step : Calculus.Compact.depth 0 (l.take (k.val + 1)) =
          Calculus.Compact.depth o.val [compactItemOf it] := by
        rw [htake, depth_append, ← ho, hlk]
      have hgrp_step : Calculus.Compact.grouped 0 (l.take (k.val + 1)) =
          Calculus.Compact.grouped o.val [compactItemOf it] := by
        rw [htake, Calculus.Compact.grouped_append, hgk, ← ho, hlk]
        simp
      cases it with
      | Prompt =>
        step as ⟨k1, hk1⟩
        have hk1v : k1.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega, ?_, by omega⟩
        · rw [hk1v]; simpa [compactItemOf, Calculus.Compact.depth] using hdep_step.symm
        · rw [hk1v]; simpa [compactItemOf, Calculus.Compact.grouped] using hgrp_step
      | Said =>
        step as ⟨k1, hk1⟩
        have hk1v : k1.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega, ?_, by omega⟩
        · rw [hk1v]; simpa [compactItemOf, Calculus.Compact.depth] using hdep_step.symm
        · rw [hk1v]; simpa [compactItemOf, Calculus.Compact.grouped] using hgrp_step
      | Call =>
        have ho_bound : o.val + 1 ≤ Usize.max := by scalar_tac
        step as ⟨o1, ho1⟩
        step as ⟨k1, hk1⟩
        have ho1v : o1.val = o.val + 1 := by scalar_tac
        have hk1v : k1.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega, ?_, by omega⟩
        · rw [hk1v]; simpa [compactItemOf, Calculus.Compact.depth, ho1v] using hdep_step.symm
        · rw [hk1v]; simpa [compactItemOf, Calculus.Compact.grouped] using hgrp_step
      | Output =>
        dsimp only
        split
        · rename_i hz
          have hzv : o.val = 0 := by scalar_tac
          rw [WP.spec_ok]
          have hfalse : Calculus.Compact.grouped 0 (l.take (k.val + 1)) = false := by
            simpa [compactItemOf, Calculus.Compact.grouped, hzv] using hgrp_step
          have hgl : Calculus.Compact.grouped 0 l = false := by
            rw [← List.take_append_drop (k.val + 1) l, Calculus.Compact.grouped_append, hfalse]
            rfl
          simp [compactPlanOf, Calculus.Compact.plan, hgl]
        · rename_i hz
          have hzv : 0 < o.val := by scalar_tac
          step as ⟨o1, ho1⟩
          step as ⟨k1, hk1⟩
          have ho1v : o1.val = o.val - 1 := by scalar_tac
          have hk1v : k1.val = k.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, by omega, ?_, by omega⟩
          · rw [hk1v]; simpa [compactItemOf, Calculus.Compact.depth, ho1v] using hdep_step.symm
          · rw [hk1v]; simpa [compactItemOf, Calculus.Compact.grouped, hzv] using hgrp_step
    · have hkeq : k.val = items.val.length := by scalar_tac
      have htake_all : l.take k.val = l := by rw [hkeq, ← hl_len, List.take_length]
      rw [htake_all] at ho hgk
      simp only [hlt, ite_false]
      split
      · rename_i hop_nz
        have hnz : Calculus.Compact.depth 0 l ≠ 0 := by scalar_tac
        rw [WP.spec_ok]
        simp [compactPlanOf, Calculus.Compact.plan, hgk, hnz]
      · rename_i hop_z
        have hz : Calculus.Compact.depth 0 l = 0 := by scalar_tac
        split
        · rename_i hb
          have hbv : budget.val < owed.val := by scalar_tac
          rw [WP.spec_ok]
          simp [compactPlanOf, Calculus.Compact.plan, hgk, hz, hbv]
        · rename_i hb
          have hbv : ¬ budget.val < owed.val := by scalar_tac
          step with compact_cut_at_spec items keep as ⟨c, hc⟩
          simp [compactPlanOf, Calculus.Compact.plan, hgk, hz, hbv, hc, l]
  · exact ⟨hi, hop, hle, hg⟩

theorem compact_plan_spec (items : Slice native.compact.Item) (keep owed budget : Usize) :
    native.compact.plan items keep owed budget ⦃ r =>
      compactPlanOf r = Calculus.Compact.plan (items.val.map compactItemOf)
        keep.val owed.val budget.val ⦄ := by
  unfold native.compact.plan
  exact compact_plan_loop_spec items keep owed budget (Slice.len items) 0#usize 0#usize
    (by simp [Slice.len]) (Nat.zero_le _) rfl (Nat.le_refl _) rfl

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

theorem compact_before_spec (reported added limit hard since gap left : U64) :
    native.compact.before reported added limit hard since gap left ⦃ r =>
      compactBeforeOf r = Calculus.Compact.before reported.val added.val limit.val hard.val
        since.val gap.val left.val ⦄ := by
  unfold native.compact.before
  split
  · rename_i hl
    have hlv : left.val = 0 := by scalar_tac
    simp [hlv, WP.spec_ok, compactBeforeOf, Calculus.Compact.before]
  · rename_i hl
    have hlv : left.val ≠ 0 := by scalar_tac
    have hmax : core.num.U64.MAX.val = 18446744073709551615 := by
      simp [core.num.U64.MAX, U64.rMax]
    have hsub_ok : reported.val ≤ core.num.U64.MAX.val := by
      have : reported.val ≤ 18446744073709551615 := by scalar_tac
      omega
    step as ⟨rem, hrem⟩
    have hremv : rem.val = 18446744073709551615 - reported.val := by
      simp [U64.rMax] at hrem; omega
    have htot_step :
        (if added > rem then ok core.num.U64.MAX else reported + added) ⦃ total =>
          ∀ m : U64, (m.val ≤ total.val) ↔ (m.val ≤ reported.val + added.val) ⦄ := by
      split
      · rename_i hov
        have hovv : reported.val + added.val > 18446744073709551615 := by scalar_tac
        rw [WP.spec_ok]
        intro m
        have hm : m.val ≤ 18446744073709551615 := by scalar_tac
        omega
      · rename_i hov
        have hovv : reported.val + added.val ≤ 18446744073709551615 := by scalar_tac
        have hovv' : reported.val + added.val ≤ U64.max := by scalar_tac
        step as ⟨t, ht⟩
        omega
    step with htot_step as ⟨total, htot_le⟩
    step with compact_due_spec total hard as ⟨bh, hbh⟩
    have hbh' : bh = Calculus.Compact.over (reported.val + added.val) hard.val := by
      rw [hbh]
      unfold Calculus.Compact.due Calculus.Compact.over
      have := htot_le hard
      by_cases h1 : 0 < hard.val <;> by_cases h2 : hard.val ≤ total.val <;> simp_all
    cases bh
    · simp only [Bool.false_eq_true, ite_false]
      step with compact_due_spec total limit as ⟨bl, hbl⟩
      have hbl' : bl = Calculus.Compact.due (reported.val + added.val) limit.val := by
        rw [hbl]
        unfold Calculus.Compact.due
        have := htot_le limit
        by_cases h1 : 0 < limit.val <;> by_cases h2 : limit.val ≤ total.val <;> simp_all
      cases bl
      · simp only [Bool.false_eq_true, ite_false, WP.spec_ok]
        simp [compactBeforeOf, Calculus.Compact.before, hlv, ← hbh', ← hbl']
      · simp only [ite_true]
        split
        · rename_i hsg
          have hsgv : gap.val ≤ since.val := by scalar_tac
          rw [WP.spec_ok]
          by_cases hl2 : left >= 2#u64
          · have hl2v : 2 ≤ left.val := by scalar_tac
            simp [hl2, compactBeforeOf, Calculus.Compact.before, hlv, ← hbh', ← hbl', hsgv, hl2v]
          · have hl2v : ¬ 2 ≤ left.val := by scalar_tac
            simp [hl2, compactBeforeOf, Calculus.Compact.before, hlv, ← hbh', ← hbl', hsgv, hl2v]
        · rename_i hsg
          have hsgv : ¬ gap.val ≤ since.val := by scalar_tac
          rw [WP.spec_ok]
          simp [compactBeforeOf, Calculus.Compact.before, hlv, ← hbh', ← hbl', hsgv]
    · simp only [ite_true]
      split
      · rename_i hsg
        have hsgv : gap.val ≤ since.val := by scalar_tac
        rw [WP.spec_ok]
        by_cases hl2 : left >= 2#u64
        · have hl2v : 2 ≤ left.val := by scalar_tac
          simp [hl2, compactBeforeOf, Calculus.Compact.before, hlv, ← hbh', hsgv, hl2v]
        · have hl2v : ¬ 2 ≤ left.val := by scalar_tac
          simp [hl2, compactBeforeOf, Calculus.Compact.before, hlv, ← hbh', hsgv, hl2v]
      · rename_i hsg
        have hsgv : ¬ gap.val ≤ since.val := by scalar_tac
        rw [WP.spec_ok]
        simp [compactBeforeOf, Calculus.Compact.before, hlv, ← hbh', hsgv]

end Writfold.Core.Conform
