import Extracted.WritfoldCore.Rule.Acyclic
import Calculus.KindGraph
import Writfold.Conform.RuleReach

/-!
# Conformance of `writfold_core::rule::acyclic` to `Calculus.KindGraph` (#1755)

Links `cell_fact`, `row_facts`, `col_facts`, `self_reach`, `acyclic`, and
`acyclic_write_admits` to `Calculus.KindGraph.{selfReach, acyclicSpec, acyclicWriteAdmits}`,
reusing `rule_reach_computes` from `Writfold.Conform.RuleReach`.
-/

open Aeneas Aeneas.Std Result
open writfold_core
open Calculus Calculus.KindGraph

namespace Writfold.Core.Conform

/-- Matrix-to-function view of an `n × n` `Slice guard.Fact` (defaulting to `.unknown`). -/
def betweenFactFn (n : Nat) (between : Slice guard.Fact) (r c : Nat) : Calculus.Tri :=
  if h : r * n + c < between.val.length then ruleFactOf (between.val[r * n + c]) else .unknown

private theorem ac_getElem_eq {α : Type} {l : List α} {i j : Nat}
    (hij : i = j) (hj : j < l.length) : l[i]'(by omega) = l[j] := by
  subst hij; rfl

theorem ac_cell_fact_spec (n : Usize) (between : Slice guard.Fact) (r c : Usize)
    (hr : r.val < n.val) (hc : c.val < n.val) (hmax : n.val * n.val ≤ Usize.max) :
    rule.acyclic.cell_fact n between r c ⦃ f =>
      ruleFactOf f = betweenFactFn n.val between r.val c.val ⦄ := by
  unfold rule.acyclic.cell_fact
  have hmul_le : r.val * n.val ≤ Usize.max :=
    Nat.le_trans (Nat.mul_le_mul_right n.val (Nat.le_of_lt hr)) hmax
  step with rule_sat_mul_spec r n as ⟨p, hp⟩
  have hpv : p.val = r.val * n.val := by omega
  have hadd_le : p.val + c.val ≤ Usize.max := by
    have : r.val * n.val + n.val ≤ n.val * n.val := by
      rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hr
    omega
  have hsat : (core.num.Usize.saturating_add p c).val = r.val * n.val + c.val := by
    rw [usize_sat_add_val p c hadd_le, hpv]
  simp only [lift, bind_ok]
  split
  · rename_i hlt
    have hlt' : (core.num.Usize.saturating_add p c).val < between.val.length := by
      change (core.num.Usize.saturating_add p c).val < (Slice.len between).val at hlt
      simpa [Slice.len] using hlt
    have hl : r.val * n.val + c.val < between.val.length := by omega
    step as ⟨f, hf⟩
    unfold betweenFactFn
    rw [dif_pos hl]
    have heq : between.val[r.val * n.val + c.val]'hl = f :=
      (ac_getElem_eq hsat.symm (by omega)).trans hf.symm
    rw [heq]
  · rename_i hge
    have hge' : ¬((core.num.Usize.saturating_add p c).val < between.val.length) := by
      change ¬((core.num.Usize.saturating_add p c).val < (Slice.len between).val) at hge
      simpa [Slice.len] using hge
    have hl : ¬(r.val * n.val + c.val < between.val.length) := by omega
    simp only [WP.spec_ok, ruleFactOf]
    unfold betweenFactFn
    rw [dif_neg hl]

theorem ac_row_facts_loop_spec (n : Usize) (between : Slice guard.Fact) (src : Usize)
    (out : alloc.vec.Vec guard.Fact) (j : Usize)
    (hsrc : src.val < n.val) (hj : j.val ≤ n.val) (hlen : out.val.length = j.val)
    (hmax : n.val * n.val ≤ Usize.max)
    (hacc : ∀ m (hm : m < j.val),
      ruleFactOf (out.val[m]'(by omega)) = betweenFactFn n.val between src.val m) :
    rule.acyclic.row_facts_loop n between src out j ⦃ res =>
      res.val.length = n.val ∧
      ∀ m (hm : m < n.val) (hm' : m < res.val.length),
        ruleFactOf (res.val[m]) = betweenFactFn n.val between src.val m ⦄ := by
  unfold rule.acyclic.row_facts_loop
  apply loop.spec_decr_nat (fun q : alloc.vec.Vec guard.Fact × Usize => n.val - q.2.val)
    (fun q : alloc.vec.Vec guard.Fact × Usize => q.2.val ≤ n.val ∧ q.1.val.length = q.2.val ∧
      ∀ m (hm : m < q.2.val) (hm' : m < q.1.val.length),
        ruleFactOf (q.1.val[m]) = betweenFactFn n.val between src.val m)
  · rintro ⟨cur, k⟩ ⟨hk, hclen, hck⟩
    dsimp only at hk hclen hck
    unfold rule.acyclic.row_facts_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkn : k.val < n.val := by scalar_tac
      step with ac_cell_fact_spec n between src k hsrc hkn hmax as ⟨f, hf⟩
      have hpush : cur.val.length < Usize.max := by scalar_tac
      step with alloc.vec.Vec.push_spec as ⟨cur', hcur'⟩
      step as ⟨k', hk'⟩
      have hkv : k'.val = k.val + 1 := by scalar_tac
      have hlen' : cur'.val.length = k'.val := by simp [hcur', hclen, hkv]
      refine ⟨by omega, hlen', ?_, by omega⟩
      intro m hm hm'
      have h1 : cur'.val[m] = (cur.val ++ [f])[m]'(by simp [hclen]; omega) := by
        simp only [hcur']
      rw [h1]
      by_cases hmk : m < k.val
      · rw [List.getElem_append_left (by omega)]
        exact hck m hmk (by omega)
      · have hmeq : m = k.val := by omega
        subst hmeq
        rw [List.getElem_append_right (by omega)]
        simp [hclen, hf]
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨by omega, fun m hm hm' => hck m (by omega) hm'⟩
  · exact ⟨hj, hlen, fun m hm _ => hacc m hm⟩

theorem ac_col_facts_loop_spec (n : Usize) (between : Slice guard.Fact) (dst : Usize)
    (out : alloc.vec.Vec guard.Fact) (i : Usize)
    (hdst : dst.val < n.val) (hi : i.val ≤ n.val) (hlen : out.val.length = i.val)
    (hmax : n.val * n.val ≤ Usize.max)
    (hacc : ∀ m (hm : m < i.val),
      ruleFactOf (out.val[m]'(by omega)) = betweenFactFn n.val between m dst.val) :
    rule.acyclic.col_facts_loop n between dst out i ⦃ res =>
      res.val.length = n.val ∧
      ∀ m (hm : m < n.val) (hm' : m < res.val.length),
        ruleFactOf (res.val[m]) = betweenFactFn n.val between m dst.val ⦄ := by
  unfold rule.acyclic.col_facts_loop
  apply loop.spec_decr_nat (fun q : alloc.vec.Vec guard.Fact × Usize => n.val - q.2.val)
    (fun q : alloc.vec.Vec guard.Fact × Usize => q.2.val ≤ n.val ∧ q.1.val.length = q.2.val ∧
      ∀ m (hm : m < q.2.val) (hm' : m < q.1.val.length),
        ruleFactOf (q.1.val[m]) = betweenFactFn n.val between m dst.val)
  · rintro ⟨cur, k⟩ ⟨hk, hclen, hck⟩
    dsimp only at hk hclen hck
    unfold rule.acyclic.col_facts_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkn : k.val < n.val := by scalar_tac
      step with ac_cell_fact_spec n between k dst hkn hdst hmax as ⟨f, hf⟩
      have hpush : cur.val.length < Usize.max := by scalar_tac
      step with alloc.vec.Vec.push_spec as ⟨cur', hcur'⟩
      step as ⟨k', hk'⟩
      have hkv : k'.val = k.val + 1 := by scalar_tac
      have hlen' : cur'.val.length = k'.val := by simp [hcur', hclen, hkv]
      refine ⟨by omega, hlen', ?_, by omega⟩
      intro m hm hm'
      have h1 : cur'.val[m] = (cur.val ++ [f])[m]'(by simp [hclen]; omega) := by
        simp only [hcur']
      rw [h1]
      by_cases hmk : m < k.val
      · rw [List.getElem_append_left (by omega)]
        exact hck m hmk (by omega)
      · have hmeq : m = k.val := by omega
        subst hmeq
        rw [List.getElem_append_right (by omega)]
        simp [hclen, hf]
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨by omega, fun m hm hm' => hck m (by omega) hm'⟩
  · exact ⟨hi, hlen, fun m hm _ => hacc m hm⟩

theorem ac_self_reach_spec (whole : Bool) (n : Usize) (between : Slice guard.Fact) (x : Usize)
    (hx : x.val < n.val) (hblen : n.val * n.val ≤ between.val.length)
    (hmax : n.val * n.val ≤ Usize.max) :
    rule.acyclic.self_reach whole n between x ⦃ f =>
      ruleFactOf f = Calculus.KindGraph.selfReach whole n.val (betweenFactFn n.val between) x.val ⦄ := by
  unfold rule.acyclic.self_reach
  step with ac_cell_fact_spec n between x x hx hx hmax as ⟨dir, hdir⟩
  step with ac_row_facts_loop_spec n between x (alloc.vec.Vec.new guard.Fact) 0#usize
    hx (by simp) (by simp [alloc.vec.Vec.new]) hmax (by intro m hm; simp at hm)
    as ⟨fromX, hfxlen, hfxe⟩
  step with ac_col_facts_loop_spec n between x (alloc.vec.Vec.new guard.Fact) 0#usize
    hx (by simp) (by simp [alloc.vec.Vec.new]) hmax (by intro m hm; simp at hm)
    as ⟨toX, htxlen, htxe⟩
  have hfx' : n.val ≤ (alloc.vec.Vec.deref fromX).val.length := by simp [alloc.vec.Vec.deref, hfxlen]
  have htx' : n.val ≤ (alloc.vec.Vec.deref toX).val.length := by simp [alloc.vec.Vec.deref, htxlen]
  apply WP.spec_mono
    (rule_reach_computes (List.range n.val) (betweenFactFn n.val between) x.val x.val
      whole n dir (alloc.vec.Vec.deref fromX) (alloc.vec.Vec.deref toX) between
      (by simp) hfx' htx' hblen hmax hdir
      (by
        intro j hj
        have hdj : (alloc.vec.Vec.deref fromX).val[j]'(by omega) = fromX.val[j]'(by omega) := by
          simp [alloc.vec.Vec.deref]
        rw [hdj, hfxe j hj (by omega), List.getElem_range])
      (by
        intro j hj
        have hdj : (alloc.vec.Vec.deref toX).val[j]'(by omega) = toX.val[j]'(by omega) := by
          simp [alloc.vec.Vec.deref]
        rw [hdj, htxe j hj (by omega), List.getElem_range])
      (by
        intro i hi j hj
        have hij : i * n.val + j < between.val.length := by
          have : i * n.val + n.val ≤ n.val * n.val := by
            rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hi
          omega
        simp only [List.getElem_range, betweenFactFn, hij, ↓reduceDIte]))
  intro res hres
  rw [hres, selfReach]
  exact (Calculus.Rule.reach_computes (List.range n.val) whole (betweenFactFn n.val between)
    n.val x.val x.val (by simp)).symm

theorem ac_acyclic_loop_spec (whole : Bool) (n : Usize) (between : Slice guard.Fact)
    (allUnmet : Bool) (x : Usize)
    (hx : x.val ≤ n.val) (hblen : n.val * n.val ≤ between.val.length)
    (hmax : n.val * n.val ≤ Usize.max)
    (hnoYes : ∀ k, k < x.val → selfReach whole n.val (betweenFactFn n.val between) k ≠ .yes)
    (hall : allUnmet = true ↔
      ∀ k, k < x.val → selfReach whole n.val (betweenFactFn n.val between) k = .no) :
    rule.acyclic.acyclic_loop whole n between allUnmet x ⦃ res =>
      ruleFactOf res = acyclicSpec whole n.val (betweenFactFn n.val between) ⦄ := by
  unfold rule.acyclic.acyclic_loop
  apply loop.spec_decr_nat (fun q : Bool × Usize => n.val - q.2.val)
    (fun q : Bool × Usize => q.2.val ≤ n.val ∧
      (∀ k, k < q.2.val → selfReach whole n.val (betweenFactFn n.val between) k ≠ .yes) ∧
      (q.1 = true ↔
        ∀ k, k < q.2.val → selfReach whole n.val (betweenFactFn n.val between) k = .no))
  · rintro ⟨au, k⟩ ⟨hk, hny, hau⟩
    dsimp only at hk hny hau
    unfold rule.acyclic.acyclic_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkn : k.val < n.val := by scalar_tac
      step with ac_self_reach_spec whole n between k hkn hblen hmax as ⟨f, hf⟩
      cases f with
      | Met =>
        simp only [WP.spec_ok, ruleFactOf]
        have hsy : selfReach whole n.val (betweenFactFn n.val between) k.val = .yes := hf.symm
        exact (cycle_is_witness whole n.val (betweenFactFn n.val between) k.val hkn hsy).symm
      | Unmet =>
        step as ⟨k', hk'⟩
        have hsn : selfReach whole n.val (betweenFactFn n.val between) k.val = .no := hf.symm
        have hkv : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, ?_, by omega⟩
        · intro j hj
          by_cases hjk : j < k.val
          · exact hny j hjk
          · have : j = k.val := by omega
            subst this; rw [hsn]; decide
        · constructor
          · intro ha j hj
            by_cases hjk : j < k.val
            · exact hau.mp ha j hjk
            · have : j = k.val := by omega
              subst this; exact hsn
          · intro hall'
            exact hau.mpr fun j hj => hall' j (by omega)
      | Unknown =>
        step as ⟨k', hk'⟩
        have hsu : selfReach whole n.val (betweenFactFn n.val between) k.val = .unknown := hf.symm
        have hkv : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, ?_, by omega⟩
        · intro j hj
          by_cases hjk : j < k.val
          · exact hny j hjk
          · have : j = k.val := by omega
            subst this; rw [hsu]; decide
        · constructor
          · intro h; cases h
          · intro hall'
            have := hall' k.val (by omega)
            rw [hsu] at this; cases this
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      have hnoAny : (List.range n.val).any (fun j =>
          decide (selfReach whole n.val (betweenFactFn n.val between) j = .yes)) = false := by
        rw [Bool.eq_false_iff]
        intro hany
        rw [List.any_eq_true] at hany
        obtain ⟨j, hj, hje⟩ := hany
        simp only [decide_eq_true_eq] at hje
        exact hny j (by have := List.mem_range.mp hj; omega) hje
      have hallEq : (List.range n.val).all (fun j =>
          decide (selfReach whole n.val (betweenFactFn n.val between) j = .no)) = au := by
        cases au with
        | true =>
          rw [List.all_eq_true]
          intro j hj
          simp only [decide_eq_true_eq]
          exact hau.mp rfl j (by have := List.mem_range.mp hj; omega)
        | false =>
          rw [Bool.eq_false_iff]
          intro hall'
          rw [List.all_eq_true] at hall'
          have htrue : true = false := (hau.mpr fun j hj => by
            have := hall' j (List.mem_range.mpr (by omega))
            simpa using this).symm
          cases htrue
      cases whole <;> cases au <;>
        simp [WP.spec_ok, ruleFactOf, acyclicSpec, hnoAny, hallEq]
  · exact ⟨hx, hnoYes, hall⟩

/-- `rule.acyclic.cell_fact` conforms to `Calculus.KindGraph.cellFact` (#1755). -/
theorem ac_cell_fact_implements (n : Usize) (between : Slice guard.Fact) (r c : Usize)
    (hr : r.val < n.val) (hc : c.val < n.val) (hmax : n.val * n.val ≤ Usize.max) :
    rule.acyclic.cell_fact n between r c ⦃ f =>
      ruleFactOf f = Calculus.KindGraph.cellFact n.val (between.val.map ruleFactOf) r.val c.val ⦄ := by
  apply WP.spec_mono (ac_cell_fact_spec n between r c hr hc hmax)
  intro f hf
  rw [hf]
  unfold betweenFactFn Calculus.KindGraph.cellFact
  by_cases hl : r.val * n.val + c.val < between.val.length
  · rw [dif_pos hl]
    simp [List.getD_eq_getElem?_getD, hl]
  · rw [dif_neg hl]
    have hle : (between.val.map ruleFactOf).length ≤ r.val * n.val + c.val := by
      simp; omega
    simp [List.getD_eq_getElem?_getD, List.getElem?_eq_none hle]

/-- `rule.acyclic.acyclic` conforms to `Calculus.KindGraph.acyclicSpec` (#1755). -/
theorem ac_acyclic_spec (whole : Bool) (n : Usize) (between : Slice guard.Fact)
    (hblen : n.val * n.val ≤ between.val.length) (hmax : n.val * n.val ≤ Usize.max) :
    rule.acyclic.acyclic whole n between ⦃ res =>
      ruleFactOf res = Calculus.KindGraph.acyclicSpec whole n.val (betweenFactFn n.val between) ⦄ :=
  ac_acyclic_loop_spec whole n between true 0#usize (by simp) hblen hmax
    (by intro k hk; simp at hk) (by simp)

/-- `rule.acyclic.acyclic_write_admits` conforms to `Calculus.KindGraph.acyclicWriteAdmits` (#1755). -/
theorem ac_acyclic_write_admits_spec (sameEnds : Bool) (targetReaches : guard.Fact) :
    rule.acyclic.acyclic_write_admits sameEnds targetReaches ⦃ b =>
      b = Calculus.KindGraph.acyclicWriteAdmits sameEnds (ruleFactOf targetReaches) ⦄ := by
  unfold rule.acyclic.acyclic_write_admits
  cases sameEnds <;> cases targetReaches <;> simp [WP.spec_ok, ruleFactOf, acyclicWriteAdmits]

end Writfold.Core.Conform
