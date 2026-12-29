import Extracted.WritfoldCore.Rule.Reach
import Writfold.Conform.RuleBase

/-!
# Conformance for `writfold_core::rule::reach` (`reach` and `reach_back`, #1758)

Connects the dense boolean relaxation kernels `rule.reach.reach` and
`rule.reach.reach_back` to `Calculus.Rule.reachT` and `Calculus.Rule.reachBackFuel`
(`reach_computes`, `reach_back_computes`).
-/

namespace Writfold.Core.Conform

open Aeneas Aeneas.Std writfold_core

private theorem getElem_idx_eq {α : Type} {l : List α} {i j : Nat}
    (h : i = j) (hi : i < l.length) : l[i] = l[j]'(h ▸ hi) := by
  subst h; rfl

/-- Boolean edge predicate matching `rule.reach.edge_ok`. -/
def edgePred (must : Bool) (t : Calculus.Tri) : Bool :=
  if must then decide (t = .yes) else decide (t ≠ .no)

theorem rule_edge_ok_spec (val : guard.Fact) (must : Bool) :
    rule.reach.edge_ok val must ⦃ b => b = edgePred must (ruleFactOf val) ⦄ := by
  cases must <;> cases val <;> simp [rule.reach.edge_ok, WP.spec_ok, edgePred, ruleFactOf]

theorem rule_init_fwd_loop_spec (n : Usize) (fromX : Slice guard.Fact) (must : Bool)
    (out : alloc.vec.Vec Bool) (j : Usize)
    (hj : j.val ≤ n.val) (hn : n.val ≤ fromX.val.length)
    (hout : out.val = (fromX.val.take j.val).map (fun f => edgePred must (ruleFactOf f))) :
    rule.reach.init_fwd_loop n fromX must out j ⦃ res =>
      res.val = (fromX.val.take n.val).map (fun f => edgePred must (ruleFactOf f)) ⦄ := by
  unfold rule.reach.init_fwd_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec Bool × Usize => n.val - x.2.val)
    (fun x : alloc.vec.Vec Bool × Usize => x.2.val ≤ n.val ∧
      x.1.val = (fromX.val.take x.2.val).map (fun f => edgePred must (ruleFactOf f)))
  · rintro ⟨acc, k⟩ ⟨hk, hacc⟩
    dsimp only at hk hacc
    unfold rule.reach.init_fwd_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < fromX.val.length := by scalar_tac
      have hltf : k < fromX.len := by scalar_tac
      simp only [hltf, ↓reduceIte]
      have hal : acc.val.length = k.val := by
        rw [hacc]; simp [Nat.min_eq_left (Nat.le_of_lt hkl)]
      step as ⟨f, hf⟩
      step with rule_edge_ok_spec as ⟨b, hb⟩
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      have hk1 : k'.val = k.val + 1 := by scalar_tac
      rw [hacc', hacc, hk1, List.take_succ_eq_append_getElem hkl, List.map_append,
        List.map_singleton, hb, hf]
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp [WP.spec_ok, hacc, hkn]
  · exact ⟨hj, hout⟩

theorem rule_init_fwd_spec (n : Usize) (fromX : Slice guard.Fact) (must : Bool)
    (hn : n.val ≤ fromX.val.length) :
    rule.reach.init_fwd n fromX must ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length) (hjf : j < fromX.val.length),
        res.val[j] = edgePred must (ruleFactOf fromX.val[j]) ⦄ := by
  unfold rule.reach.init_fwd
  apply WP.spec_mono (rule_init_fwd_loop_spec n fromX must (alloc.vec.Vec.new Bool) 0#usize
    (by simp) hn (by simp [alloc.vec.Vec.new]))
  intro res hres
  have hlen : res.val.length = n.val := by rw [hres]; simp [Nat.min_eq_left hn]
  refine ⟨hlen, fun j hj hj' hjf => ?_⟩
  simp [hres, hj]

theorem rule_step_fwd_scan_loop_spec (n : Usize) (between : Slice guard.Fact)
    (reached : Slice Bool) (dst : Usize) (must : Bool) (src : Usize)
    (hsrc : src.val ≤ n.val) (hdst : dst.val < n.val)
    (hrlen : reached.val.length = n.val)
    (hblen : n.val * n.val ≤ between.val.length)
    (hmax : n.val * n.val ≤ Usize.max)
    (hpre : ∀ s (hs : s < src.val) (hs' : s < n.val),
      !(reached.val[s]'(by omega) &&
        edgePred must (ruleFactOf (between.val[s * n.val + dst.val]'(by
          have : s * n.val + n.val ≤ n.val * n.val := by
            rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hs'
          omega)))) = true) :
    rule.reach.step_fwd_scan_loop n between reached dst must src ⦃ b =>
      b = true ↔ ∃ s, ∃ hs : s < n.val,
        reached.val[s]'(by omega) = true ∧
        edgePred must (ruleFactOf (between.val[s * n.val + dst.val]'(by
          have : s * n.val + n.val ≤ n.val * n.val := by
            rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hs
          omega))) = true ⦄ := by
  unfold rule.reach.step_fwd_scan_loop
  apply loop.spec_decr_nat (fun s : Usize => n.val - s.val)
    (fun s : Usize => s.val ≤ n.val ∧
      ∀ k (hk : k < s.val) (hk' : k < n.val),
        !(reached.val[k]'(by omega) &&
          edgePred must (ruleFactOf (between.val[k * n.val + dst.val]'(by
            have : k * n.val + n.val ≤ n.val * n.val := by
              rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hk'
            omega)))) = true)
  · intro s ⟨hs, hps⟩
    unfold rule.reach.step_fwd_scan_loop.body
    dsimp only
    split
    · rename_i hlt
      have hsl : s.val < n.val := by scalar_tac
      have hsr : s < reached.len := by scalar_tac
      simp only [hsr, ↓reduceIte]
      step as ⟨rb, hrb⟩
      cases rb with
      | true =>
        simp only [↓reduceIte]
        have hmul_le : s.val * n.val ≤ Usize.max := by
          have : s.val * n.val ≤ n.val * n.val := Nat.mul_le_mul_right n.val (Nat.le_of_lt hsl)
          omega
        have hidx_lt : s.val * n.val + dst.val < n.val * n.val := by
          have : s.val * n.val + n.val ≤ n.val * n.val := by
            rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hsl
          omega
        step with rule_sat_mul_spec as ⟨sn, hsn⟩
        have hsn' : sn.val = s.val * n.val := by rw [hsn, Nat.min_eq_left hmul_le]
        have hsat : (core.num.Usize.saturating_add sn dst).val = s.val * n.val + dst.val := by
          rw [usize_sat_add_val sn dst (by omega), hsn']
        simp only [lift, bind_ok]
        have hbi : core.num.Usize.saturating_add sn dst < between.len := by
          change (core.num.Usize.saturating_add sn dst).val < between.val.length; omega
        simp only [hbi, ↓reduceIte]
        step as ⟨f, hf⟩
        step with rule_edge_ok_spec as ⟨eb, heb⟩
        have hf' : between.val[s.val * n.val + dst.val]'(by omega) = f :=
          (getElem_idx_eq hsat.symm (by omega)).trans hf.symm
        cases eb with
        | true =>
          simp only [↓reduceIte, WP.spec_ok, true_iff]
          refine ⟨s.val, hsl, hrb.symm, ?_⟩
          rw [hf', ← heb]
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨s', hs'⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro k hk hk'
          by_cases hks : k < s.val
          · exact hps k hks hk'
          · have : k = s.val := by scalar_tac
            subst this
            simp [hf', ← heb]
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨s', hs'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro k hk hk'
        by_cases hks : k < s.val
        · exact hps k hks hk'
        · have : k = s.val := by scalar_tac
          subst this
          simp [← hrb]
    · rename_i hge
      have hsn : s.val = n.val := by scalar_tac
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_exists]
      intro k hk ⟨hrk, hek⟩
      have hbad := hps k (by omega) hk
      simp [hrk, hek] at hbad
  · exact ⟨hsrc, hpre⟩

theorem rule_step_fwd_one_spec (n : Usize) (between : Slice guard.Fact)
    (reached : Slice Bool) (dst : Usize) (must : Bool)
    (hdst : dst.val < n.val) (hrlen : reached.val.length = n.val)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max) :
    rule.reach.step_fwd_one n between reached dst must ⦃ b =>
      b = true ↔ reached.val[dst.val]'(by omega) = true ∨
        ∃ s, ∃ hs : s < n.val,
          reached.val[s]'(by omega) = true ∧
          edgePred must (ruleFactOf (between.val[s * n.val + dst.val]'(by
            have : s * n.val + n.val ≤ n.val * n.val := by
              rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hs
            omega))) = true ⦄ := by
  unfold rule.reach.step_fwd_one
  have hdr : dst < reached.len := by scalar_tac
  simp only [hdr, ↓reduceIte]
  step as ⟨rb, hrb⟩
  cases rb with
  | true => simp [WP.spec_ok, ← hrb]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    apply WP.spec_mono (rule_step_fwd_scan_loop_spec n between reached dst must 0#usize
      (by simp) hdst hrlen hblen hmax (by intro s hs; simp at hs))
    intro b hb
    simp [hb, ← hrb]

theorem rule_step_fwd_loop_spec (n : Usize) (between : Slice guard.Fact)
    (reached : Slice Bool) (must : Bool) (next : alloc.vec.Vec Bool) (dst : Usize)
    (hdst : dst.val ≤ n.val) (hrlen : reached.val.length = n.val)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max)
    (hnextlen : next.val.length = dst.val)
    (hnext : ∀ j (hj : j < dst.val) (hj' : j < next.val.length),
      next.val[j] = true ↔ reached.val[j]'(by omega) = true ∨
        ∃ s, ∃ hs : s < n.val,
          reached.val[s]'(by omega) = true ∧
          edgePred must (ruleFactOf (between.val[s * n.val + j]'(by
            have : s * n.val + n.val ≤ n.val * n.val := by
              rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hs
            omega))) = true) :
    rule.reach.step_fwd_loop n between reached must next dst ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length),
        res.val[j] = true ↔ reached.val[j]'(by omega) = true ∨
          ∃ s, ∃ hs : s < n.val,
            reached.val[s]'(by omega) = true ∧
            edgePred must (ruleFactOf (between.val[s * n.val + j]'(by
              have : s * n.val + n.val ≤ n.val * n.val := by
                rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hs
              omega))) = true ⦄ := by
  unfold rule.reach.step_fwd_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec Bool × Usize => n.val - x.2.val)
    (fun x : alloc.vec.Vec Bool × Usize => x.2.val ≤ n.val ∧ x.1.val.length = x.2.val ∧
      ∀ j (hj : j < x.2.val) (hjn : j < n.val) (hj' : j < x.1.val.length),
        x.1.val[j] = true ↔ reached.val[j]'(by omega) = true ∨
          ∃ s, ∃ hs : s < n.val,
            reached.val[s]'(by omega) = true ∧
            edgePred must (ruleFactOf (between.val[s * n.val + j]'(by
              have : s * n.val + n.val ≤ n.val * n.val := by
                rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hs
              omega))) = true)
  · rintro ⟨acc, k⟩ ⟨hk, halen, hacc⟩
    dsimp only at hk halen hacc
    unfold rule.reach.step_fwd_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < n.val := by scalar_tac
      step with rule_step_fwd_one_spec n between reached k must hkl hrlen hblen hmax as ⟨b, hb⟩
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      have hk1 : k'.val = k.val + 1 := by scalar_tac
      have hal : acc'.val.length = k'.val := by simp [hacc', halen, hk1]
      refine ⟨by scalar_tac, hal, ?_, by scalar_tac⟩
      intro j hj hjn hj'
      by_cases hjk : j < k.val
      · have hjacc : j < acc.val.length := by omega
        have hget : acc'.val[j] = acc.val[j] := by simp [hacc', List.getElem_append_left hjacc]
        rw [hget]; exact hacc j hjk hjn hjacc
      · have hjeq : j = k.val := by omega
        subst hjeq
        have hget : acc'.val[k.val] = b := by simp [hacc', halen]
        rw [hget]; exact hb
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨by omega, fun j hj hj' => hacc j (by omega) hj hj'⟩
  · exact ⟨hdst, hnextlen, fun j hj _ hj' => hnext j hj hj'⟩

theorem rule_step_fwd_spec (n : Usize) (between : Slice guard.Fact)
    (reached : Slice Bool) (must : Bool)
    (hrlen : reached.val.length = n.val)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max) :
    rule.reach.step_fwd n between reached must ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length),
        res.val[j] = true ↔ reached.val[j]'(by omega) = true ∨
          ∃ s, ∃ hs : s < n.val,
            reached.val[s]'(by omega) = true ∧
            edgePred must (ruleFactOf (between.val[s * n.val + j]'(by
              have : s * n.val + n.val ≤ n.val * n.val := by
                rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hs
              omega))) = true ⦄ :=
  rule_step_fwd_loop_spec n between reached must (alloc.vec.Vec.new Bool) 0#usize
    (by simp) hrlen hblen hmax (by simp [alloc.vec.Vec.new]) (by intro j hj; simp at hj)

theorem rule_any_to_y_loop_spec (n : Usize) (reached : Slice Bool) (toY : Slice guard.Fact)
    (must : Bool) (i : Usize) (hi : i.val ≤ n.val)
    (hrlen : reached.val.length = n.val) (htlen : n.val ≤ toY.val.length)
    (hpre : ∀ j (hj : j < i.val) (hj' : j < n.val),
      !(reached.val[j]'(by omega) && edgePred must (ruleFactOf (toY.val[j]'(by omega)))) = true) :
    rule.reach.any_to_y_loop n reached toY must i ⦃ b =>
      b = true ↔ ∃ j, ∃ hj : j < n.val,
        reached.val[j]'(by omega) = true ∧
        edgePred must (ruleFactOf (toY.val[j]'(by omega))) = true ⦄ := by
  unfold rule.reach.any_to_y_loop
  apply loop.spec_decr_nat (fun k : Usize => n.val - k.val)
    (fun k : Usize => k.val ≤ n.val ∧
      ∀ j (hj : j < k.val) (hj' : j < n.val),
        !(reached.val[j]'(by omega) && edgePred must (ruleFactOf (toY.val[j]'(by omega)))) = true)
  · intro k ⟨hk, hpk⟩
    unfold rule.reach.any_to_y_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < n.val := by scalar_tac
      have hkr : k < reached.len := by scalar_tac
      simp only [hkr, ↓reduceIte]
      step as ⟨rb, hrb⟩
      cases rb with
      | true =>
        simp only [↓reduceIte]
        have hkt : k < toY.len := by scalar_tac
        simp only [hkt, ↓reduceIte]
        step as ⟨f, hf⟩
        step with rule_edge_ok_spec as ⟨eb, heb⟩
        cases eb with
        | true =>
          simp only [↓reduceIte, WP.spec_ok, true_iff]
          exact ⟨k.val, hkl, hrb.symm, by rw [← hf, ← heb]⟩
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'
          by_cases hjk : j < k.val
          · exact hpk j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; simp [← hf, ← heb]
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; simp [← hrb]
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_exists]
      intro j hj ⟨hrj, hej⟩
      have hbad := hpk j (by omega) hj
      simp [hrj, hej] at hbad
  · exact ⟨hi, hpre⟩

theorem rule_any_to_y_spec (n : Usize) (reached : Slice Bool) (toY : Slice guard.Fact)
    (must : Bool) (hrlen : reached.val.length = n.val) (htlen : n.val ≤ toY.val.length) :
    rule.reach.any_to_y n reached toY must ⦃ b =>
      b = true ↔ ∃ j, ∃ hj : j < n.val,
        reached.val[j]'(by omega) = true ∧
        edgePred must (ruleFactOf (toY.val[j]'(by omega))) = true ⦄ :=
  rule_any_to_y_loop_spec n reached toY must 0#usize (by simp) hrlen htlen
    (by intro j hj; simp at hj)

/-- Correspondence between boolean `reached` vector and `Calculus.Rule.reachSet`
when `fromX`/`between` represent `r` over `N`. -/
theorem rule_has_path_loop_spec (N : List Nat) (r : Nat → Nat → Calculus.Tri) (x : Nat)
    (n : Usize) (between : Slice guard.Fact) (must : Bool)
    (reached : alloc.vec.Vec Bool) (round : Usize)
    (hn : n.val = N.length) (hround : round.val ≤ n.val)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max)
    (hbet : ∀ i (hi : i < n.val) j (hj : j < n.val),
      ruleFactOf (between.val[i * n.val + j]'(by
        have : i * n.val + n.val ≤ n.val * n.val := by
          rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hi
        omega)) = r (N[i]'(by omega)) (N[j]'(by omega)))
    (hinv : reached.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < reached.val.length),
        reached.val[j] = true ↔
          N[j]'(by omega) ∈ Calculus.Rule.reachSet N (fun a b => edgePred must (r a b))
            round.val (N.filter (fun b => edgePred must (r x b)))) :
    rule.reach.has_path_loop n between must reached round ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length),
        res.val[j] = true ↔
          N[j]'(by omega) ∈ Calculus.Rule.reachSet N (fun a b => edgePred must (r a b))
            n.val (N.filter (fun b => edgePred must (r x b))) ⦄ := by
  unfold rule.reach.has_path_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec Bool × Usize => n.val - p.2.val)
    (fun p : alloc.vec.Vec Bool × Usize => p.2.val ≤ n.val ∧ p.1.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < p.1.val.length),
        p.1.val[j] = true ↔
          N[j]'(by omega) ∈ Calculus.Rule.reachSet N (fun a b => edgePred must (r a b))
            p.2.val (N.filter (fun b => edgePred must (r x b))))
  · rintro ⟨cur, k⟩ ⟨hk, hclen, hcur⟩
    dsimp only at hk hclen hcur
    unfold rule.reach.has_path_loop.body
    dsimp only
    split
    · rename_i hlt
      have hdv : (alloc.vec.Vec.deref cur).val = cur.val := by
        simp [alloc.vec.Vec.deref, Slice.from_val]
      step with rule_step_fwd_spec n between (alloc.vec.Vec.deref cur) must
        (by rw [hdv]; exact hclen) hblen hmax as ⟨nxt, hnxtlen, hnxt⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, hnxtlen, ?_, by scalar_tac⟩
      intro j hj hj'
      have hk1 : k'.val = k.val + 1 := by scalar_tac
      rw [hk1, hnxt j hj hj']
      simp only [hdv, Calculus.Rule.reachSet, Calculus.Rule.stepFwd, List.mem_filter,
        Bool.or_eq_true, List.contains_iff_mem, List.any_eq_true]
      have hjN : N[j]'(by omega) ∈ N := List.getElem_mem (by omega)
      constructor
      · rintro (hrj | ⟨s, hs, hrs, hes⟩)
        · exact ⟨hjN, Or.inl ((hcur j hj (by omega)).mp hrj)⟩
        · refine ⟨hjN, Or.inr ⟨N[s]'(by omega), (hcur s hs (by omega)).mp hrs, ?_⟩⟩
          rw [← hbet s hs j hj]; exact hes
      · rintro ⟨_, hmem | ⟨a, ha, hea⟩⟩
        · exact Or.inl ((hcur j hj (by omega)).mpr hmem)
        · have haN : a ∈ N := by
            cases hkv : k.val with
            | zero => rw [hkv] at ha; exact (List.mem_filter.mp ha).1
            | succ _ => rw [hkv] at ha; exact (List.mem_filter.mp ha).1
          obtain ⟨s, hs, rfl⟩ := List.getElem_of_mem haN
          have hsn : s < n.val := by omega
          refine Or.inr ⟨s, hsn, (hcur s hsn (by omega)).mpr ha, ?_⟩
          rw [hbet s hsn j hj]; exact hea
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨hclen, fun j hj hj' => by rw [← hkn]; exact hcur j hj hj'⟩
  · exact ⟨hround, hinv⟩

theorem rule_has_path_spec (N : List Nat) (r : Nat → Nat → Calculus.Tri) (x y : Nat)
    (n : Usize) (direct : guard.Fact) (fromX toY between : Slice guard.Fact) (must : Bool)
    (hn : n.val = N.length) (hfx : n.val ≤ fromX.val.length) (hty : n.val ≤ toY.val.length)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max)
    (hdir : ruleFactOf direct = r x y)
    (hfrom : ∀ j (hj : j < n.val), ruleFactOf (fromX.val[j]'(by omega)) = r x (N[j]'(by omega)))
    (hto : ∀ j (hj : j < n.val), ruleFactOf (toY.val[j]'(by omega)) = r (N[j]'(by omega)) y)
    (hbet : ∀ i (hi : i < n.val) j (hj : j < n.val),
      ruleFactOf (between.val[i * n.val + j]'(by
        have : i * n.val + n.val ≤ n.val * n.val := by
          rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hi
        omega)) = r (N[i]'(by omega)) (N[j]'(by omega))) :
    rule.reach.has_path n direct fromX toY between must ⦃ b =>
      b = Calculus.Rule.hasPathFuel N (fun a b => edgePred must (r a b)) n.val x y ⦄ := by
  unfold rule.reach.has_path
  step with rule_edge_ok_spec as ⟨ed, hed⟩
  cases ed with
  | true =>
    simp only [↓reduceIte, WP.spec_ok, Calculus.Rule.hasPathFuel]
    have : edgePred must (r x y) = true := by rw [← hdir, ← hed]
    simp [this]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    have hd0 : edgePred must (r x y) = false := by rw [← hdir, ← hed]
    step with rule_init_fwd_spec n fromX must hfx as ⟨init, hinitLen, hinit⟩
    have hinv0 : ∀ j (hj : j < n.val) (hj' : j < init.val.length),
        init.val[j] = true ↔
          N[j]'(by omega) ∈ Calculus.Rule.reachSet N (fun a b => edgePred must (r a b))
            0 (N.filter (fun b => edgePred must (r x b))) := by
      intro j hj hj'
      simp only [Calculus.Rule.reachSet, List.mem_filter]
      rw [hinit j hj hj' (by omega), hfrom j hj]
      exact ⟨fun h => ⟨List.getElem_mem (by omega), h⟩, fun h => h.2⟩
    step with rule_has_path_loop_spec N r x n between must init 0#usize
      hn (by simp) hblen hmax hbet ⟨hinitLen, hinv0⟩ as ⟨reached, hrlen, hreached⟩
    have hdv : (alloc.vec.Vec.deref reached).val = reached.val := by
      simp [alloc.vec.Vec.deref, Slice.from_val]
    apply WP.spec_mono (rule_any_to_y_spec n (alloc.vec.Vec.deref reached) toY must
      (by rw [hdv]; exact hrlen) hty)
    intro b hb
    apply Bool.eq_iff_iff.mpr
    rw [hb]
    simp only [hdv, Calculus.Rule.hasPathFuel, hd0, Bool.false_or, List.any_eq_true]
    constructor
    · rintro ⟨j, hj, hrj, htj⟩
      refine ⟨N[j]'(by omega), (hreached j hj (by omega)).mp hrj, ?_⟩
      rw [← hto j hj]; exact htj
    · rintro ⟨a, ha, hay⟩
      have haN : a ∈ N := by
        cases hnv : n.val with
        | zero => rw [hnv] at ha; exact (List.mem_filter.mp ha).1
        | succ _ => rw [hnv] at ha; exact (List.mem_filter.mp ha).1
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem haN
      have hjn : j < n.val := by omega
      refine ⟨j, hjn, (hreached j hjn (by omega)).mpr ha, ?_⟩
      rw [hto j hjn]; exact hay

private theorem idx_mul_add_lt {i j n m L : Nat} (hi : i < n) (hj : j < m) (hL : n * m ≤ L) :
    i * m + j < L := by
  have : i * m + m ≤ n * m := by
    rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right m hi
  omega

/-- `rule.reach.reach` computes `Calculus.Rule.reachT` (`reach_computes`, #1758). -/
theorem rule_reach_computes (N : List Nat) (r : Nat → Nat → Calculus.Tri) (x y : Nat)
    (whole : Bool) (n : Usize) (direct : guard.Fact) (fromX toY between : Slice guard.Fact)
    (hn : n.val = N.length) (hfx : n.val ≤ fromX.val.length) (hty : n.val ≤ toY.val.length)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max)
    (hdir : ruleFactOf direct = r x y)
    (hfrom : ∀ j (hj : j < n.val), ruleFactOf (fromX.val[j]'(by omega)) = r x (N[j]'(by omega)))
    (hto : ∀ j (hj : j < n.val), ruleFactOf (toY.val[j]'(by omega)) = r (N[j]'(by omega)) y)
    (hbet : ∀ i (hi : i < n.val) j (hj : j < n.val),
      ruleFactOf (between.val[i * n.val + j]'(idx_mul_add_lt hi hj hblen)) =
        r (N[i]'(by omega)) (N[j]'(by omega))) :
    rule.reach.reach whole n direct fromX toY between ⦃ res =>
      ruleFactOf res = Calculus.Rule.reachT N whole r x y ⦄ := by
  unfold rule.reach.reach
  step with rule_has_path_spec N r x y n direct fromX toY between true
    hn hfx hty hblen hmax hdir hfrom hto hbet as ⟨hy, hhy⟩
  have hrf : Calculus.Rule.reachFuel N whole r n.val x y = Calculus.Rule.reachT N whole r x y :=
    Calculus.Rule.reach_computes N whole r n.val x y (by omega)
  cases hy with
  | true =>
    simp only [↓reduceIte, WP.spec_ok, ruleFactOf, ← hrf, Calculus.Rule.reachFuel]
    have : Calculus.Rule.hasPathFuel N (fun a b => decide (r a b = .yes)) n.val x y = true := by
      simpa [edgePred] using hhy.symm
    simp [this]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    have hyf : Calculus.Rule.hasPathFuel N (fun a b => decide (r a b = .yes)) n.val x y = false := by
      simpa [edgePred] using hhy.symm
    cases whole with
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, ruleFactOf, ← hrf,
        Calculus.Rule.reachFuel, hyf, Bool.false_and]
    | true =>
      simp only [↓reduceIte]
      step with rule_has_path_spec N r x y n direct fromX toY between false
        hn hfx hty hblen hmax hdir hfrom hto hbet as ⟨hm, hhm⟩
      have hmf : Calculus.Rule.hasPathFuel N (fun a b => decide (r a b ≠ .no)) n.val x y = hm := by
        simpa [edgePred] using hhm.symm
      cases hm <;>
        simp only [WP.spec_ok, ruleFactOf, ← hrf, Calculus.Rule.reachFuel, hyf, hmf,
          Bool.not_true, Bool.not_false, Bool.and_true, Bool.and_false, Bool.false_eq_true, ↓reduceIte]

/-! ## Backward reachability (`reach_back`, `reach_back_computes`) -/

theorem rule_any_target_row_loop_spec (m : Usize) (table : Slice guard.Fact) (base : Usize)
    (must : Bool) (t : Usize) (ht : t.val ≤ m.val)
    (hlen : base.val + m.val ≤ table.val.length) (hmax : base.val + m.val ≤ Usize.max)
    (hpre : ∀ k (hk : k < t.val) (hk' : k < m.val),
      edgePred must (ruleFactOf (table.val[base.val + k]'(by omega))) = false) :
    rule.reach.any_target_row_loop m table base must t ⦃ b =>
      b = true ↔ ∃ k, ∃ hk : k < m.val,
        edgePred must (ruleFactOf (table.val[base.val + k]'(by omega))) = true ⦄ := by
  unfold rule.reach.any_target_row_loop
  apply loop.spec_decr_nat (fun k : Usize => m.val - k.val)
    (fun k : Usize => k.val ≤ m.val ∧
      ∀ j (hj : j < k.val) (hj' : j < m.val),
        edgePred must (ruleFactOf (table.val[base.val + j]'(by omega))) = false)
  · intro k ⟨hk, hpk⟩
    unfold rule.reach.any_target_row_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < m.val := by scalar_tac
      have hsat : (core.num.Usize.saturating_add base k).val = base.val + k.val :=
        usize_sat_add_val base k (by omega)
      simp only [lift, bind_ok]
      have hti : core.num.Usize.saturating_add base k < table.len := by
        change (core.num.Usize.saturating_add base k).val < table.val.length; omega
      simp only [hti, ↓reduceIte]
      step as ⟨f, hf⟩
      step with rule_edge_ok_spec as ⟨eb, heb⟩
      have hf' : table.val[base.val + k.val]'(by omega) = f :=
        (getElem_idx_eq hsat.symm (by omega)).trans hf.symm
      cases eb with
      | true =>
        simp only [↓reduceIte, WP.spec_ok, true_iff]
        exact ⟨k.val, hkl, by rw [hf', ← heb]⟩
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [hf', ← heb]
    · rename_i hge
      have hkm : k.val = m.val := by scalar_tac
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_exists]
      intro j hj hej
      have := hpk j (by omega) hj
      rw [hej] at this; cases this
  · exact ⟨ht, hpre⟩

theorem rule_any_target_row_spec (m : Usize) (table : Slice guard.Fact) (base : Usize)
    (must : Bool) (hlen : base.val + m.val ≤ table.val.length)
    (hmax : base.val + m.val ≤ Usize.max) :
    rule.reach.any_target_row m table base must ⦃ b =>
      b = true ↔ ∃ k, ∃ hk : k < m.val,
        edgePred must (ruleFactOf (table.val[base.val + k]'(by omega))) = true ⦄ :=
  rule_any_target_row_loop_spec m table base must 0#usize (by simp) hlen hmax
    (by intro k hk; simp at hk)

theorem rule_init_bwd_loop_spec (n m : Usize) (toT : Slice guard.Fact) (must : Bool)
    (out : alloc.vec.Vec Bool) (i : Usize)
    (hi : i.val ≤ n.val) (hlen : n.val * m.val ≤ toT.val.length)
    (hmax : n.val * m.val ≤ Usize.max)
    (houtlen : out.val.length = i.val)
    (hout : ∀ j (hj : j < i.val) (hj' : j < out.val.length),
      out.val[j] = true ↔ ∃ t, ∃ ht : t < m.val,
        edgePred must (ruleFactOf (toT.val[j * m.val + t]'(by
          have : j * m.val + m.val ≤ n.val * m.val := by
            rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right m.val (by omega)
          omega))) = true) :
    rule.reach.init_bwd_loop n m toT must out i ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length),
        res.val[j] = true ↔ ∃ t, ∃ ht : t < m.val,
          edgePred must (ruleFactOf (toT.val[j * m.val + t]'(by
            have : j * m.val + m.val ≤ n.val * m.val := by
              rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right m.val hj
            omega))) = true ⦄ := by
  unfold rule.reach.init_bwd_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec Bool × Usize => n.val - x.2.val)
    (fun x : alloc.vec.Vec Bool × Usize => x.2.val ≤ n.val ∧ x.1.val.length = x.2.val ∧
      ∀ j (hj : j < x.2.val) (hjn : j < n.val) (hj' : j < x.1.val.length),
        x.1.val[j] = true ↔ ∃ t, ∃ ht : t < m.val,
          edgePred must (ruleFactOf (toT.val[j * m.val + t]'(by
            have : j * m.val + m.val ≤ n.val * m.val := by
              rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right m.val hjn
            omega))) = true)
  · rintro ⟨acc, k⟩ ⟨hk, halen, hacc⟩
    dsimp only at hk halen hacc
    unfold rule.reach.init_bwd_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < n.val := by scalar_tac
      have hmul_le : k.val * m.val + m.val ≤ n.val * m.val := by
        rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right m.val hkl
      step with rule_sat_mul_spec as ⟨base, hbase⟩
      have hbase' : base.val = k.val * m.val := by
        rw [hbase, Nat.min_eq_left (by omega)]
      step with rule_any_target_row_spec m toT base must (by omega) (by omega) as ⟨b, hb⟩
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      have hk1 : k'.val = k.val + 1 := by scalar_tac
      have hal : acc'.val.length = k'.val := by simp [hacc', halen, hk1]
      refine ⟨by scalar_tac, hal, ?_, by scalar_tac⟩
      intro j hj hjn hj'
      by_cases hjk : j < k.val
      · have hjacc : j < acc.val.length := by omega
        have hget : acc'.val[j] = acc.val[j] := by simp [hacc', List.getElem_append_left hjacc]
        rw [hget]; exact hacc j hjk hjn hjacc
      · have hjeq : j = k.val := by omega
        subst hjeq
        have hget : acc'.val[k.val] = b := by simp [hacc', halen]
        rw [hget]; simpa [hbase'] using hb
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨by omega, fun j hj hj' => hacc j (by omega) hj hj'⟩
  · exact ⟨hi, houtlen, fun j hj _ hj' => hout j hj hj'⟩

theorem rule_init_bwd_spec (n m : Usize) (toT : Slice guard.Fact) (must : Bool)
    (hlen : n.val * m.val ≤ toT.val.length) (hmax : n.val * m.val ≤ Usize.max) :
    rule.reach.init_bwd n m toT must ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length),
        res.val[j] = true ↔ ∃ t, ∃ ht : t < m.val,
          edgePred must (ruleFactOf (toT.val[j * m.val + t]'(by
            have : j * m.val + m.val ≤ n.val * m.val := by
              rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right m.val hj
            omega))) = true ⦄ :=
  rule_init_bwd_loop_spec n m toT must (alloc.vec.Vec.new Bool) 0#usize
    (by simp) hlen hmax (by simp [alloc.vec.Vec.new]) (by intro j hj; simp at hj)

theorem rule_step_bwd_scan_loop_spec (n : Usize) (between : Slice guard.Fact)
    (canReach : Slice Bool) (src : Usize) (must : Bool) (dst : Usize)
    (hdst : dst.val ≤ n.val) (hsrc : src.val < n.val)
    (hrlen : canReach.val.length = n.val)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max)
    (hpre : ∀ d (hd : d < dst.val) (hd' : d < n.val),
      !(canReach.val[d]'(by omega) &&
        edgePred must (ruleFactOf (between.val[src.val * n.val + d]'(by
          have : src.val * n.val + n.val ≤ n.val * n.val := by
            rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hsrc
          omega)))) = true) :
    rule.reach.step_bwd_scan_loop n between canReach src must dst ⦃ b =>
      b = true ↔ ∃ d, ∃ hd : d < n.val,
        canReach.val[d]'(by omega) = true ∧
        edgePred must (ruleFactOf (between.val[src.val * n.val + d]'(by
          have : src.val * n.val + n.val ≤ n.val * n.val := by
            rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hsrc
          omega))) = true ⦄ := by
  unfold rule.reach.step_bwd_scan_loop
  apply loop.spec_decr_nat (fun d : Usize => n.val - d.val)
    (fun d : Usize => d.val ≤ n.val ∧
      ∀ k (hk : k < d.val) (hk' : k < n.val),
        !(canReach.val[k]'(by omega) &&
          edgePred must (ruleFactOf (between.val[src.val * n.val + k]'(by
            have : src.val * n.val + n.val ≤ n.val * n.val := by
              rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hsrc
            omega)))) = true)
  · intro d ⟨hd, hpd⟩
    unfold rule.reach.step_bwd_scan_loop.body
    dsimp only
    split
    · rename_i hlt
      have hdl : d.val < n.val := by scalar_tac
      have hdr : d < canReach.len := by scalar_tac
      simp only [hdr, ↓reduceIte]
      step as ⟨rb, hrb⟩
      cases rb with
      | true =>
        simp only [↓reduceIte]
        have hmul_le : src.val * n.val ≤ Usize.max := by
          have : src.val * n.val ≤ n.val * n.val := Nat.mul_le_mul_right n.val (Nat.le_of_lt hsrc)
          omega
        have hidx_lt : src.val * n.val + d.val < n.val * n.val := by
          have : src.val * n.val + n.val ≤ n.val * n.val := by
            rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hsrc
          omega
        step with rule_sat_mul_spec as ⟨sn, hsn⟩
        have hsn' : sn.val = src.val * n.val := by rw [hsn, Nat.min_eq_left hmul_le]
        have hsat : (core.num.Usize.saturating_add sn d).val = src.val * n.val + d.val := by
          rw [usize_sat_add_val sn d (by omega), hsn']
        simp only [lift, bind_ok]
        have hbi : core.num.Usize.saturating_add sn d < between.len := by
          change (core.num.Usize.saturating_add sn d).val < between.val.length; omega
        simp only [hbi, ↓reduceIte]
        step as ⟨f, hf⟩
        step with rule_edge_ok_spec as ⟨eb, heb⟩
        have hf' : between.val[src.val * n.val + d.val]'(by omega) = f :=
          (getElem_idx_eq hsat.symm (by omega)).trans hf.symm
        cases eb with
        | true =>
          simp only [↓reduceIte, WP.spec_ok, true_iff]
          exact ⟨d.val, hdl, hrb.symm, by rw [hf', ← heb]⟩
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨d', hd'⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro k hk hk'
          by_cases hkd : k < d.val
          · exact hpd k hkd hk'
          · have : k = d.val := by scalar_tac
            subst this; simp [hf', ← heb]
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨d', hd'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro k hk hk'
        by_cases hkd : k < d.val
        · exact hpd k hkd hk'
        · have : k = d.val := by scalar_tac
          subst this; simp [← hrb]
    · rename_i hge
      have hdn : d.val = n.val := by scalar_tac
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_exists]
      intro k hk ⟨hrk, hek⟩
      have hbad := hpd k (by omega) hk
      simp [hrk, hek] at hbad
  · exact ⟨hdst, hpre⟩

theorem rule_step_bwd_one_spec (n : Usize) (between : Slice guard.Fact)
    (canReach : Slice Bool) (src : Usize) (must : Bool)
    (hsrc : src.val < n.val) (hrlen : canReach.val.length = n.val)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max) :
    rule.reach.step_bwd_one n between canReach src must ⦃ b =>
      b = true ↔ canReach.val[src.val]'(by omega) = true ∨
        ∃ d, ∃ hd : d < n.val,
          canReach.val[d]'(by omega) = true ∧
          edgePred must (ruleFactOf (between.val[src.val * n.val + d]'(by
            have : src.val * n.val + n.val ≤ n.val * n.val := by
              rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hsrc
            omega))) = true ⦄ := by
  unfold rule.reach.step_bwd_one
  have hsr : src < canReach.len := by scalar_tac
  simp only [hsr, ↓reduceIte]
  step as ⟨rb, hrb⟩
  cases rb with
  | true => simp [WP.spec_ok, ← hrb]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    apply WP.spec_mono (rule_step_bwd_scan_loop_spec n between canReach src must 0#usize
      (by simp) hsrc hrlen hblen hmax (by intro d hd; simp at hd))
    intro b hb
    simp [hb, ← hrb]

theorem rule_step_bwd_loop_spec (n : Usize) (between : Slice guard.Fact)
    (canReach : Slice Bool) (must : Bool) (next : alloc.vec.Vec Bool) (src : Usize)
    (hsrc : src.val ≤ n.val) (hrlen : canReach.val.length = n.val)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max)
    (hnextlen : next.val.length = src.val)
    (hnext : ∀ j (hj : j < src.val) (hj' : j < next.val.length),
      next.val[j] = true ↔ canReach.val[j]'(by omega) = true ∨
        ∃ d, ∃ hd : d < n.val,
          canReach.val[d]'(by omega) = true ∧
          edgePred must (ruleFactOf (between.val[j * n.val + d]'(by
            have : j * n.val + n.val ≤ n.val * n.val := by
              rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val (by omega)
            omega))) = true) :
    rule.reach.step_bwd_loop n between canReach must next src ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length),
        res.val[j] = true ↔ canReach.val[j]'(by omega) = true ∨
          ∃ d, ∃ hd : d < n.val,
            canReach.val[d]'(by omega) = true ∧
            edgePred must (ruleFactOf (between.val[j * n.val + d]'(by
              have : j * n.val + n.val ≤ n.val * n.val := by
                rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hj
              omega))) = true ⦄ := by
  unfold rule.reach.step_bwd_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec Bool × Usize => n.val - x.2.val)
    (fun x : alloc.vec.Vec Bool × Usize => x.2.val ≤ n.val ∧ x.1.val.length = x.2.val ∧
      ∀ j (hj : j < x.2.val) (hjn : j < n.val) (hj' : j < x.1.val.length),
        x.1.val[j] = true ↔ canReach.val[j]'(by omega) = true ∨
          ∃ d, ∃ hd : d < n.val,
            canReach.val[d]'(by omega) = true ∧
            edgePred must (ruleFactOf (between.val[j * n.val + d]'(by
              have : j * n.val + n.val ≤ n.val * n.val := by
                rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hjn
              omega))) = true)
  · rintro ⟨acc, k⟩ ⟨hk, halen, hacc⟩
    dsimp only at hk halen hacc
    unfold rule.reach.step_bwd_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < n.val := by scalar_tac
      step with rule_step_bwd_one_spec n between canReach k must hkl hrlen hblen hmax as ⟨b, hb⟩
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      have hk1 : k'.val = k.val + 1 := by scalar_tac
      have hal : acc'.val.length = k'.val := by simp [hacc', halen, hk1]
      refine ⟨by scalar_tac, hal, ?_, by scalar_tac⟩
      intro j hj hjn hj'
      by_cases hjk : j < k.val
      · have hjacc : j < acc.val.length := by omega
        have hget : acc'.val[j] = acc.val[j] := by simp [hacc', List.getElem_append_left hjacc]
        rw [hget]; exact hacc j hjk hjn hjacc
      · have hjeq : j = k.val := by omega
        subst hjeq
        have hget : acc'.val[k.val] = b := by simp [hacc', halen]
        rw [hget]; exact hb
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨by omega, fun j hj hj' => hacc j (by omega) hj hj'⟩
  · exact ⟨hsrc, hnextlen, fun j hj _ hj' => hnext j hj hj'⟩

theorem rule_step_bwd_spec (n : Usize) (between : Slice guard.Fact)
    (canReach : Slice Bool) (must : Bool)
    (hrlen : canReach.val.length = n.val)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max) :
    rule.reach.step_bwd n between canReach must ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length),
        res.val[j] = true ↔ canReach.val[j]'(by omega) = true ∨
          ∃ d, ∃ hd : d < n.val,
            canReach.val[d]'(by omega) = true ∧
            edgePred must (ruleFactOf (between.val[j * n.val + d]'(by
              have : j * n.val + n.val ≤ n.val * n.val := by
                rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hj
              omega))) = true ⦄ :=
  rule_step_bwd_loop_spec n between canReach must (alloc.vec.Vec.new Bool) 0#usize
    (by simp) hrlen hblen hmax (by simp [alloc.vec.Vec.new]) (by intro j hj; simp at hj)

theorem rule_any_from_x_loop_spec (n : Usize) (fromX : Slice guard.Fact)
    (canReach : Slice Bool) (must : Bool) (i : Usize) (hi : i.val ≤ n.val)
    (hrlen : canReach.val.length = n.val) (hflen : n.val ≤ fromX.val.length)
    (hpre : ∀ j (hj : j < i.val) (hj' : j < n.val),
      !(canReach.val[j]'(by omega) && edgePred must (ruleFactOf (fromX.val[j]'(by omega)))) = true) :
    rule.reach.any_from_x_loop n fromX canReach must i ⦃ b =>
      b = true ↔ ∃ j, ∃ hj : j < n.val,
        canReach.val[j]'(by omega) = true ∧
        edgePred must (ruleFactOf (fromX.val[j]'(by omega))) = true ⦄ := by
  unfold rule.reach.any_from_x_loop
  apply loop.spec_decr_nat (fun k : Usize => n.val - k.val)
    (fun k : Usize => k.val ≤ n.val ∧
      ∀ j (hj : j < k.val) (hj' : j < n.val),
        !(canReach.val[j]'(by omega) && edgePred must (ruleFactOf (fromX.val[j]'(by omega)))) = true)
  · intro k ⟨hk, hpk⟩
    unfold rule.reach.any_from_x_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < n.val := by scalar_tac
      have hkr : k < canReach.len := by scalar_tac
      simp only [hkr, ↓reduceIte]
      step as ⟨rb, hrb⟩
      cases rb with
      | true =>
        simp only [↓reduceIte]
        have hkf : k < fromX.len := by scalar_tac
        simp only [hkf, ↓reduceIte]
        step as ⟨f, hf⟩
        step with rule_edge_ok_spec as ⟨eb, heb⟩
        cases eb with
        | true =>
          simp only [↓reduceIte, WP.spec_ok, true_iff]
          exact ⟨k.val, hkl, hrb.symm, by rw [← hf, ← heb]⟩
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'
          by_cases hjk : j < k.val
          · exact hpk j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; simp [← hf, ← heb]
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; simp [← hrb]
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_exists]
      intro j hj ⟨hrj, hej⟩
      have hbad := hpk j (by omega) hj
      simp [hrj, hej] at hbad
  · exact ⟨hi, hpre⟩

theorem rule_any_from_x_spec (n : Usize) (fromX : Slice guard.Fact)
    (canReach : Slice Bool) (must : Bool)
    (hrlen : canReach.val.length = n.val) (hflen : n.val ≤ fromX.val.length) :
    rule.reach.any_from_x n fromX canReach must ⦃ b =>
      b = true ↔ ∃ j, ∃ hj : j < n.val,
        canReach.val[j]'(by omega) = true ∧
        edgePred must (ruleFactOf (fromX.val[j]'(by omega))) = true ⦄ :=
  rule_any_from_x_loop_spec n fromX canReach must 0#usize (by simp) hrlen hflen
    (by intro j hj; simp at hj)

theorem rule_has_path_back_loop_spec (N T : List Nat) (r : Nat → Nat → Calculus.Tri)
    (n : Usize) (between : Slice guard.Fact) (must : Bool)
    (canReach : alloc.vec.Vec Bool) (round : Usize)
    (hn : n.val = N.length) (hround : round.val ≤ n.val)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max)
    (hbet : ∀ i (hi : i < n.val) j (hj : j < n.val),
      ruleFactOf (between.val[i * n.val + j]'(by
        have : i * n.val + n.val ≤ n.val * n.val := by
          rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hi
        omega)) = r (N[i]'(by omega)) (N[j]'(by omega)))
    (hinv : canReach.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < canReach.val.length),
        canReach.val[j] = true ↔
          N[j]'(by omega) ∈ Calculus.Rule.reachBackSet N (fun a b => edgePred must (r a b))
            round.val (N.filter (fun a => T.any (fun y => edgePred must (r a y))))) :
    rule.reach.has_path_back_loop n between must canReach round ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length),
        res.val[j] = true ↔
          N[j]'(by omega) ∈ Calculus.Rule.reachBackSet N (fun a b => edgePred must (r a b))
            n.val (N.filter (fun a => T.any (fun y => edgePred must (r a y)))) ⦄ := by
  unfold rule.reach.has_path_back_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec Bool × Usize => n.val - p.2.val)
    (fun p : alloc.vec.Vec Bool × Usize => p.2.val ≤ n.val ∧ p.1.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < p.1.val.length),
        p.1.val[j] = true ↔
          N[j]'(by omega) ∈ Calculus.Rule.reachBackSet N (fun a b => edgePred must (r a b))
            p.2.val (N.filter (fun a => T.any (fun y => edgePred must (r a y)))))
  · rintro ⟨cur, k⟩ ⟨hk, hclen, hcur⟩
    dsimp only at hk hclen hcur
    unfold rule.reach.has_path_back_loop.body
    dsimp only
    split
    · rename_i hlt
      have hdv : (alloc.vec.Vec.deref cur).val = cur.val := by
        simp [alloc.vec.Vec.deref, Slice.from_val]
      step with rule_step_bwd_spec n between (alloc.vec.Vec.deref cur) must
        (by rw [hdv]; exact hclen) hblen hmax as ⟨nxt, hnxtlen, hnxt⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, hnxtlen, ?_, by scalar_tac⟩
      intro j hj hj'
      have hk1 : k'.val = k.val + 1 := by scalar_tac
      rw [hk1, hnxt j hj hj']
      simp only [hdv, Calculus.Rule.reachBackSet, Calculus.Rule.stepBwd, List.mem_filter,
        Bool.or_eq_true, List.contains_iff_mem, List.any_eq_true]
      have hjN : N[j]'(by omega) ∈ N := List.getElem_mem (by omega)
      constructor
      · rintro (hrj | ⟨d, hd, hrd, hed⟩)
        · exact ⟨hjN, Or.inl ((hcur j hj (by omega)).mp hrj)⟩
        · refine ⟨hjN, Or.inr ⟨N[d]'(by omega), (hcur d hd (by omega)).mp hrd, ?_⟩⟩
          rw [← hbet j hj d hd]; exact hed
      · rintro ⟨_, hmem | ⟨b, hb, hjb⟩⟩
        · exact Or.inl ((hcur j hj (by omega)).mpr hmem)
        · have hbN : b ∈ N := by
            cases hkv : k.val with
            | zero => rw [hkv] at hb; exact (List.mem_filter.mp hb).1
            | succ _ => rw [hkv] at hb; exact (List.mem_filter.mp hb).1
          obtain ⟨d, hd, rfl⟩ := List.getElem_of_mem hbN
          have hdn : d < n.val := by omega
          refine Or.inr ⟨d, hdn, (hcur d hdn (by omega)).mpr hb, ?_⟩
          rw [hbet j hj d hdn]; exact hjb
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨hclen, fun j hj hj' => by rw [← hkn]; exact hcur j hj hj'⟩
  · exact ⟨hround, hinv⟩

theorem rule_has_path_back_spec (N T : List Nat) (r : Nat → Nat → Calculus.Tri) (x : Nat)
    (n m : Usize) (directT fromX toT between : Slice guard.Fact) (must : Bool)
    (hn : n.val = N.length) (hm : m.val = T.length)
    (hdt : m.val ≤ directT.val.length) (hfx : n.val ≤ fromX.val.length)
    (htt : n.val * m.val ≤ toT.val.length) (hblen : n.val * n.val ≤ between.val.length)
    (hmaxT : n.val * m.val ≤ Usize.max) (hmaxB : n.val * n.val ≤ Usize.max)
    (hdir : ∀ t (ht : t < m.val), ruleFactOf (directT.val[t]'(by omega)) = r x (T[t]'(by omega)))
    (hfrom : ∀ j (hj : j < n.val), ruleFactOf (fromX.val[j]'(by omega)) = r x (N[j]'(by omega)))
    (hto : ∀ j (hj : j < n.val) t (ht : t < m.val),
      ruleFactOf (toT.val[j * m.val + t]'(idx_mul_add_lt hj ht htt)) =
        r (N[j]'(by omega)) (T[t]'(by omega)))
    (hbet : ∀ i (hi : i < n.val) j (hj : j < n.val),
      ruleFactOf (between.val[i * n.val + j]'(idx_mul_add_lt hi hj hblen)) =
        r (N[i]'(by omega)) (N[j]'(by omega))) :
    rule.reach.has_path_back n m directT fromX toT between must ⦃ b =>
      b = Calculus.Rule.hasPathBackFuel N (fun a b => edgePred must (r a b)) n.val T x ⦄ := by
  unfold rule.reach.has_path_back
  have hdt0 : (0#usize).val + m.val ≤ directT.val.length := by simpa using hdt
  have hdm0 : (0#usize).val + m.val ≤ Usize.max := by scalar_tac
  step with rule_any_target_row_spec m directT 0#usize must hdt0 hdm0 as ⟨ed, hed⟩
  have hed_eq : ed = T.any (fun y => edgePred must (r x y)) := by
    apply Bool.eq_iff_iff.mpr
    rw [hed, List.any_eq_true]
    constructor
    · rintro ⟨t, ht, hte⟩
      refine ⟨T[t]'(by omega), List.getElem_mem (by omega), ?_⟩
      simpa [hdir t ht] using hte
    · rintro ⟨y, hyT, hxy⟩
      obtain ⟨t, ht, rfl⟩ := List.getElem_of_mem hyT
      have htm : t < m.val := by omega
      exact ⟨t, htm, by simpa [hdir t htm] using hxy⟩
  cases ed with
  | true =>
    simp only [↓reduceIte, WP.spec_ok, Calculus.Rule.hasPathBackFuel, ← hed_eq, Bool.true_or]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    step with rule_init_bwd_spec n m toT must htt hmaxT as ⟨init, hinitLen, hinit⟩
    have hinv0 : ∀ j (hj : j < n.val) (hj' : j < init.val.length),
        init.val[j] = true ↔
          N[j]'(by omega) ∈ Calculus.Rule.reachBackSet N (fun a b => edgePred must (r a b))
            0 (N.filter (fun a => T.any (fun y => edgePred must (r a y)))) := by
      intro j hj hj'
      simp only [Calculus.Rule.reachBackSet, List.mem_filter, List.any_eq_true]
      rw [hinit j hj hj']
      constructor
      · rintro ⟨t, ht, hjt⟩
        refine ⟨List.getElem_mem (by omega), T[t]'(by omega), List.getElem_mem (by omega), ?_⟩
        rw [← hto j hj t ht]; exact hjt
      · rintro ⟨_, y, hyT, hjy⟩
        obtain ⟨t, ht, rfl⟩ := List.getElem_of_mem hyT
        have htm : t < m.val := by omega
        exact ⟨t, htm, by rw [hto j hj t htm]; exact hjy⟩
    step with rule_has_path_back_loop_spec N T r n between must init 0#usize
      hn (by simp) hblen hmaxB hbet ⟨hinitLen, hinv0⟩ as ⟨canR, hrlen, hcanR⟩
    have hdv : (alloc.vec.Vec.deref canR).val = canR.val := by
      simp [alloc.vec.Vec.deref, Slice.from_val]
    apply WP.spec_mono (rule_any_from_x_spec n fromX (alloc.vec.Vec.deref canR) must
      (by rw [hdv]; exact hrlen) hfx)
    intro b hb
    apply Bool.eq_iff_iff.mpr
    rw [hb]
    simp only [hdv, Calculus.Rule.hasPathBackFuel, ← hed_eq, Bool.false_or, List.any_eq_true]
    constructor
    · rintro ⟨j, hj, hrj, hfj⟩
      refine ⟨N[j]'(by omega), (hcanR j hj (by omega)).mp hrj, ?_⟩
      rw [← hfrom j hj]; exact hfj
    · rintro ⟨a, ha, hxa⟩
      have haN : a ∈ N := by
        cases hnv : n.val with
        | zero => rw [hnv] at ha; exact (List.mem_filter.mp ha).1
        | succ _ => rw [hnv] at ha; exact (List.mem_filter.mp ha).1
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem haN
      have hjn : j < n.val := by omega
      refine ⟨j, hjn, (hcanR j hjn (by omega)).mpr ha, ?_⟩
      rw [hfrom j hjn]; exact hxa

/-- `rule.reach.reach_back` computes backward reachability over `T` (`reach_back_computes`, #1758). -/
theorem rule_reach_back_computes (N T : List Nat) (r : Nat → Nat → Calculus.Tri) (x : Nat)
    (whole : Bool) (n m : Usize) (directT fromX toT between : Slice guard.Fact)
    (hn : n.val = N.length) (hm : m.val = T.length)
    (hdt : m.val ≤ directT.val.length) (hfx : n.val ≤ fromX.val.length)
    (htt : n.val * m.val ≤ toT.val.length) (hblen : n.val * n.val ≤ between.val.length)
    (hmaxT : n.val * m.val ≤ Usize.max) (hmaxB : n.val * n.val ≤ Usize.max)
    (hdir : ∀ t (ht : t < m.val), ruleFactOf (directT.val[t]'(by omega)) = r x (T[t]'(by omega)))
    (hfrom : ∀ j (hj : j < n.val), ruleFactOf (fromX.val[j]'(by omega)) = r x (N[j]'(by omega)))
    (hto : ∀ j (hj : j < n.val) t (ht : t < m.val),
      ruleFactOf (toT.val[j * m.val + t]'(idx_mul_add_lt hj ht htt)) =
        r (N[j]'(by omega)) (T[t]'(by omega)))
    (hbet : ∀ i (hi : i < n.val) j (hj : j < n.val),
      ruleFactOf (between.val[i * n.val + j]'(idx_mul_add_lt hi hj hblen)) =
        r (N[i]'(by omega)) (N[j]'(by omega))) :
    rule.reach.reach_back whole n m directT fromX toT between ⦃ res =>
      ruleFactOf res = Calculus.Rule.someT true (T.map (fun y => Calculus.Rule.reachT N whole r x y)) ⦄ := by
  have hrb := Calculus.Rule.reach_back_computes N whole r n.val T x (by omega)
  rw [← hrb]
  unfold rule.reach.reach_back
  split
  · rename_i hm0
    have hT0 : T = [] := List.eq_nil_of_length_eq_zero (by scalar_tac)
    simp [WP.spec_ok, ruleFactOf, Calculus.Rule.reachBackFuel, hT0]
  · rename_i hmne
    have hTne : T.isEmpty = false := by
      cases T with
      | nil => exfalso; apply hmne; scalar_tac
      | cons _ _ => rfl
    step with rule_has_path_back_spec N T r x n m directT fromX toT between true
      hn hm hdt hfx htt hblen hmaxT hmaxB hdir hfrom hto hbet as ⟨hy, hhy⟩
    cases hy with
    | true =>
      simp only [↓reduceIte, WP.spec_ok, ruleFactOf, Calculus.Rule.reachBackFuel, hTne,
        Bool.false_eq_true]
      have : Calculus.Rule.hasPathBackFuel N (fun a b => decide (r a b = .yes)) n.val T x = true := by
        simpa [edgePred] using hhy.symm
      simp [this]
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      have hyf : Calculus.Rule.hasPathBackFuel N (fun a b => decide (r a b = .yes)) n.val T x = false := by
        simpa [edgePred] using hhy.symm
      cases whole with
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, ruleFactOf,
          Calculus.Rule.reachBackFuel, hTne, hyf, Bool.false_and]
      | true =>
        simp only [↓reduceIte]
        step with rule_has_path_back_spec N T r x n m directT fromX toT between false
          hn hm hdt hfx htt hblen hmaxT hmaxB hdir hfrom hto hbet as ⟨hmay, hhmay⟩
        have hmf : Calculus.Rule.hasPathBackFuel N (fun a b => decide (r a b ≠ .no)) n.val T x = hmay := by
          simpa [edgePred] using hhmay.symm
        cases hmay <;>
          simp only [WP.spec_ok, ruleFactOf, Calculus.Rule.reachBackFuel, hTne, hyf, hmf,
            Bool.not_true, Bool.not_false, Bool.and_true, Bool.and_false, Bool.false_eq_true, ↓reduceIte]

end Writfold.Core.Conform
