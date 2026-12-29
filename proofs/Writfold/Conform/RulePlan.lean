import Extracted.WritfoldCore.Rule.Cost
import Extracted.WritfoldCore.Rule.Plan
import Extracted.WritfoldCore.Rule.Var
import Writfold.Conform.RuleBase
import Writfold.Conform.RuleEval

/-!
# Conformance for `writfold_core::rule::plan` (`uses_var`, `shift_down_into`, `plan`, `cost`, #1758)

Proves `rule_uses_var_spec`, `rule_shift_down_into_spec`, `rule_plan_refines`
(linked to `Calculus.Rule.plan_refines`), and `rule_cost_bounds` (linked to
`Calculus.Rule.cost` and `Calculus.Rule.cost_bounds`).
-/

namespace Writfold.Core.Conform

open Aeneas Aeneas.Std Result writfold_core

private theorem spec_bind_cont_plan {α β : Type _} (m : Result α) (f : α → β) (P : β → Prop)
    (h : m ⦃ a => P (f a) ⦄) :
    (do let a ← m; ok (f a)) ⦃ b => P b ⦄ := by
  apply WP.spec_bind h
  intro a ha; simp [WP.spec_ok, ha]

private theorem getElem_idx_eq_plan {α : Type _} (l : List α) (i j : Nat)
    (hi : i < l.length) (hj : j < l.length) (h : i = j) : l[i]'hi = l[j]'hj := by
  subst h; rfl

private theorem astOf_unfold_plan (nodes : List rule.Node) (idx : Nat) (hidx : idx < nodes.length) :
    astOf nodes idx =
      match nodes[idx] with
      | .Un p v => .un p.val v.val
      | .Bin q l r => .bin q.val l.val r.val
      | .Same l r => .same l.val r.val
      | .Not c => if c.val < idx then .not (astOf nodes c.val) else .same 0 0
      | .And l r =>
        if l.val < idx then
          if r.val < idx then .and (astOf nodes l.val) (astOf nodes r.val)
          else .same 0 0
        else .same 0 0
      | .Some d b => if b.val < idx then .some d.val (astOf nodes b.val) else .same 0 0
      | .Reach d b s t =>
        if b.val < idx then .reach d.val (astOf nodes b.val) s.val t.val else .same 0 0 := by
  conv_lhs => unfold astOf
  simp only [hidx, ↓reduceDIte]
  cases nodes[idx] <;> rfl

private theorem usize_sat_sub_val (a b : Usize) :
    (core.num.Usize.saturating_sub a b).val = a.val - b.val := by
  simp only [core.num.Usize.saturating_sub, UScalar.saturating_sub, UScalar.val]
  rw [BitVec.toNat_ofNat]
  apply Nat.mod_eq_of_lt
  have : a.val < 2 ^ UScalarTy.Usize.numBits := by scalar_tac
  simp only [UScalar.val] at this; omega

/-- Static size of an AST (1 per node). -/
def astSize : Calculus.Rule.F → Nat
  | .un _ _ | .bin _ _ _ | .same _ _ => 1
  | .not f => 2 + astSize f
  | .and f g => 2 + astSize f + astSize g
  | .some _ f => 2 + astSize f
  | .reach _ f _ _ => 2 + astSize f

theorem astSize_pos (f : Calculus.Rule.F) : 1 ≤ astSize f := by
  cases f <;> simp [astSize] <;> omega

/-! ## Helpers (`take_var_tasks`, `copy_nodes`, `shift_idx`, `take_rewrite_tasks`, `take_usize`) -/

theorem rule_take_var_tasks_loop_spec (tasks : Slice rule.var.VarTask) (keep : Usize)
    (out : alloc.vec.Vec rule.var.VarTask) (i : Usize)
    (hk : keep.val ≤ tasks.val.length) (hi : i.val ≤ keep.val)
    (hout : out.val = tasks.val.take i.val) :
    rule.var.take_var_tasks_loop tasks keep out i ⦃ res => res.val = tasks.val.take keep.val ⦄ := by
  unfold rule.var.take_var_tasks_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec rule.var.VarTask × Usize => keep.val - x.2.val)
    (fun x : alloc.vec.Vec rule.var.VarTask × Usize =>
      x.2.val ≤ keep.val ∧ x.1.val = tasks.val.take x.2.val)
  · rintro ⟨acc, k⟩ ⟨hk1, hacc⟩
    dsimp only at hk1 hacc
    unfold rule.var.take_var_tasks_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkt : k.val < tasks.val.length := by scalar_tac
      have hltt : k < tasks.len := by scalar_tac
      simp only [hltt, ↓reduceIte]
      have hal : acc.val.length = k.val := by rw [hacc]; simp [Nat.min_eq_left (Nat.le_of_lt hkt)]
      step as ⟨vt, hvt⟩
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      have hk2 : k'.val = k.val + 1 := by scalar_tac
      rw [hacc', hacc, hk2, List.take_succ_eq_append_getElem hkt, hvt]
    · rename_i hge
      have hkeq : k.val = keep.val := by scalar_tac
      simp [WP.spec_ok, hacc, hkeq]
  · exact ⟨hi, hout⟩

theorem rule_take_var_tasks_spec (tasks : Slice rule.var.VarTask) (keep : Usize)
    (hk : keep.val ≤ tasks.val.length) :
    rule.var.take_var_tasks tasks keep ⦃ res => res.val = tasks.val.take keep.val ⦄ :=
  rule_take_var_tasks_loop_spec tasks keep (alloc.vec.Vec.new rule.var.VarTask) 0#usize hk
    (by simp) (by simp [alloc.vec.Vec.new])

theorem rule_copy_nodes_loop_spec (xs : Slice rule.Node) (out : alloc.vec.Vec rule.Node) (i : Usize)
    (hi : i.val ≤ xs.val.length) (hout : out.val = xs.val.take i.val) :
    rule.plan.copy_nodes_loop xs out i ⦃ res => res.val = xs.val ⦄ := by
  unfold rule.plan.copy_nodes_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec rule.Node × Usize => xs.val.length - x.2.val)
    (fun x : alloc.vec.Vec rule.Node × Usize => x.2.val ≤ xs.val.length ∧ x.1.val = xs.val.take x.2.val)
  · rintro ⟨acc, k⟩ ⟨hk, hacc⟩
    dsimp only at hk hacc
    unfold rule.plan.copy_nodes_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < xs.val.length := by scalar_tac
      have hal : acc.val.length = k.val := by rw [hacc]; simp [Nat.min_eq_left (Nat.le_of_lt hkl)]
      step as ⟨n, hn⟩
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      have hk1 : k'.val = k.val + 1 := by scalar_tac
      rw [hacc', hacc, hk1, List.take_succ_eq_append_getElem hkl, hn]
    · rename_i hge
      have hlen : k.val = xs.val.length := by scalar_tac
      simp [WP.spec_ok, hacc, hlen]
  · exact ⟨hi, hout⟩

theorem rule_copy_nodes_spec (xs : Slice rule.Node) :
    rule.plan.copy_nodes xs ⦃ res => res.val = xs.val ⦄ :=
  rule_copy_nodes_loop_spec xs (alloc.vec.Vec.new rule.Node) 0#usize (by simp)
    (by simp [alloc.vec.Vec.new])

theorem rule_shift_idx_spec (x cut : Usize) :
    rule.plan.shift_idx x cut ⦃ r => r.val = if cut.val < x.val then x.val - 1 else x.val ⦄ := by
  unfold rule.plan.shift_idx
  split
  · rename_i hgt
    have hgt' : cut.val < x.val := by scalar_tac
    step as ⟨r, hr⟩
    simp [WP.spec_ok, hgt', hr]
  · rename_i hle
    have hle' : ¬ cut.val < x.val := by scalar_tac
    simp [WP.spec_ok, hle']

theorem rule_take_rewrite_tasks_loop_spec (tasks : Slice rule.plan.RewriteTask) (keep : Usize)
    (out : alloc.vec.Vec rule.plan.RewriteTask) (i : Usize)
    (hk : keep.val ≤ tasks.val.length) (hi : i.val ≤ keep.val)
    (hout : out.val = tasks.val.take i.val) :
    rule.plan.take_rewrite_tasks_loop tasks keep out i ⦃ res => res.val = tasks.val.take keep.val ⦄ := by
  unfold rule.plan.take_rewrite_tasks_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec rule.plan.RewriteTask × Usize => keep.val - x.2.val)
    (fun x : alloc.vec.Vec rule.plan.RewriteTask × Usize =>
      x.2.val ≤ keep.val ∧ x.1.val = tasks.val.take x.2.val)
  · rintro ⟨acc, k⟩ ⟨hk1, hacc⟩
    dsimp only at hk1 hacc
    unfold rule.plan.take_rewrite_tasks_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkt : k.val < tasks.val.length := by scalar_tac
      have hltt : k < tasks.len := by scalar_tac
      simp only [hltt, ↓reduceIte]
      have hal : acc.val.length = k.val := by rw [hacc]; simp [Nat.min_eq_left (Nat.le_of_lt hkt)]
      step as ⟨rt, hrt⟩
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      have hk2 : k'.val = k.val + 1 := by scalar_tac
      rw [hacc', hacc, hk2, List.take_succ_eq_append_getElem hkt, hrt]
    · rename_i hge
      have hkeq : k.val = keep.val := by scalar_tac
      simp [WP.spec_ok, hacc, hkeq]
  · exact ⟨hi, hout⟩

theorem rule_take_rewrite_tasks_spec (tasks : Slice rule.plan.RewriteTask) (keep : Usize)
    (hk : keep.val ≤ tasks.val.length) :
    rule.plan.take_rewrite_tasks tasks keep ⦃ res => res.val = tasks.val.take keep.val ⦄ :=
  rule_take_rewrite_tasks_loop_spec tasks keep (alloc.vec.Vec.new rule.plan.RewriteTask) 0#usize hk
    (by simp) (by simp [alloc.vec.Vec.new])

theorem rule_take_usize_loop_spec (xs : Slice Usize) (keep : Usize)
    (out : alloc.vec.Vec Usize) (i : Usize)
    (hk : keep.val ≤ xs.val.length) (hi : i.val ≤ keep.val)
    (hout : out.val = xs.val.take i.val) :
    rule.plan.take_usize_loop xs keep out i ⦃ res => res.val = xs.val.take keep.val ⦄ := by
  unfold rule.plan.take_usize_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec Usize × Usize => keep.val - x.2.val)
    (fun x : alloc.vec.Vec Usize × Usize =>
      x.2.val ≤ keep.val ∧ x.1.val = xs.val.take x.2.val)
  · rintro ⟨acc, k⟩ ⟨hk1, hacc⟩
    dsimp only at hk1 hacc
    unfold rule.plan.take_usize_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkt : k.val < xs.val.length := by scalar_tac
      have hltt : k < xs.len := by scalar_tac
      simp only [hltt, ↓reduceIte]
      have hal : acc.val.length = k.val := by rw [hacc]; simp [Nat.min_eq_left (Nat.le_of_lt hkt)]
      step as ⟨u, hu⟩
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      have hk2 : k'.val = k.val + 1 := by scalar_tac
      rw [hacc', hacc, hk2, List.take_succ_eq_append_getElem hkt, hu]
    · rename_i hge
      have hkeq : k.val = keep.val := by scalar_tac
      simp [WP.spec_ok, hacc, hkeq]
  · exact ⟨hi, hout⟩

theorem rule_take_usize_spec (xs : Slice Usize) (keep : Usize)
    (hk : keep.val ≤ xs.val.length) :
    rule.plan.take_usize xs keep ⦃ res => res.val = xs.val.take keep.val ⦄ :=
  rule_take_usize_loop_spec xs keep (alloc.vec.Vec.new Usize) 0#usize hk
    (by simp) (by simp [alloc.vec.Vec.new])

/-! ## `uses_var` -/

def varTaskWeight (nodes : List rule.Node) (t : rule.var.VarTask) : Nat :=
  astSize (astOf nodes t.idx.val)

def varStackWeight (nodes : List rule.Node) (st : List rule.var.VarTask) : Nat :=
  (st.map (varTaskWeight nodes)).sum

theorem varStackWeight_ge_len (nodes : List rule.Node) (st : List rule.var.VarTask) :
    st.length ≤ varStackWeight nodes st := by
  induction st with
  | nil => simp [varStackWeight]
  | cons a rest ih =>
    simp only [varStackWeight, varTaskWeight, List.map_cons, List.sum_cons, List.length_cons]
    simp only [varStackWeight] at ih
    have := astSize_pos (astOf nodes a.idx.val)
    omega

theorem rule_uses_var_loop_spec (nodes : Slice rule.Node)
    (hwf : WellFormedNodes nodes.val)
    (stack : alloc.vec.Vec rule.var.VarTask)
    (hcap : varStackWeight nodes.val stack.val ≤ Usize.max)
    (hvalid : ∀ t ∈ stack.val, t.idx.val < nodes.val.length ∧
      t.var.val + astSize (astOf nodes.val t.idx.val) ≤ Usize.max) :
    rule.var.uses_var_loop nodes stack ⦃ b =>
      b = stack.val.any (fun t => (astOf nodes.val t.idx.val).usesVar t.var.val) ⦄ := by
  unfold rule.var.uses_var_loop
  apply loop.spec_decr_nat
    (fun s : alloc.vec.Vec rule.var.VarTask => varStackWeight nodes.val s.val)
    (fun s : alloc.vec.Vec rule.var.VarTask =>
      varStackWeight nodes.val s.val ≤ Usize.max ∧
      (∀ t ∈ s.val, t.idx.val < nodes.val.length ∧
        t.var.val + astSize (astOf nodes.val t.idx.val) ≤ Usize.max) ∧
      s.val.any (fun t => (astOf nodes.val t.idx.val).usesVar t.var.val) =
        stack.val.any (fun t => (astOf nodes.val t.idx.val).usesVar t.var.val))
  · intro s ⟨hsCap, hsVal, hsEq⟩
    unfold rule.var.uses_var_loop.body
    dsimp only
    step as ⟨emp, hemp⟩
    cases emp with
    | true =>
      have hnil : s.val = [] := List.eq_nil_of_length_eq_zero (by simpa using hemp)
      simp [WP.spec_ok, ← hsEq, hnil]
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      have hspos : 0 < s.val.length := by
        by_contra h0
        have hlen0 : s.val.length = 0 := by omega
        have : false = true := by rw [hemp]; exact hlen0
        cases this
      have hslV : s.len.val = s.val.length := rfl
      have h1v : (1#usize).val = 1 := rfl
      step as ⟨i1, hi1⟩
      step as ⟨top, htop⟩
      step as ⟨i3, hi3⟩
      have hdvS : (alloc.vec.Vec.deref s).val = s.val := by
        simp [alloc.vec.Vec.deref, Slice.from_val]
      step with rule_take_var_tasks_spec (alloc.vec.Vec.deref s) i3 (by rw [hdvS]; omega) as
        ⟨s1, hs1⟩
      have hs_split : s.val = s1.val ++ [top] := by
        rw [hs1, hdvS, htop]
        have h1 : s.val.length - 1 < s.val.length := by omega
        have := List.take_succ_eq_append_getElem h1
        have h2 : s.val.length - 1 + 1 = s.val.length := by omega
        rw [h2, List.take_length] at this
        have hi1' : i1.val = s.val.length - 1 := by omega
        have hi3' : i3.val = s.val.length - 1 := by omega
        simpa [hi1', hi3'] using this
      have hsw : varStackWeight nodes.val s.val =
          varStackWeight nodes.val s1.val + astSize (astOf nodes.val top.idx.val) := by
        rw [hs_split]; simp [varStackWeight, varTaskWeight, List.map_append, List.sum_append]
      have htopVal := hsVal top (by rw [hs_split]; simp)
      have hs1Val : ∀ t ∈ s1.val, t.idx.val < nodes.val.length ∧
          t.var.val + astSize (astOf nodes.val t.idx.val) ≤ Usize.max :=
        fun t ht => hsVal t (by rw [hs_split]; simp [ht])
      have htopLt : top.idx < nodes.len := htopVal.1
      simp only [htopLt, ↓reduceIte]
      have hwf_i := hwf top.idx.val htopVal.1
      step as ⟨node, hnode⟩
      have hast := astOf_unfold_plan nodes.val top.idx.val htopVal.1
      rw [← hnode] at hast hwf_i
      have hs1len : s1.val.length ≤ varStackWeight nodes.val s1.val := varStackWeight_ge_len _ _
      rw [hs_split, List.any_append, List.any_cons, List.any_nil, Bool.or_false] at hsEq
      cases node with
      | Un pred var =>
        rw [hast] at hsEq hsw
        by_cases heq : var = top.var
        · have heqv : var.val = top.var.val := congrArg (·.val) heq
          simp [heq, WP.spec_ok, ← hsEq, Calculus.Rule.F.usesVar, heqv]
        · have hnev : var.val ≠ top.var.val := fun h => heq (UScalar.eq_of_val_eq h)
          simp only [heq, ↓reduceIte, WP.spec_ok]
          refine ⟨by omega, hs1Val, ?_, by simp [astSize] at hsw; omega⟩
          simpa [Calculus.Rule.F.usesVar, hnev] using hsEq
      | Bin rel left right =>
        rw [hast] at hsEq hsw
        by_cases heq : left = top.var
        · have heqv : left.val = top.var.val := congrArg (·.val) heq
          simp [heq, WP.spec_ok, ← hsEq, Calculus.Rule.F.usesVar, heqv]
        · have hnev1 : left.val ≠ top.var.val := fun h => heq (UScalar.eq_of_val_eq h)
          by_cases heq2 : right = top.var
          · have heqv2 : right.val = top.var.val := congrArg (·.val) heq2
            simp [heq, heq2, WP.spec_ok, ← hsEq, Calculus.Rule.F.usesVar, heqv2]
          · have hnev2 : right.val ≠ top.var.val := fun h => heq2 (UScalar.eq_of_val_eq h)
            simp only [heq, heq2, ↓reduceIte, WP.spec_ok]
            refine ⟨by omega, hs1Val, ?_, by simp [astSize] at hsw; omega⟩
            simpa [Calculus.Rule.F.usesVar, hnev1, hnev2] using hsEq
      | Same left right =>
        rw [hast] at hsEq hsw
        by_cases heq : left = top.var
        · have heqv : left.val = top.var.val := congrArg (·.val) heq
          simp [heq, WP.spec_ok, ← hsEq, Calculus.Rule.F.usesVar, heqv]
        · have hnev1 : left.val ≠ top.var.val := fun h => heq (UScalar.eq_of_val_eq h)
          by_cases heq2 : right = top.var
          · have heqv2 : right.val = top.var.val := congrArg (·.val) heq2
            simp [heq, heq2, WP.spec_ok, ← hsEq, Calculus.Rule.F.usesVar, heqv2]
          · have hnev2 : right.val ≠ top.var.val := fun h => heq2 (UScalar.eq_of_val_eq h)
            simp only [heq, heq2, ↓reduceIte, WP.spec_ok]
            refine ⟨by omega, hs1Val, ?_, by simp [astSize] at hsw; omega⟩
            simpa [Calculus.Rule.F.usesVar, hnev1, hnev2] using hsEq
      | Not child =>
        have hclt : child.val < top.idx.val := hwf_i
        have hast' : astOf nodes.val top.idx.val = .not (astOf nodes.val child.val) := by
          simpa [hclt] using hast
        rw [hast'] at hsEq hsw htopVal
        simp only [astSize] at hsw htopVal
        have hs1_lt : s1.val.length < Usize.max := by
          have := astSize_pos (astOf nodes.val child.val); rw [hsw] at hsCap; omega
        step as ⟨s2, hs2⟩
        have hsw2 : varStackWeight nodes.val s2.val =
            varStackWeight nodes.val s1.val + astSize (astOf nodes.val child.val) := by
          rw [hs2]; simp [varStackWeight, varTaskWeight, List.map_append, List.sum_append]
        refine ⟨by omega, ?_, ?_, by omega⟩
        · intro t ht; rw [hs2, List.mem_append, List.mem_singleton] at ht
          rcases ht with ht | rfl
          · exact hs1Val t ht
          · exact ⟨Nat.lt_trans hclt htopVal.1, by dsimp only; omega⟩
        · rw [hs2, List.any_append, List.any_cons, List.any_nil, Bool.or_false]
          simpa [Calculus.Rule.F.usesVar] using hsEq
      | And left right =>
        have hllt : left.val < top.idx.val := hwf_i.1
        have hrlt : right.val < top.idx.val := hwf_i.2
        have hast' : astOf nodes.val top.idx.val =
            .and (astOf nodes.val left.val) (astOf nodes.val right.val) := by
          simpa [hllt, hrlt] using hast
        rw [hast'] at hsEq hsw htopVal
        simp only [astSize] at hsw htopVal
        have hcl_pos := astSize_pos (astOf nodes.val left.val)
        have hcr_pos := astSize_pos (astOf nodes.val right.val)
        have hs1_lt : s1.val.length + 1 < Usize.max := by rw [hsw] at hsCap; omega
        step as ⟨s2, hs2⟩
        have hs2l : s2.val.length < Usize.max := by simp [hs2]; rw [hsw] at hsCap; omega
        step as ⟨s3, hs3⟩
        have hsw3 : varStackWeight nodes.val s3.val =
            varStackWeight nodes.val s1.val + astSize (astOf nodes.val right.val) +
              astSize (astOf nodes.val left.val) := by
          rw [hs3, hs2]; simp [varStackWeight, varTaskWeight, List.map_append, List.sum_append]; omega
        refine ⟨by omega, ?_, ?_, by omega⟩
        · intro t ht; rw [hs3, hs2, List.mem_append, List.mem_append, List.mem_singleton, List.mem_singleton] at ht
          rcases ht with (ht | rfl) | rfl
          · exact hs1Val t ht
          · exact ⟨Nat.lt_trans hrlt htopVal.1, by dsimp only; omega⟩
          · exact ⟨Nat.lt_trans hllt htopVal.1, by dsimp only; omega⟩
        · rw [hs3, hs2, List.any_append, List.any_append, List.any_cons, List.any_cons, List.any_nil]
          simp only [Bool.or_false]
          rw [← hsEq, Calculus.Rule.F.usesVar]
          cases s1.val.any (fun t => (astOf nodes.val t.idx.val).usesVar t.var.val) <;>
            cases (astOf nodes.val left.val).usesVar top.var.val <;>
            cases (astOf nodes.val right.val).usesVar top.var.val <;> rfl
      | Some dom body =>
        have hblt : body.val < top.idx.val := hwf_i
        have hast' : astOf nodes.val top.idx.val = .some dom.val (astOf nodes.val body.val) := by
          simpa [hblt] using hast
        rw [hast'] at hsEq hsw htopVal
        simp only [astSize] at hsw htopVal
        have hsat : (core.num.Usize.saturating_add top.var 1#usize).val = top.var.val + 1 :=
          usize_sat_add_val top.var 1#usize (by omega)
        simp only [lift, bind_ok]
        have hs1_lt : s1.val.length < Usize.max := by
          have := astSize_pos (astOf nodes.val body.val); rw [hsw] at hsCap; omega
        step as ⟨s2, hs2⟩
        have hsw2 : varStackWeight nodes.val s2.val =
            varStackWeight nodes.val s1.val + astSize (astOf nodes.val body.val) := by
          rw [hs2]; simp [varStackWeight, varTaskWeight, List.map_append, List.sum_append]
        refine ⟨by omega, ?_, ?_, by omega⟩
        · intro t ht; rw [hs2, List.mem_append, List.mem_singleton] at ht
          rcases ht with ht | rfl
          · exact hs1Val t ht
          · exact ⟨Nat.lt_trans hblt htopVal.1, by simp [hsat]; omega⟩
        · rw [hs2, List.any_append, List.any_cons, List.any_nil, Bool.or_false]
          simpa [Calculus.Rule.F.usesVar, hsat] using hsEq
      | Reach dom body src dst =>
        have hblt : body.val < top.idx.val := hwf_i
        have hast' : astOf nodes.val top.idx.val =
            .reach dom.val (astOf nodes.val body.val) src.val dst.val := by
          simpa [hblt] using hast
        rw [hast'] at hsEq hsw htopVal
        simp only [astSize] at hsw htopVal
        by_cases heq : src = top.var
        · have heqv : src.val = top.var.val := congrArg (·.val) heq
          simp [heq, WP.spec_ok, ← hsEq, Calculus.Rule.F.usesVar, heqv]
        · have hnev1 : src.val ≠ top.var.val := fun h => heq (UScalar.eq_of_val_eq h)
          by_cases heq2 : dst = top.var
          · have heqv2 : dst.val = top.var.val := congrArg (·.val) heq2
            simp [heq, heq2, WP.spec_ok, ← hsEq, Calculus.Rule.F.usesVar, heqv2]
          · have hnev2 : dst.val ≠ top.var.val := fun h => heq2 (UScalar.eq_of_val_eq h)
            simp only [heq, heq2, ↓reduceIte]
            have h2v : (2#usize).val = 2 := rfl
            have hsat : (core.num.Usize.saturating_add top.var 2#usize).val = top.var.val + 2 :=
              usize_sat_add_val top.var 2#usize (by omega)
            simp only [lift, bind_ok]
            have hs1_lt : s1.val.length < Usize.max := by
              have := astSize_pos (astOf nodes.val body.val); omega
            step as ⟨s2, hs2⟩
            have hsw2 : varStackWeight nodes.val s2.val =
                varStackWeight nodes.val s1.val + astSize (astOf nodes.val body.val) := by
              rw [hs2]; simp [varStackWeight, varTaskWeight, List.map_append, List.sum_append]
            refine ⟨by omega, ?_, ?_, by omega⟩
            · intro t ht; rw [hs2, List.mem_append, List.mem_singleton] at ht
              rcases ht with ht | rfl
              · exact hs1Val t ht
              · exact ⟨Nat.lt_trans hblt htopVal.1, by simp [hsat]; omega⟩
            · rw [hs2, List.any_append, List.any_cons, List.any_nil, Bool.or_false]
              simpa [Calculus.Rule.F.usesVar, hnev1, hnev2, hsat] using hsEq
  · exact ⟨hcap, hvalid, rfl⟩

theorem rule_uses_var_spec (nodes : Slice rule.Node) (root target : Usize)
    (hwf : WellFormedNodes nodes.val) (hroot : root.val < nodes.val.length)
    (hcap : target.val + astSize (astOf nodes.val root.val) ≤ Usize.max) :
    rule.var.uses_var nodes root target ⦃ b =>
      b = (astOf nodes.val root.val).usesVar target.val ⦄ := by
  unfold rule.var.uses_var
  dsimp only
  have hnotge : ¬ root ≥ nodes.len := by scalar_tac
  simp only [hnotge, ↓reduceIte]
  step as ⟨st, hst⟩
  have hst_eq : st.val = [{ idx := root, var := target }] := by simp [hst, alloc.vec.Vec.new]
  apply WP.spec_mono (rule_uses_var_loop_spec nodes hwf st
    (by simp [hst_eq, varStackWeight, varTaskWeight]; omega)
    (by intro t ht; rw [hst_eq, List.mem_singleton] at ht; subst ht; exact ⟨hroot, hcap⟩))
  intro b hb
  simpa [hst_eq] using hb

/-! ## `cost` (`rule_cost_bounds`) -/

/-- Domain size lookup matching `rule.plan.cost`. -/
def sliceDomSize (ds : Slice Usize) (d : Nat) : Nat :=
  if h : d < ds.val.length then ds.val[d].val else 0

/-- `rule.cost.at_or` returns `xs[idx]` when in bounds, else `fallback`. -/
theorem rule_at_or_spec (xs : Slice Usize) (idx fallback : Usize) :
    rule.cost.at_or xs idx fallback ⦃ r =>
      r.val = if h : idx.val < xs.val.length then xs.val[idx.val].val else fallback.val ⦄ := by
  unfold rule.cost.at_or
  dsimp only
  split
  · rename_i hlt
    have hlt' : idx.val < xs.val.length := by scalar_tac
    step as ⟨v, hv⟩
    simp [hlt', hv]
  · rename_i hge
    have hge' : ¬ idx.val < xs.val.length := by scalar_tac
    simp [WP.spec_ok, hge']

/-- `rule.cost.cost_node` computes `Calculus.Rule.cost` for node `k` given prior costs. -/
theorem rule_cost_node_spec (domSizes costs : Slice Usize) (nodes : Slice rule.Node) (k : Usize)
    (node : rule.Node)
    (hwf : WellFormedNodes nodes.val) (hk : k.val < nodes.val.length)
    (hnode : node = nodes.val[k.val]'hk)
    (hmax : Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val k.val) ≤ Usize.max)
    (hclen : costs.val.length = k.val)
    (hcosts : ∀ j (hj : j < k.val) (hj' : j < costs.val.length),
      costs.val[j].val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val j)) :
    rule.cost.cost_node domSizes costs node ⦃ c =>
      c.val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val k.val) ⦄ := by
  have hwf_k := hwf k.val hk
  have hast := astOf_unfold_plan nodes.val k.val hk
  rw [← hnode] at hast hwf_k
  unfold rule.cost.cost_node
  cases node with
  | Un _ _ | Bin _ _ _ | Same _ _ =>
    simp [WP.spec_ok, hast, Calculus.Rule.cost]
  | Not child =>
    have hclt : child.val < k.val := hwf_k
    have hast' : astOf nodes.val k.val = .not (astOf nodes.val child.val) := by simpa [hclt] using hast
    rw [hast'] at hmax ⊢
    simp only [Calculus.Rule.cost] at hmax ⊢
    step with rule_at_or_spec costs child 1#usize as ⟨cc, hcc⟩
    have hccv : cc.val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val child.val) := by
      have hlt : child.val < costs.val.length := by omega
      simp only [hlt, ↓reduceDIte] at hcc
      rw [hcc]; exact hcosts child.val hclt hlt
    have h2v : (2#usize).val = 2 := rfl
    rw [usize_sat_add_val 2#usize cc (by omega), h2v, hccv]
  | And left right =>
    have hllt : left.val < k.val := hwf_k.1
    have hrlt : right.val < k.val := hwf_k.2
    have hast' : astOf nodes.val k.val =
        .and (astOf nodes.val left.val) (astOf nodes.val right.val) := by simpa [hllt, hrlt] using hast
    rw [hast'] at hmax ⊢
    simp only [Calculus.Rule.cost] at hmax ⊢
    step with rule_at_or_spec costs left 1#usize as ⟨cl, hcl⟩
    have hclv : cl.val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val left.val) := by
      have hlt : left.val < costs.val.length := by omega
      simp only [hlt, ↓reduceDIte] at hcl
      rw [hcl]; exact hcosts left.val hllt hlt
    have h2v : (2#usize).val = 2 := rfl
    have hs1 : (core.num.Usize.saturating_add 2#usize cl).val = 2 + cl.val :=
      usize_sat_add_val 2#usize cl (by omega)
    simp only [lift, bind_ok]
    step with rule_at_or_spec costs right 1#usize as ⟨cr, hcr⟩
    have hcrv : cr.val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val right.val) := by
      have hlt : right.val < costs.val.length := by omega
      simp only [hlt, ↓reduceDIte] at hcr
      rw [hcr]; exact hcosts right.val hrlt hlt
    rw [usize_sat_add_val _ cr (by omega), hs1, hclv, hcrv]
  | Some dom body =>
    have hblt : body.val < k.val := hwf_k
    have hast' : astOf nodes.val k.val = .some dom.val (astOf nodes.val body.val) := by
      simpa [hblt] using hast
    rw [hast'] at hmax ⊢
    simp only [Calculus.Rule.cost] at hmax ⊢
    step with rule_at_or_spec domSizes dom 0#usize as ⟨n, hn⟩
    have hnv : n.val = sliceDomSize domSizes dom.val := by
      simpa [sliceDomSize] using hn
    step with rule_at_or_spec costs body 1#usize as ⟨cb, hcb⟩
    have hcbv : cb.val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val body.val) := by
      have hlt : body.val < costs.val.length := by omega
      simp only [hlt, ↓reduceDIte] at hcb
      rw [hcb]; exact hcosts body.val hblt hlt
    step with rule_sat_mul_spec n cb as ⟨i4, hi4⟩
    have hi4' : i4.val = n.val * cb.val := by rw [hi4, Nat.min_eq_left (by rw [hnv, hcbv]; omega)]
    have h2v : (2#usize).val = 2 := rfl
    rw [usize_sat_add_val 2#usize i4 (by rw [hi4', hnv, hcbv]; omega), h2v, hi4', hnv, hcbv]
  | Reach dom body src dst =>
    have hblt : body.val < k.val := hwf_k
    have hast' : astOf nodes.val k.val = .reach dom.val (astOf nodes.val body.val) src.val dst.val := by
      simpa [hblt] using hast
    rw [hast'] at hmax ⊢
    simp only [Calculus.Rule.cost] at hmax ⊢
    step with rule_at_or_spec domSizes dom 0#usize as ⟨n, hn⟩
    have hnv : n.val = sliceDomSize domSizes dom.val := by
      simpa [sliceDomSize] using hn
    step with rule_at_or_spec costs body 1#usize as ⟨cb, hcb⟩
    have hcbv : cb.val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val body.val) := by
      have hlt : body.val < costs.val.length := by omega
      simp only [hlt, ↓reduceDIte] at hcb
      rw [hcb]; exact hcosts body.val hblt hlt
    have hcb_pos := cost_pos (sliceDomSize domSizes) (astOf nodes.val body.val)
    have hedges_max : 1 + n.val + n.val + n.val * n.val ≤ Usize.max := by
      rw [hnv]
      have hmul := Nat.le_mul_of_pos_right
        (1 + sliceDomSize domSizes dom.val + sliceDomSize domSizes dom.val +
          sliceDomSize domSizes dom.val * sliceDomSize domSizes dom.val)
        (Nat.lt_of_lt_of_le Nat.zero_lt_one hcb_pos)
      omega
    have h1v : (1#usize).val = 1 := rfl
    have h2v : (2#usize).val = 2 := rfl
    have hs4 : (core.num.Usize.saturating_add 1#usize n).val = 1 + n.val :=
      usize_sat_add_val 1#usize n (by omega)
    have hs5 : (core.num.Usize.saturating_add (core.num.Usize.saturating_add 1#usize n) n).val =
        1 + n.val + n.val := by rw [usize_sat_add_val _ n (by omega), hs4]
    simp only [lift, bind_ok]
    step with rule_sat_mul_spec n n as ⟨i6, hi6⟩
    have hi6' : i6.val = n.val * n.val := by rw [hi6, Nat.min_eq_left (by omega)]
    have hedges : (core.num.Usize.saturating_add
        (core.num.Usize.saturating_add (core.num.Usize.saturating_add 1#usize n) n) i6).val =
        1 + n.val + n.val + n.val * n.val := by
      rw [usize_sat_add_val _ i6 (by omega), hs5, hi6']
    step with rule_sat_mul_spec _ cb as ⟨i7, hi7⟩
    have hi7' : i7.val = (1 + n.val + n.val + n.val * n.val) * cb.val := by
      rw [hi7, hedges, Nat.min_eq_left (by rw [hnv, hcbv]; omega)]
    rw [usize_sat_add_val 2#usize i7 (by rw [hi7', hnv, hcbv]; omega), h2v, hi7', hnv, hcbv]

theorem rule_cost_loop_spec (domSizes : Slice Usize) (nodes : Slice rule.Node)
    (costs : alloc.vec.Vec Usize) (i : Usize)
    (hwf : WellFormedNodes nodes.val) (hi : i.val ≤ nodes.val.length)
    (hmax : ∀ j (hj : j < nodes.val.length),
      Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val j) ≤ Usize.max)
    (hclen : costs.val.length = i.val)
    (hcosts : ∀ j (hj : j < i.val) (hj' : j < costs.val.length),
      costs.val[j].val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val j)) :
    rule.cost.cost_loop domSizes nodes costs i ⦃ res =>
      res.val.length = nodes.val.length ∧
      ∀ j (hj : j < nodes.val.length) (hj' : j < res.val.length),
        res.val[j].val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val j) ⦄ := by
  unfold rule.cost.cost_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec Usize × Usize => nodes.val.length - x.2.val)
    (fun x : alloc.vec.Vec Usize × Usize =>
      x.2.val ≤ nodes.val.length ∧ x.1.val.length = x.2.val ∧
      ∀ j (hj : j < x.2.val) (hj' : j < x.1.val.length),
        x.1.val[j].val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val j))
  · rintro ⟨acc, k⟩ ⟨hk, halen, hacc⟩
    dsimp only at hk halen hacc
    unfold rule.cost.cost_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < nodes.val.length := by scalar_tac
      have hmax_k := hmax k.val hkl
      step as ⟨node, hnode⟩
      have hdvA : (alloc.vec.Vec.deref acc).val = acc.val := by
        simp [alloc.vec.Vec.deref, Slice.from_val]
      step with rule_cost_node_spec domSizes (alloc.vec.Vec.deref acc) nodes k node
        hwf hkl hnode hmax_k (by rw [hdvA]; exact halen)
        (fun j hj hj' => by simpa [hdvA] using hacc j hj (by rw [← hdvA]; exact hj')) as ⟨c, hc⟩
      have hal : acc.val.length < Usize.max := by scalar_tac
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      have hk1 : k'.val = k.val + 1 := by scalar_tac
      have hal' : acc'.val.length = k'.val := by simp [hacc', halen, hk1]
      refine ⟨by scalar_tac, hal', ?_, by scalar_tac⟩
      intro j hj hj'
      by_cases hjk : j < k.val
      · have hjacc : j < acc.val.length := by omega
        have hget : acc'.val[j] = acc.val[j] := by simp [hacc', List.getElem_append_left hjacc]
        rw [hget]; exact hacc j hjk hjacc
      · have hjeq : j = k.val := by omega
        subst hjeq
        have hget : acc'.val[k.val] = c := by simp [hacc', halen]
        rw [hget]; exact hc
    · rename_i hge
      have hkn : k.val = nodes.val.length := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨by omega, fun j hj hj' => hacc j (by omega) hj'⟩
  · exact ⟨hi, hclen, hcosts⟩

/-- `rule.cost.cost` computes `Calculus.Rule.cost` and bounds `Calculus.Rule.work` (`cost_bounds`, #1758). -/
theorem rule_cost_bounds (domSizes : Slice Usize) (nodes : Slice rule.Node) (root : Usize)
    (v : Calculus.Rule.View)
    (hwf : WellFormedNodes nodes.val) (hroot : root.val < nodes.val.length)
    (hdom : ∀ d, (v.recs d).length ≤ sliceDomSize domSizes d)
    (hmax : ∀ j (hj : j < nodes.val.length),
      Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val j) ≤ Usize.max) :
    rule.cost.cost domSizes nodes root ⦃ c =>
      c.val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val root.val) ∧
      Calculus.Rule.work v (astOf nodes.val root.val) ≤ c.val ⦄ := by
  unfold rule.cost.cost
  dsimp only
  have hnotge : ¬ root ≥ nodes.len := by scalar_tac
  simp only [hnotge, ↓reduceIte]
  step with rule_cost_loop_spec domSizes nodes (alloc.vec.Vec.new Usize) 0#usize
    hwf (by simp) hmax (by simp [alloc.vec.Vec.new]) (by intro j hj; simp at hj) as
    ⟨costs, hclen, hcosts⟩
  have hrlt : root.val < costs.val.length := by omega
  step as ⟨c, hc⟩
  have hce : c.val = Calculus.Rule.cost (sliceDomSize domSizes) (astOf nodes.val root.val) := by
    rw [hc]; exact hcosts root.val hroot hrlt
  exact ⟨hce, hce ▸ Calculus.Rule.cost_bounds v (sliceDomSize domSizes) hdom (astOf nodes.val root.val)⟩

/-! ## `shift_down_into` and `plan` (`rule_shift_down_into_spec`, `rule_plan_refines`) -/

private theorem wellFormedNodes_append_one (out : List rule.Node) (n : rule.Node)
    (hwf : WellFormedNodes out)
    (hn : match n with
      | .Un _ _ | .Bin _ _ _ | .Same _ _ => True
      | .Not c => c.val < out.length
      | .And l r => l.val < out.length ∧ r.val < out.length
      | .Some _ b => b.val < out.length
      | .Reach _ b _ _ => b.val < out.length) :
    WellFormedNodes (out ++ [n]) := by
  intro i hi
  by_cases hlt : i < out.length
  · have hget : (out ++ [n])[i]'hi = out[i]'hlt := List.getElem_append_left hlt
    rw [hget]; exact hwf i hlt
  · have heq : i = out.length := by simp at hi; omega
    subst heq
    have hget : (out ++ [n])[out.length]'hi = n := by simp
    rw [hget]; exact hn

private theorem astOf_append_last (out : List rule.Node) (n : rule.Node)
    (hwf : WellFormedNodes out) :
    astOf (out ++ [n]) out.length =
      match n with
      | .Un p v => .un p.val v.val
      | .Bin q l r => .bin q.val l.val r.val
      | .Same l r => .same l.val r.val
      | .Not c => if c.val < out.length then .not (astOf out c.val) else .same 0 0
      | .And l r =>
        if l.val < out.length then
          if r.val < out.length then .and (astOf out l.val) (astOf out r.val)
          else .same 0 0
        else .same 0 0
      | .Some d b => if b.val < out.length then .some d.val (astOf out b.val) else .same 0 0
      | .Reach d b s t =>
        if b.val < out.length then .reach d.val (astOf out b.val) s.val t.val else .same 0 0 := by
  conv_lhs => unfold astOf
  have hlt : out.length < (out ++ [n]).length := by simp
  simp only [hlt, ↓reduceDIte, List.getElem_append_right (Nat.le_refl _), Nat.sub_self,
    List.getElem_cons_zero]
  cases n with
  | Un _ _ | Bin _ _ _ | Same _ _ => rfl
  | Not c =>
    by_cases hc : c.val < out.length
    · simp only [hc, ↓reduceDIte, ↓reduceIte, astOf_extend out _ hwf c.val hc]
    · simp only [hc, ↓reduceDIte, ↓reduceIte]
  | And l r =>
    by_cases hl : l.val < out.length
    · by_cases hr : r.val < out.length
      · simp only [hl, hr, ↓reduceDIte, ↓reduceIte, astOf_extend out _ hwf l.val hl, astOf_extend out _ hwf r.val hr]
      · simp only [hl, hr, ↓reduceDIte, ↓reduceIte]
    · simp only [hl, ↓reduceDIte, ↓reduceIte]
  | Some d b =>
    by_cases hb : b.val < out.length
    · simp only [hb, ↓reduceDIte, ↓reduceIte, astOf_extend out _ hwf b.val hb]
    · simp only [hb, ↓reduceDIte, ↓reduceIte]
  | Reach d b s t =>
    by_cases hb : b.val < out.length
    · simp only [hb, ↓reduceDIte, ↓reduceIte, astOf_extend out _ hwf b.val hb]
    · simp only [hb, ↓reduceDIte, ↓reduceIte]

private theorem astSize_shiftDown (cut : Nat) (f : Calculus.Rule.F) :
    astSize (f.shiftDown cut) = astSize f := by
  induction f generalizing cut with
  | un _ _ | bin _ _ _ | same _ _ => rfl
  | not f ih => simp [Calculus.Rule.F.shiftDown, astSize, ih]
  | and f g ihf ihg => simp [Calculus.Rule.F.shiftDown, astSize, ihf, ihg]
  | some _ f ih => simp [Calculus.Rule.F.shiftDown, astSize, ih]
  | reach _ f _ _ ih => simp [Calculus.Rule.F.shiftDown, astSize, ih]

private theorem astSize_plan (f : Calculus.Rule.F) :
    astSize f.plan = astSize f := by
  induction f with
  | un _ _ | bin _ _ _ | same _ _ => rfl
  | not f ih => simp [Calculus.Rule.F.plan, astSize, ih]
  | and f g ihf ihg => simp [Calculus.Rule.F.plan, astSize, ihf, ihg]
  | reach _ f _ _ ih => simp [Calculus.Rule.F.plan, astSize, ih]
  | some d f ih =>
    simp only [Calculus.Rule.F.plan, astSize]
    cases hf : f.plan with
    | and a b =>
      have hab : astSize (.and a b) = astSize f := by rw [← hf, ih]
      simp only [astSize] at hab
      dsimp only
      split <;> simp only [astSize, astSize_shiftDown] <;> omega
    | un _ _ | bin _ _ _ | same _ _ | not _ | some _ _ | reach _ _ _ _ =>
      have h1 : astSize f.plan = astSize f := ih
      rw [hf] at h1
      dsimp only
      change 2 + astSize _ = 2 + astSize f
      rw [h1]

/-- Static weight of one `RewriteTask` (termination measure for both `shift_down_into` and `plan`). -/
def rwTaskWeight (nodes : List rule.Node) : rule.plan.RewriteTask → Nat
  | .Visit idx _ => astSize (astOf nodes idx.val)
  | .EmitNot | .EmitAnd | .EmitSome _ _ | .EmitReach _ _ _ => 1

/-- Total weight of a `RewriteTask` stack. -/
def rwStackWeight (nodes : List rule.Node) (work : List rule.plan.RewriteTask) : Nat :=
  (work.map (rwTaskWeight nodes)).sum

private theorem rwTaskWeight_pos (nodes : List rule.Node) (t : rule.plan.RewriteTask) :
    1 ≤ rwTaskWeight nodes t := by
  cases t with
  | Visit idx _ => exact astSize_pos _
  | _ => exact Nat.le_refl 1

private theorem rwStackWeight_ge_len (nodes : List rule.Node) (work : List rule.plan.RewriteTask) :
    work.length ≤ rwStackWeight nodes work := by
  induction work with
  | nil => simp [rwStackWeight]
  | cons a rest ih =>
    simp only [rwStackWeight, List.map_cons, List.sum_cons, List.length_cons]
    simp only [rwStackWeight] at ih
    have := rwTaskWeight_pos nodes a
    omega

private theorem rwStackWeight_append (nodes : List rule.Node) (a b : List rule.plan.RewriteTask) :
    rwStackWeight nodes (a ++ b) = rwStackWeight nodes a + rwStackWeight nodes b := by
  simp [rwStackWeight, List.map_append, List.sum_append]

private theorem refs_map_astOf_extend (out extra : List rule.Node) (hwf : WellFormedNodes out)
    (refs : List Usize) (hb : ∀ r ∈ refs, r.val < out.length) :
    refs.map (fun r => astOf (out ++ extra) r.val) = refs.map (fun r => astOf out r.val) := by
  apply List.map_congr_left
  intro r hr
  exact astOf_extend out extra hwf r.val (hb r hr)

/-- Small-step semantic relation for `shift_down_into`. -/
inductive ShiftRel (nodes : List rule.Node) :
    List rule.plan.RewriteTask → List Calculus.Rule.F → Calculus.Rule.F → Prop where
  | nil {res : Calculus.Rule.F} : ShiftRel nodes [] [res] res
  | visit {idx c : Usize} {rest : List rule.plan.RewriteTask}
      {fs : List Calculus.Rule.F} {res : Calculus.Rule.F}
      (hidx : idx.val < nodes.length)
      (hcut : c.val + astSize (astOf nodes idx.val) ≤ Usize.max) :
      ShiftRel nodes rest (fs ++ [(astOf nodes idx.val).shiftDown c.val]) res →
      ShiftRel nodes (.Visit idx c :: rest) fs res
  | emitNot {rest : List rule.plan.RewriteTask} {fs : List Calculus.Rule.F} {a res : Calculus.Rule.F} :
      ShiftRel nodes rest (fs ++ [.not a]) res →
      ShiftRel nodes (.EmitNot :: rest) (fs ++ [a]) res
  | emitAnd {rest : List rule.plan.RewriteTask} {fs : List Calculus.Rule.F} {a b res : Calculus.Rule.F} :
      ShiftRel nodes rest (fs ++ [.and a b]) res →
      ShiftRel nodes (.EmitAnd :: rest) (fs ++ [a, b]) res
  | emitSome {dom : Usize} {hoist : Bool} {rest : List rule.plan.RewriteTask}
      {fs : List Calculus.Rule.F} {a res : Calculus.Rule.F} :
      ShiftRel nodes rest (fs ++ [.some dom.val a]) res →
      ShiftRel nodes (.EmitSome dom hoist :: rest) (fs ++ [a]) res
  | emitReach {dom src dst : Usize} {rest : List rule.plan.RewriteTask}
      {fs : List Calculus.Rule.F} {a res : Calculus.Rule.F} :
      ShiftRel nodes rest (fs ++ [.reach dom.val a src.val dst.val]) res →
      ShiftRel nodes (.EmitReach dom src dst :: rest) (fs ++ [a]) res

set_option maxHeartbeats 800000 in
theorem rule_shift_down_into_loop_spec (nodes : Slice rule.Node)
    (hwf : WellFormedNodes nodes.val)
    (out0 : alloc.vec.Vec rule.Node) (work : alloc.vec.Vec rule.plan.RewriteTask)
    (refs : alloc.vec.Vec Usize) (res : Calculus.Rule.F)
    (cap : Nat) (hcapMax : cap ≤ Usize.max)
    (hwfOut0 : WellFormedNodes out0.val)
    (hRefsBnd : ∀ r ∈ refs.val, r.val < out0.val.length)
    (hOutCap : out0.val.length + rwStackWeight nodes.val work.val ≤ cap)
    (hRefCap : refs.val.length + rwStackWeight nodes.val work.val ≤ cap)
    (hrel : ShiftRel nodes.val work.val.reverse (refs.val.map (fun r => astOf out0.val r.val)) res) :
    rule.plan.shift_down_into_loop nodes out0 work refs ⦃ p =>
      WellFormedNodes p.1.val ∧
      (∃ extra : List rule.Node, p.1.val = out0.val ++ extra) ∧
      p.1.val.length ≤ cap ∧
      ∃ r : Usize, p.2.val = [r] ∧ r.val < p.1.val.length ∧ astOf p.1.val r.val = res ⦄ := by
  unfold rule.plan.shift_down_into_loop
  apply loop.spec_decr_nat
    (fun st : alloc.vec.Vec rule.Node × alloc.vec.Vec rule.plan.RewriteTask × alloc.vec.Vec Usize =>
      rwStackWeight nodes.val st.2.1.val)
    (fun st : alloc.vec.Vec rule.Node × alloc.vec.Vec rule.plan.RewriteTask × alloc.vec.Vec Usize =>
      WellFormedNodes st.1.val ∧
      (∃ extra : List rule.Node, st.1.val = out0.val ++ extra) ∧
      (∀ r ∈ st.2.2.val, r.val < st.1.val.length) ∧
      st.1.val.length + rwStackWeight nodes.val st.2.1.val ≤ cap ∧
      st.2.2.val.length + rwStackWeight nodes.val st.2.1.val ≤ cap ∧
      ShiftRel nodes.val st.2.1.val.reverse (st.2.2.val.map (fun r => astOf st.1.val r.val)) res)
  · rintro ⟨o, w, rs⟩ ⟨hwfO, ⟨ext, hExt⟩, hRsBnd, hOCap, hRCap, hinv⟩
    dsimp only at hwfO hExt hRsBnd hOCap hRCap hinv
    unfold rule.plan.shift_down_into_loop.body
    dsimp only
    step as ⟨emp, hemp⟩
    cases emp with
    | true =>
      simp only [↓reduceIte, WP.spec_ok]
      have hwnil : w.val = [] := List.eq_nil_of_length_eq_zero (by simpa using hemp)
      rw [hwnil] at hinv hOCap
      generalize hfsEq : rs.val.map (fun r => astOf o.val r.val) = fsM at hinv
      cases hinv with
      | nil =>
        refine ⟨hwfO, ⟨ext, hExt⟩, by simp [rwStackWeight] at hOCap; omega, ?_⟩
        cases hrs0 : rs.val with
        | nil => simp [hrs0] at hfsEq
        | cons r0 rs' =>
          cases rs' with
          | nil =>
            simp [hrs0] at hfsEq
            exact ⟨r0, rfl, hRsBnd r0 (by simp [hrs0]), hfsEq⟩
          | cons _ _ => simp [hrs0] at hfsEq
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      have hwpos : 0 < w.val.length := by
        by_contra h0
        have hlen0 : w.val.length = 0 := by omega
        have : false = true := by rw [hemp]; exact hlen0
        cases this
      have hwlV : w.len.val = w.val.length := rfl
      have h1v : (1#usize).val = 1 := rfl
      step as ⟨i1, hi1⟩
      have hi1' : i1.val = w.val.length - 1 := by omega
      step as ⟨top, htop⟩
      step as ⟨i3, hi3⟩
      have hi3' : i3.val = w.val.length - 1 := by omega
      have hdvW : (alloc.vec.Vec.deref w).val = w.val := by
        simp [alloc.vec.Vec.deref, Slice.from_val]
      step with rule_take_rewrite_tasks_spec (alloc.vec.Vec.deref w) i3 (by rw [hdvW]; omega) as
        ⟨w1, hw1⟩
      have hw_split : w.val = w1.val ++ [top] := by
        rw [hw1, hdvW, hi3', htop]
        have h1 : w.val.length - 1 < w.val.length := by omega
        have := List.take_succ_eq_append_getElem h1
        have h2 : w.val.length - 1 + 1 = w.val.length := by omega
        rw [h2, List.take_length] at this
        simpa [hi1'] using this
      have hrev : w.val.reverse = top :: w1.val.reverse := by
        rw [hw_split, List.reverse_append]; rfl
      have hww : rwStackWeight nodes.val w.val =
          rwStackWeight nodes.val w1.val + rwTaskWeight nodes.val top := by
        rw [hw_split, rwStackWeight_append]; simp [rwStackWeight]
      rw [hrev] at hinv
      generalize hfsEq : rs.val.map (fun r => astOf o.val r.val) = fsM at hinv
      cases hinv with
      | visit hidx hcut hrest =>
        rename_i idx c
        rw [← hfsEq] at hrest
        apply spec_bind_cont_plan
        unfold rule.plan.shift_visit
        dsimp only
        have hnotge : ¬ idx ≥ nodes.len := by change ¬ nodes.val.length ≤ idx.val; omega
        simp only [hnotge, ↓reduceIte]
        have hwf_i := hwf idx.val hidx
        step as ⟨node, hnode⟩
        have hast := astOf_unfold_plan nodes.val idx.val hidx
        rw [← hnode] at hast hwf_i
        have htw : rwTaskWeight nodes.val (.Visit idx c) = astSize (astOf nodes.val idx.val) := rfl
        have hpos := astSize_pos (astOf nodes.val idx.val)
        have holt : o.val.length < Usize.max := by omega
        have hrlt : rs.val.length < Usize.max := by omega
        have hw1len : w1.val.length ≤ rwStackWeight nodes.val w1.val := rwStackWeight_ge_len _ _
        cases node with
        | Un pred var =>
          step with rule_shift_idx_spec var c as ⟨v1, hv1⟩
          step as ⟨o1, ho1⟩
          step as ⟨rs1, hrs1⟩
          have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO trivial
          have holV : o.len.val = o.val.length := rfl
          have hlast : astOf o1.val o.len.val = (astOf nodes.val idx.val).shiftDown c.val := by
            simp only [ho1, holV, astOf_append_last o.val _ hwfO, hast, Calculus.Rule.F.shiftDown, hv1]
          refine ⟨hwf1, ⟨ext ++ [.Un pred v1], by simp [ho1, hExt]⟩, ?_,
            by simp [ho1]; rw [hww, htw, hast, astSize] at hOCap; omega,
            by simp [hrs1]; rw [hww, htw, hast, astSize] at hRCap; omega, ?_,
            by rw [hww, htw, hast, astSize]; omega⟩
          · intro r hr; rw [hrs1, List.mem_append, List.mem_singleton] at hr
            rcases hr with hr | rfl
            · have := hRsBnd r hr; simp [ho1]; omega
            · simp [ho1]
          · rw [hrs1, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs.val hRsBnd]
            exact hrest
        | Bin rel left right =>
          step with rule_shift_idx_spec left c as ⟨l1, hl1⟩
          step with rule_shift_idx_spec right c as ⟨r1, hr1⟩
          step as ⟨o1, ho1⟩
          step as ⟨rs1, hrs1⟩
          have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO trivial
          have holV : o.len.val = o.val.length := rfl
          have hlast : astOf o1.val o.len.val = (astOf nodes.val idx.val).shiftDown c.val := by
            simp only [ho1, holV, astOf_append_last o.val _ hwfO, hast, Calculus.Rule.F.shiftDown, hl1, hr1]
          refine ⟨hwf1, ⟨ext ++ [.Bin rel l1 r1], by simp [ho1, hExt]⟩, ?_,
            by simp [ho1]; rw [hww, htw, hast, astSize] at hOCap; omega,
            by simp [hrs1]; rw [hww, htw, hast, astSize] at hRCap; omega, ?_,
            by rw [hww, htw, hast, astSize]; omega⟩
          · intro r hr; rw [hrs1, List.mem_append, List.mem_singleton] at hr
            rcases hr with hr | rfl
            · have := hRsBnd r hr; simp [ho1]; omega
            · simp [ho1]
          · rw [hrs1, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs.val hRsBnd]
            exact hrest
        | Same left right =>
          step with rule_shift_idx_spec left c as ⟨l1, hl1⟩
          step with rule_shift_idx_spec right c as ⟨r1, hr1⟩
          step as ⟨o1, ho1⟩
          step as ⟨rs1, hrs1⟩
          have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO trivial
          have holV : o.len.val = o.val.length := rfl
          have hlast : astOf o1.val o.len.val = (astOf nodes.val idx.val).shiftDown c.val := by
            simp only [ho1, holV, astOf_append_last o.val _ hwfO, hast, Calculus.Rule.F.shiftDown, hl1, hr1]
          refine ⟨hwf1, ⟨ext ++ [.Same l1 r1], by simp [ho1, hExt]⟩, ?_,
            by simp [ho1]; rw [hww, htw, hast, astSize] at hOCap; omega,
            by simp [hrs1]; rw [hww, htw, hast, astSize] at hRCap; omega, ?_,
            by rw [hww, htw, hast, astSize]; omega⟩
          · intro r hr; rw [hrs1, List.mem_append, List.mem_singleton] at hr
            rcases hr with hr | rfl
            · have := hRsBnd r hr; simp [ho1]; omega
            · simp [ho1]
          · rw [hrs1, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs.val hRsBnd]
            exact hrest
        | Not child =>
          have hclt : child.val < idx.val := hwf_i
          have hcn : child.val < nodes.val.length := Nat.lt_trans hclt hidx
          have hast' : astOf nodes.val idx.val = .not (astOf nodes.val child.val) := by simpa [hclt] using hast
          rw [hast'] at htw hcut hrest
          simp only [astSize] at htw hcut
          have hw1_lt : w1.val.length + 1 < Usize.max := by
            have := astSize_pos (astOf nodes.val child.val); omega
          step as ⟨w2, hw2⟩
          have hw2l : w2.val.length < Usize.max := by simp [hw2]; omega
          step as ⟨w3, hw3⟩
          have hww3 : rwStackWeight nodes.val w3.val =
              rwStackWeight nodes.val w1.val + 1 + astSize (astOf nodes.val child.val) := by
            rw [hw3, hw2, rwStackWeight_append, rwStackWeight_append]; simp [rwStackWeight, rwTaskWeight]
          refine ⟨hwfO, ⟨ext, hExt⟩, hRsBnd, by omega, by omega, ?_, by omega⟩
          rw [hw3, hw2, List.reverse_append, List.reverse_append]
          simp only [List.reverse_singleton, List.cons_append, List.nil_append]
          apply ShiftRel.visit hcn (by omega)
          apply ShiftRel.emitNot
          simpa [Calculus.Rule.F.shiftDown] using hrest
        | And left right =>
          have hllt : left.val < idx.val := hwf_i.1
          have hrlt : right.val < idx.val := hwf_i.2
          have hln : left.val < nodes.val.length := Nat.lt_trans hllt hidx
          have hrn : right.val < nodes.val.length := Nat.lt_trans hrlt hidx
          have hast' : astOf nodes.val idx.val = .and (astOf nodes.val left.val) (astOf nodes.val right.val) := by
            simpa [hllt, hrlt] using hast
          rw [hast'] at htw hcut hrest
          simp only [astSize] at htw hcut
          have hcl_pos := astSize_pos (astOf nodes.val left.val)
          have hcr_pos := astSize_pos (astOf nodes.val right.val)
          have hw1_lt : w1.val.length + 2 < Usize.max := by omega
          step as ⟨w2, hw2⟩
          have hw2l : w2.val.length < Usize.max := by simp [hw2]; omega
          step as ⟨w3, hw3⟩
          have hw3l : w3.val.length < Usize.max := by simp [hw3, hw2]; omega
          step as ⟨w4, hw4⟩
          have hww4 : rwStackWeight nodes.val w4.val =
              rwStackWeight nodes.val w1.val + 1 + astSize (astOf nodes.val left.val) + astSize (astOf nodes.val right.val) := by
            rw [hw4, hw3, hw2, rwStackWeight_append, rwStackWeight_append, rwStackWeight_append]
            simp [rwStackWeight, rwTaskWeight]; omega
          refine ⟨hwfO, ⟨ext, hExt⟩, hRsBnd, by omega, by omega, ?_, by omega⟩
          rw [hw4, hw3, hw2, List.reverse_append, List.reverse_append, List.reverse_append]
          simp only [List.reverse_singleton, List.cons_append, List.nil_append]
          apply ShiftRel.visit hln (by omega)
          apply ShiftRel.visit hrn (by omega)
          rw [List.append_assoc]
          apply ShiftRel.emitAnd
          simpa [Calculus.Rule.F.shiftDown] using hrest
        | Some dom body =>
          have hblt : body.val < idx.val := hwf_i
          have hbn : body.val < nodes.val.length := Nat.lt_trans hblt hidx
          have hast' : astOf nodes.val idx.val = .some dom.val (astOf nodes.val body.val) := by
            simpa [hblt] using hast
          rw [hast'] at htw hcut hrest
          simp only [astSize] at htw hcut
          have hw1_lt : w1.val.length + 1 < Usize.max := by
            have := astSize_pos (astOf nodes.val body.val); omega
          step as ⟨w2, hw2⟩
          have hsat : (core.num.Usize.saturating_add c 1#usize).val = c.val + 1 :=
            usize_sat_add_val c 1#usize (by omega)
          simp only [lift, bind_ok]
          have hw2l : w2.val.length < Usize.max := by simp [hw2]; omega
          step as ⟨w3, hw3⟩
          have hww3 : rwStackWeight nodes.val w3.val =
              rwStackWeight nodes.val w1.val + 1 + astSize (astOf nodes.val body.val) := by
            rw [hw3, hw2, rwStackWeight_append, rwStackWeight_append]; simp [rwStackWeight, rwTaskWeight]
          refine ⟨hwfO, ⟨ext, hExt⟩, hRsBnd, by omega, by omega, ?_, by omega⟩
          rw [hw3, hw2, List.reverse_append, List.reverse_append]
          simp only [List.reverse_singleton, List.cons_append, List.nil_append]
          apply ShiftRel.visit hbn (by rw [hsat]; omega)
          rw [hsat]
          apply ShiftRel.emitSome
          simpa [Calculus.Rule.F.shiftDown] using hrest
        | Reach dom body src dst =>
          have hblt : body.val < idx.val := hwf_i
          have hbn : body.val < nodes.val.length := Nat.lt_trans hblt hidx
          have hast' : astOf nodes.val idx.val = .reach dom.val (astOf nodes.val body.val) src.val dst.val := by
            simpa [hblt] using hast
          rw [hast'] at htw hcut hrest
          simp only [astSize] at htw hcut
          step with rule_shift_idx_spec src c as ⟨s1, hs1⟩
          step with rule_shift_idx_spec dst c as ⟨t1, ht1⟩
          have hw1_lt : w1.val.length + 1 < Usize.max := by
            have := astSize_pos (astOf nodes.val body.val); omega
          step as ⟨w2, hw2⟩
          have h2v : (2#usize).val = 2 := rfl
          have hsat : (core.num.Usize.saturating_add c 2#usize).val = c.val + 2 :=
            usize_sat_add_val c 2#usize (by omega)
          simp only [lift, bind_ok]
          have hw2l : w2.val.length < Usize.max := by simp [hw2]; omega
          step as ⟨w3, hw3⟩
          have hww3 : rwStackWeight nodes.val w3.val =
              rwStackWeight nodes.val w1.val + 1 + astSize (astOf nodes.val body.val) := by
            rw [hw3, hw2, rwStackWeight_append, rwStackWeight_append]; simp [rwStackWeight, rwTaskWeight]
          refine ⟨hwfO, ⟨ext, hExt⟩, hRsBnd, by omega, by omega, ?_, by omega⟩
          rw [hw3, hw2, List.reverse_append, List.reverse_append]
          simp only [List.reverse_singleton, List.cons_append, List.nil_append]
          apply ShiftRel.visit hbn (by rw [hsat]; omega)
          rw [hsat]
          apply ShiftRel.emitReach
          simpa [Calculus.Rule.F.shiftDown, hs1, ht1] using hrest
      | emitNot hrest =>
        rename_i fs0 a0
        have hrslen : rs.val.length = fs0.length + 1 := by
          have := congrArg List.length hfsEq; simp at this; omega
        have hrvl : rs.len.val = rs.val.length := rfl
        step as ⟨b1, hb1⟩
        have hb1f : b1 = false := by
          cases hb1v : b1 with
          | false => rfl
          | true =>
            have h0 : rs.val.length = 0 := by simpa [hb1v] using hb1
            omega
        simp only [hb1f, Bool.false_eq_true, ↓reduceIte]
        step as ⟨i5, hi5⟩
        step as ⟨child, hchild⟩
        have hdvR : (alloc.vec.Vec.deref rs).val = rs.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
        have hsat : (core.num.Usize.saturating_sub rs.len 1#usize).val = fs0.length := by
          rw [usize_sat_sub_val]; omega
        simp only [lift, bind_ok]
        step with rule_take_usize_spec (alloc.vec.Vec.deref rs) _ (by rw [hdvR, hsat]; omega) as ⟨rs1, hrs1⟩
        have hchildBnd : child.val < o.val.length := hRsBnd child (by rw [hchild]; exact List.getElem_mem _)
        have holt : o.val.length < Usize.max := by rw [hww] at hOCap; simp [rwTaskWeight] at hOCap; omega
        step as ⟨o1, ho1⟩
        have hrs1len : rs1.val.length = fs0.length := by rw [hrs1, hdvR, hsat]; simp; omega
        have hrs1lt : rs1.val.length < Usize.max := by rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega
        step as ⟨rs2, hrs2⟩
        have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO hchildBnd
        have hchildAst : astOf o.val child.val = a0 := by
          have hi5' : i5.val = fs0.length := by omega
          have hget : (rs.val.map (fun r => astOf o.val r.val))[fs0.length]'(by rw [hfsEq]; simp) = a0 := by
            simp [hfsEq]
          rw [List.getElem_map] at hget
          simpa [hchild, hi5'] using hget
        have holV : o.len.val = o.val.length := rfl
        have hlast : astOf o1.val o.len.val = .not a0 := by
          rw [ho1, holV, astOf_append_last o.val _ hwfO]; simp [hchildBnd, hchildAst]
        have hrs1Bnd : ∀ r ∈ rs1.val, r.val < o.val.length := fun r hr =>
          hRsBnd r (by rw [hrs1, hdvR] at hr; exact List.mem_of_mem_take hr)
        have hrs1Map : rs1.val.map (fun r => astOf o.val r.val) = fs0 := by
          rw [hrs1, hdvR, hsat, List.map_take, hfsEq, List.take_left]
        refine ⟨hwf1, ⟨ext ++ [.Not child], by simp [ho1, hExt]⟩, ?_,
          by simp [ho1]; rw [hww] at hOCap; simp [rwTaskWeight] at hOCap; omega,
          by simp [hrs2, hrs1len]; rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega, ?_,
          by rw [hww]; simp [rwTaskWeight]⟩
        · intro r hr; rw [hrs2, List.mem_append, List.mem_singleton] at hr
          rcases hr with hr | rfl
          · have := hrs1Bnd r hr; simp [ho1]; omega
          · simp [ho1]
        · rw [hrs2, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs1.val hrs1Bnd, hrs1Map]
          exact hrest
      | emitAnd hrest =>
        rename_i fs0 a0 b0
        have hrslen : rs.val.length = fs0.length + 2 := by
          have := congrArg List.length hfsEq; simp at this; omega
        have hrvl : rs.len.val = rs.val.length := rfl
        have h2v : (2#usize).val = 2 := rfl
        have hge2 : rs.len ≥ 2#usize := by change (2#usize).val ≤ rs.val.length; omega
        simp only [hge2, ↓reduceIte]
        step as ⟨i6, hi6⟩
        step as ⟨left, hleft⟩
        step as ⟨i9, hi9⟩
        step as ⟨right, hright⟩
        have hdvR : (alloc.vec.Vec.deref rs).val = rs.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
        have hsat : (core.num.Usize.saturating_sub rs.len 2#usize).val = fs0.length := by
          rw [usize_sat_sub_val]; omega
        simp only [lift, bind_ok]
        step with rule_take_usize_spec (alloc.vec.Vec.deref rs) _ (by rw [hdvR, hsat]; omega) as ⟨rs1, hrs1⟩
        have hlBnd : left.val < o.val.length := hRsBnd left (by rw [hleft]; exact List.getElem_mem _)
        have hrBnd : right.val < o.val.length := hRsBnd right (by rw [hright]; exact List.getElem_mem _)
        have holt : o.val.length < Usize.max := by rw [hww] at hOCap; simp [rwTaskWeight] at hOCap; omega
        step as ⟨o1, ho1⟩
        have hrs1len : rs1.val.length = fs0.length := by rw [hrs1, hdvR, hsat]; simp; omega
        have hrs1lt : rs1.val.length < Usize.max := by rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega
        step as ⟨rs2, hrs2⟩
        have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO ⟨hlBnd, hrBnd⟩
        have hlAst : astOf o.val left.val = a0 := by
          have hi6' : i6.val = fs0.length := by omega
          have hget : (rs.val.map (fun r => astOf o.val r.val))[fs0.length]'(by rw [hfsEq]; simp) = a0 := by
            simp [hfsEq]
          rw [List.getElem_map] at hget; simpa [hleft, hi6'] using hget
        have hrAst : astOf o.val right.val = b0 := by
          have hi9' : i9.val = fs0.length + 1 := by omega
          have hget : (rs.val.map (fun r => astOf o.val r.val))[fs0.length + 1]'(by rw [hfsEq]; simp) = b0 := by
            simp [hfsEq]
          rw [List.getElem_map] at hget; simpa [hright, hi9'] using hget
        have holV : o.len.val = o.val.length := rfl
        have hlast : astOf o1.val o.len.val = .and a0 b0 := by
          rw [ho1, holV, astOf_append_last o.val _ hwfO]; simp [hlBnd, hrBnd, hlAst, hrAst]
        have hrs1Bnd : ∀ r ∈ rs1.val, r.val < o.val.length := fun r hr =>
          hRsBnd r (by rw [hrs1, hdvR] at hr; exact List.mem_of_mem_take hr)
        have hrs1Map : rs1.val.map (fun r => astOf o.val r.val) = fs0 := by
          rw [hrs1, hdvR, hsat, List.map_take, hfsEq, List.take_left]
        refine ⟨hwf1, ⟨ext ++ [.And left right], by simp [ho1, hExt]⟩, ?_,
          by simp [ho1]; rw [hww] at hOCap; simp [rwTaskWeight] at hOCap; omega,
          by simp [hrs2, hrs1len]; rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega, ?_,
          by rw [hww]; simp [rwTaskWeight]⟩
        · intro r hr; rw [hrs2, List.mem_append, List.mem_singleton] at hr
          rcases hr with hr | rfl
          · have := hrs1Bnd r hr; simp [ho1]; omega
          · simp [ho1]
        · rw [hrs2, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs1.val hrs1Bnd, hrs1Map]
          exact hrest
      | emitSome hrest =>
        rename_i dom hoist fs0 a0
        have hrslen : rs.val.length = fs0.length + 1 := by
          have := congrArg List.length hfsEq; simp at this; omega
        have hrvl : rs.len.val = rs.val.length := rfl
        step as ⟨b1, hb1⟩
        have hb1f : b1 = false := by
          cases hb1v : b1 with
          | false => rfl
          | true =>
            have h0 : rs.val.length = 0 := by simpa [hb1v] using hb1
            omega
        simp only [hb1f, Bool.false_eq_true, ↓reduceIte]
        step as ⟨i5, hi5⟩
        step as ⟨body, hbody⟩
        have hdvR : (alloc.vec.Vec.deref rs).val = rs.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
        have hsat : (core.num.Usize.saturating_sub rs.len 1#usize).val = fs0.length := by
          rw [usize_sat_sub_val]; omega
        simp only [lift, bind_ok]
        step with rule_take_usize_spec (alloc.vec.Vec.deref rs) _ (by rw [hdvR, hsat]; omega) as ⟨rs1, hrs1⟩
        have hbodyBnd : body.val < o.val.length := hRsBnd body (by rw [hbody]; exact List.getElem_mem _)
        have holt : o.val.length < Usize.max := by rw [hww] at hOCap; simp [rwTaskWeight] at hOCap; omega
        step as ⟨o1, ho1⟩
        have hrs1len : rs1.val.length = fs0.length := by rw [hrs1, hdvR, hsat]; simp; omega
        have hrs1lt : rs1.val.length < Usize.max := by rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega
        step as ⟨rs2, hrs2⟩
        have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO hbodyBnd
        have hbodyAst : astOf o.val body.val = a0 := by
          have hi5' : i5.val = fs0.length := by omega
          have hget : (rs.val.map (fun r => astOf o.val r.val))[fs0.length]'(by rw [hfsEq]; simp) = a0 := by
            simp [hfsEq]
          rw [List.getElem_map] at hget; simpa [hbody, hi5'] using hget
        have holV : o.len.val = o.val.length := rfl
        have hlast : astOf o1.val o.len.val = .some dom.val a0 := by
          rw [ho1, holV, astOf_append_last o.val _ hwfO]; simp [hbodyBnd, hbodyAst]
        have hrs1Bnd : ∀ r ∈ rs1.val, r.val < o.val.length := fun r hr =>
          hRsBnd r (by rw [hrs1, hdvR] at hr; exact List.mem_of_mem_take hr)
        have hrs1Map : rs1.val.map (fun r => astOf o.val r.val) = fs0 := by
          rw [hrs1, hdvR, hsat, List.map_take, hfsEq, List.take_left]
        refine ⟨hwf1, ⟨ext ++ [.Some dom body], by simp [ho1, hExt]⟩, ?_,
          by simp [ho1]; rw [hww] at hOCap; simp [rwTaskWeight] at hOCap; omega,
          by simp [hrs2, hrs1len]; rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega, ?_,
          by rw [hww]; simp [rwTaskWeight]⟩
        · intro r hr; rw [hrs2, List.mem_append, List.mem_singleton] at hr
          rcases hr with hr | rfl
          · have := hrs1Bnd r hr; simp [ho1]; omega
          · simp [ho1]
        · rw [hrs2, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs1.val hrs1Bnd, hrs1Map]
          exact hrest
      | emitReach hrest =>
        rename_i dom src dst fs0 a0
        have hrslen : rs.val.length = fs0.length + 1 := by
          have := congrArg List.length hfsEq; simp at this; omega
        have hrvl : rs.len.val = rs.val.length := rfl
        step as ⟨b1, hb1⟩
        have hb1f : b1 = false := by
          cases hb1v : b1 with
          | false => rfl
          | true =>
            have h0 : rs.val.length = 0 := by simpa [hb1v] using hb1
            omega
        simp only [hb1f, Bool.false_eq_true, ↓reduceIte]
        step as ⟨i5, hi5⟩
        step as ⟨body, hbody⟩
        have hdvR : (alloc.vec.Vec.deref rs).val = rs.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
        have hsat : (core.num.Usize.saturating_sub rs.len 1#usize).val = fs0.length := by
          rw [usize_sat_sub_val]; omega
        simp only [lift, bind_ok]
        step with rule_take_usize_spec (alloc.vec.Vec.deref rs) _ (by rw [hdvR, hsat]; omega) as ⟨rs1, hrs1⟩
        have hbodyBnd : body.val < o.val.length := hRsBnd body (by rw [hbody]; exact List.getElem_mem _)
        have holt : o.val.length < Usize.max := by rw [hww] at hOCap; simp [rwTaskWeight] at hOCap; omega
        step as ⟨o1, ho1⟩
        have hrs1len : rs1.val.length = fs0.length := by rw [hrs1, hdvR, hsat]; simp; omega
        have hrs1lt : rs1.val.length < Usize.max := by rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega
        step as ⟨rs2, hrs2⟩
        have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO hbodyBnd
        have hbodyAst : astOf o.val body.val = a0 := by
          have hi5' : i5.val = fs0.length := by omega
          have hget : (rs.val.map (fun r => astOf o.val r.val))[fs0.length]'(by rw [hfsEq]; simp) = a0 := by
            simp [hfsEq]
          rw [List.getElem_map] at hget; simpa [hbody, hi5'] using hget
        have holV : o.len.val = o.val.length := rfl
        have hlast : astOf o1.val o.len.val = .reach dom.val a0 src.val dst.val := by
          rw [ho1, holV, astOf_append_last o.val _ hwfO]; simp [hbodyBnd, hbodyAst]
        have hrs1Bnd : ∀ r ∈ rs1.val, r.val < o.val.length := fun r hr =>
          hRsBnd r (by rw [hrs1, hdvR] at hr; exact List.mem_of_mem_take hr)
        have hrs1Map : rs1.val.map (fun r => astOf o.val r.val) = fs0 := by
          rw [hrs1, hdvR, hsat, List.map_take, hfsEq, List.take_left]
        refine ⟨hwf1, ⟨ext ++ [.Reach dom body src dst], by simp [ho1, hExt]⟩, ?_,
          by simp [ho1]; rw [hww] at hOCap; simp [rwTaskWeight] at hOCap; omega,
          by simp [hrs2, hrs1len]; rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega, ?_,
          by rw [hww]; simp [rwTaskWeight]⟩
        · intro r hr; rw [hrs2, List.mem_append, List.mem_singleton] at hr
          rcases hr with hr | rfl
          · have := hrs1Bnd r hr; simp [ho1]; omega
          · simp [ho1]
        · rw [hrs2, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs1.val hrs1Bnd, hrs1Map]
          exact hrest
  · exact ⟨hwfOut0, ⟨[], by simp⟩, hRefsBnd, hOutCap, hRefCap, hrel⟩

/-- `rule.plan.shift_down_into` appends `(astOf nodes root).shiftDown cut` to `out`. -/
theorem rule_shift_down_into_spec (nodes : Slice rule.Node) (root cut : Usize)
    (out : alloc.vec.Vec rule.Node)
    (hwf : WellFormedNodes nodes.val) (hroot : root.val < nodes.val.length)
    (hwfOut : WellFormedNodes out.val)
    (hcut : cut.val + astSize (astOf nodes.val root.val) ≤ Usize.max)
    (hcap : out.val.length + astSize (astOf nodes.val root.val) ≤ Usize.max) :
    rule.plan.shift_down_into nodes root cut out ⦃ p =>
      WellFormedNodes p.1.val ∧
      (∃ extra : List rule.Node, p.1.val = out.val ++ extra) ∧
      p.1.val.length ≤ out.val.length + astSize (astOf nodes.val root.val) ∧
      p.2.val < p.1.val.length ∧
      astOf p.1.val p.2.val = (astOf nodes.val root.val).shiftDown cut.val ⦄ := by
  unfold rule.plan.shift_down_into
  dsimp only
  have hnotge : ¬ root ≥ nodes.len := by change ¬ nodes.val.length ≤ root.val; omega
  simp only [hnotge, ↓reduceIte]
  step as ⟨w0, hw0⟩
  have hw0_eq : w0.val = [.Visit root cut] := by simp [hw0, alloc.vec.Vec.new]
  have hrel0 : ShiftRel nodes.val w0.val.reverse
      ((alloc.vec.Vec.new Usize).val.map (fun r => astOf out.val r.val))
      ((astOf nodes.val root.val).shiftDown cut.val) := by
    simp only [hw0_eq, List.reverse_singleton, alloc.vec.Vec.new]
    apply ShiftRel.visit hroot hcut
    exact ShiftRel.nil
  step with rule_shift_down_into_loop_spec nodes hwf out w0 (alloc.vec.Vec.new Usize)
    ((astOf nodes.val root.val).shiftDown cut.val)
    (out.val.length + astSize (astOf nodes.val root.val)) hcap hwfOut
    (by intro r hr; simp [alloc.vec.Vec.new] at hr)
    (by simp [hw0_eq, rwStackWeight, rwTaskWeight])
    (by simp [alloc.vec.Vec.new, hw0_eq, rwStackWeight, rwTaskWeight])
    hrel0 as ⟨out1, refs, hwf1, ext, hextra, hlen1, rOut, hrsEq, hrLt, hrAst⟩
  step as ⟨emp, hemp⟩
  have hempf : emp = false := by
    cases hempv : emp with
    | false => rfl
    | true =>
      have h0 : refs.val.length = 0 := by simpa [hempv] using hemp
      simp [hrsEq] at h0
  simp only [hempf, Bool.false_eq_true, ↓reduceIte]
  have hrslen : refs.val.length = 1 := by simp [hrsEq]
  step as ⟨i2, hi2⟩
  step as ⟨res, hres⟩
  have hi20 : i2.val = 0 := by have : refs.len.val = refs.val.length := rfl; omega
  have hresEq : res = rOut := by
    have h0 : refs.val[0]'(by omega) = rOut := by simp [hrsEq]
    rw [hres, ← h0]; exact getElem_idx_eq_plan refs.val _ _ _ _ hi20
  rw [hresEq]
  exact ⟨hwf1, ⟨ext, hextra⟩, hlen1, hrLt, hrAst⟩

/-- Upper bound on the number of nodes `rule.plan.plan` appends for formula `f`. -/
def planOutBudget : Calculus.Rule.F → Nat
  | .un _ _ | .bin _ _ _ | .same _ _ => 1
  | .not f => 1 + planOutBudget f
  | .and f g => 1 + planOutBudget f + planOutBudget g
  | .some _ f => 2 + astSize f + planOutBudget f
  | .reach _ f _ _ => 1 + planOutBudget f

private theorem astSize_le_planOutBudget (f : Calculus.Rule.F) :
    1 ≤ planOutBudget f := by
  cases f <;> simp [planOutBudget] <;> omega

/-- One step of `F.plan` on `.some d a`. -/
def planSome (d : Nat) : Calculus.Rule.F → Calculus.Rule.F
  | .and l r => if !l.usesVar 0 then .and (l.shiftDown 0) (.some d r) else .some d (.and l r)
  | other => .some d other

private theorem plan_some_eq (d : Nat) (f : Calculus.Rule.F) :
    (Calculus.Rule.F.some d f).plan = planSome d f.plan := by
  rw [Calculus.Rule.F.plan]
  cases f.plan <;> rfl

/-- Small-step semantic relation for `rule.plan.plan`, tracking remaining output node budget. -/
inductive PlanRel (nodes : List rule.Node) :
    List rule.plan.RewriteTask → List Calculus.Rule.F → Calculus.Rule.F → Nat → Prop where
  | nil {res : Calculus.Rule.F} : PlanRel nodes [] [res] res 0
  | visit {idx c : Usize} {rest : List rule.plan.RewriteTask}
      {fs : List Calculus.Rule.F} {res : Calculus.Rule.F} {rem : Nat}
      (hidx : idx.val < nodes.length) :
      PlanRel nodes rest (fs ++ [(astOf nodes idx.val).plan]) res rem →
      PlanRel nodes (.Visit idx c :: rest) fs res (rem + planOutBudget (astOf nodes idx.val))
  | emitNot {rest : List rule.plan.RewriteTask} {fs : List Calculus.Rule.F}
      {a res : Calculus.Rule.F} {rem : Nat} :
      PlanRel nodes rest (fs ++ [.not a]) res rem →
      PlanRel nodes (.EmitNot :: rest) (fs ++ [a]) res (rem + 1)
  | emitAnd {rest : List rule.plan.RewriteTask} {fs : List Calculus.Rule.F}
      {a b res : Calculus.Rule.F} {rem : Nat} :
      PlanRel nodes rest (fs ++ [.and a b]) res rem →
      PlanRel nodes (.EmitAnd :: rest) (fs ++ [a, b]) res (rem + 1)
  | emitSome {dom : Usize} {hoist : Bool} {rest : List rule.plan.RewriteTask}
      {fs : List Calculus.Rule.F} {a res : Calculus.Rule.F} {rem : Nat} :
      PlanRel nodes rest (fs ++ [planSome dom.val a]) res rem →
      PlanRel nodes (.EmitSome dom hoist :: rest) (fs ++ [a]) res (rem + (2 + astSize a))
  | emitReach {dom src dst : Usize} {rest : List rule.plan.RewriteTask}
      {fs : List Calculus.Rule.F} {a res : Calculus.Rule.F} {rem : Nat} :
      PlanRel nodes rest (fs ++ [.reach dom.val a src.val dst.val]) res rem →
      PlanRel nodes (.EmitReach dom src dst :: rest) (fs ++ [a]) res (rem + 1)

set_option maxHeartbeats 1200000 in
theorem rule_plan_loop_spec (nodes : Slice rule.Node)
    (hwf : WellFormedNodes nodes.val)
    (out0 : alloc.vec.Vec rule.Node) (work : alloc.vec.Vec rule.plan.RewriteTask)
    (refs : alloc.vec.Vec Usize) (res : Calculus.Rule.F)
    (cap : Nat) (hcapMax : cap ≤ Usize.max) (rem0 : Nat)
    (hwfOut0 : WellFormedNodes out0.val)
    (hRefsBnd : ∀ r ∈ refs.val, r.val < out0.val.length)
    (hOutCap : out0.val.length + rem0 ≤ cap)
    (hWCap : rwStackWeight nodes.val work.val ≤ cap)
    (hRefCap : refs.val.length + rwStackWeight nodes.val work.val ≤ cap)
    (hrel : PlanRel nodes.val work.val.reverse (refs.val.map (fun r => astOf out0.val r.val)) res rem0) :
    rule.plan.plan_loop nodes out0 work refs ⦃ p =>
      WellFormedNodes p.1.val ∧
      ∃ r : Usize, p.2.val = [r] ∧ r.val < p.1.val.length ∧ astOf p.1.val r.val = res ⦄ := by
  unfold rule.plan.plan_loop
  apply loop.spec_decr_nat
    (fun st : alloc.vec.Vec rule.Node × alloc.vec.Vec rule.plan.RewriteTask × alloc.vec.Vec Usize =>
      rwStackWeight nodes.val st.2.1.val)
    (fun st : alloc.vec.Vec rule.Node × alloc.vec.Vec rule.plan.RewriteTask × alloc.vec.Vec Usize =>
      WellFormedNodes st.1.val ∧
      (∀ r ∈ st.2.2.val, r.val < st.1.val.length) ∧
      rwStackWeight nodes.val st.2.1.val ≤ cap ∧
      st.2.2.val.length + rwStackWeight nodes.val st.2.1.val ≤ cap ∧
      ∃ rem : Nat, st.1.val.length + rem ≤ cap ∧
        PlanRel nodes.val st.2.1.val.reverse (st.2.2.val.map (fun r => astOf st.1.val r.val)) res rem)
  · rintro ⟨o, w, rs⟩ ⟨hwfO, hRsBnd, hWCap', hRCap, ⟨rem, hOCap, hinv⟩⟩
    dsimp only at hwfO hRsBnd hWCap' hRCap hOCap hinv
    unfold rule.plan.plan_loop.body
    dsimp only
    step as ⟨emp, hemp⟩
    cases emp with
    | true =>
      simp only [↓reduceIte, WP.spec_ok]
      have hwnil : w.val = [] := List.eq_nil_of_length_eq_zero (by simpa using hemp)
      rw [hwnil] at hinv
      generalize hfsEq : rs.val.map (fun r => astOf o.val r.val) = fsM at hinv
      cases hinv with
      | nil =>
        refine ⟨hwfO, ?_⟩
        cases hrs0 : rs.val with
        | nil => simp [hrs0] at hfsEq
        | cons r0 rs' =>
          cases rs' with
          | nil =>
            simp [hrs0] at hfsEq
            exact ⟨r0, rfl, hRsBnd r0 (by simp [hrs0]), hfsEq⟩
          | cons _ _ => simp [hrs0] at hfsEq
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      have hwpos : 0 < w.val.length := by
        by_contra h0
        have hlen0 : w.val.length = 0 := by omega
        have : false = true := by rw [hemp]; exact hlen0
        cases this
      have hwlV : w.len.val = w.val.length := rfl
      have h1v : (1#usize).val = 1 := rfl
      step as ⟨i1, hi1⟩
      have hi1' : i1.val = w.val.length - 1 := by omega
      step as ⟨top, htop⟩
      step as ⟨i3, hi3⟩
      have hi3' : i3.val = w.val.length - 1 := by omega
      have hdvW : (alloc.vec.Vec.deref w).val = w.val := by
        simp [alloc.vec.Vec.deref, Slice.from_val]
      step with rule_take_rewrite_tasks_spec (alloc.vec.Vec.deref w) i3 (by rw [hdvW]; omega) as
        ⟨w1, hw1⟩
      have hw_split : w.val = w1.val ++ [top] := by
        rw [hw1, hdvW, hi3', htop]
        have h1 : w.val.length - 1 < w.val.length := by omega
        have := List.take_succ_eq_append_getElem h1
        have h2 : w.val.length - 1 + 1 = w.val.length := by omega
        rw [h2, List.take_length] at this
        simpa [hi1'] using this
      have hrev : w.val.reverse = top :: w1.val.reverse := by
        rw [hw_split, List.reverse_append]; rfl
      have hww : rwStackWeight nodes.val w.val =
          rwStackWeight nodes.val w1.val + rwTaskWeight nodes.val top := by
        rw [hw_split, rwStackWeight_append]; simp [rwStackWeight]
      rw [hrev] at hinv
      generalize hfsEq : rs.val.map (fun r => astOf o.val r.val) = fsM at hinv
      cases hinv with
      | visit hidx hrest =>
        rename_i idx c rem'
        rw [← hfsEq] at hrest
        apply spec_bind_cont_plan
        unfold rule.plan.plan_visit
        dsimp only
        have hnotge : ¬ idx ≥ nodes.len := by change ¬ nodes.val.length ≤ idx.val; omega
        simp only [hnotge, ↓reduceIte]
        have hwf_i := hwf idx.val hidx
        step as ⟨node, hnode⟩
        have hast := astOf_unfold_plan nodes.val idx.val hidx
        rw [← hnode] at hast hwf_i
        have htw : rwTaskWeight nodes.val (.Visit idx c) = astSize (astOf nodes.val idx.val) := rfl
        have hpos := astSize_pos (astOf nodes.val idx.val)
        have hobPos := astSize_le_planOutBudget (astOf nodes.val idx.val)
        have holt : o.val.length < Usize.max := by omega
        have hrlt : rs.val.length < Usize.max := by omega
        have hw1len : w1.val.length ≤ rwStackWeight nodes.val w1.val := rwStackWeight_ge_len _ _
        cases node with
        | Un pred var =>
          step as ⟨o1, ho1⟩
          step as ⟨rs1, hrs1⟩
          have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO trivial
          have holV : o.len.val = o.val.length := rfl
          have hlast : astOf o1.val o.len.val = (astOf nodes.val idx.val).plan := by
            rw [ho1, holV, astOf_append_last o.val _ hwfO, hast, Calculus.Rule.F.plan]
          refine ⟨hwf1, ?_,
            by rw [hww, htw, hast, astSize] at hWCap'; omega,
            by simp [hrs1]; rw [hww, htw, hast, astSize] at hRCap; omega,
            ⟨rem', by simp [ho1]; rw [hast, planOutBudget] at hOCap; omega, ?_⟩,
            by rw [hww, htw, hast, astSize]; omega⟩
          · intro r hr; rw [hrs1, List.mem_append, List.mem_singleton] at hr
            rcases hr with hr | rfl
            · have := hRsBnd r hr; simp [ho1]; omega
            · simp [ho1]
          · rw [hrs1, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs.val hRsBnd]
            exact hrest
        | Bin rel left right =>
          step as ⟨o1, ho1⟩
          step as ⟨rs1, hrs1⟩
          have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO trivial
          have holV : o.len.val = o.val.length := rfl
          have hlast : astOf o1.val o.len.val = (astOf nodes.val idx.val).plan := by
            rw [ho1, holV, astOf_append_last o.val _ hwfO, hast, Calculus.Rule.F.plan]
          refine ⟨hwf1, ?_,
            by rw [hww, htw, hast, astSize] at hWCap'; omega,
            by simp [hrs1]; rw [hww, htw, hast, astSize] at hRCap; omega,
            ⟨rem', by simp [ho1]; rw [hast, planOutBudget] at hOCap; omega, ?_⟩,
            by rw [hww, htw, hast, astSize]; omega⟩
          · intro r hr; rw [hrs1, List.mem_append, List.mem_singleton] at hr
            rcases hr with hr | rfl
            · have := hRsBnd r hr; simp [ho1]; omega
            · simp [ho1]
          · rw [hrs1, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs.val hRsBnd]
            exact hrest
        | Same left right =>
          step as ⟨o1, ho1⟩
          step as ⟨rs1, hrs1⟩
          have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO trivial
          have holV : o.len.val = o.val.length := rfl
          have hlast : astOf o1.val o.len.val = (astOf nodes.val idx.val).plan := by
            rw [ho1, holV, astOf_append_last o.val _ hwfO, hast, Calculus.Rule.F.plan]
          refine ⟨hwf1, ?_,
            by rw [hww, htw, hast, astSize] at hWCap'; omega,
            by simp [hrs1]; rw [hww, htw, hast, astSize] at hRCap; omega,
            ⟨rem', by simp [ho1]; rw [hast, planOutBudget] at hOCap; omega, ?_⟩,
            by rw [hww, htw, hast, astSize]; omega⟩
          · intro r hr; rw [hrs1, List.mem_append, List.mem_singleton] at hr
            rcases hr with hr | rfl
            · have := hRsBnd r hr; simp [ho1]; omega
            · simp [ho1]
          · rw [hrs1, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs.val hRsBnd]
            exact hrest
        | Not child =>
          have hclt : child.val < idx.val := hwf_i
          have hcn : child.val < nodes.val.length := Nat.lt_trans hclt hidx
          have hast' : astOf nodes.val idx.val = .not (astOf nodes.val child.val) := by simpa [hclt] using hast
          rw [hast'] at htw hOCap hrest
          simp only [astSize, planOutBudget] at htw hOCap
          have hw1_lt : w1.val.length + 1 < Usize.max := by
            have := astSize_pos (astOf nodes.val child.val); omega
          step as ⟨w2, hw2⟩
          have hw2l : w2.val.length < Usize.max := by simp [hw2]; omega
          step as ⟨w3, hw3⟩
          have hww3 : rwStackWeight nodes.val w3.val =
              rwStackWeight nodes.val w1.val + 1 + astSize (astOf nodes.val child.val) := by
            rw [hw3, hw2, rwStackWeight_append, rwStackWeight_append]; simp [rwStackWeight, rwTaskWeight]
          refine ⟨hwfO, hRsBnd, by omega, by omega,
            ⟨rem' + 1 + planOutBudget (astOf nodes.val child.val), by omega, ?_⟩, by omega⟩
          rw [hw3, hw2, List.reverse_append, List.reverse_append]
          simp only [List.reverse_singleton, List.cons_append, List.nil_append]
          apply PlanRel.visit hcn
          apply PlanRel.emitNot
          simpa [Calculus.Rule.F.plan] using hrest
        | And left right =>
          have hllt : left.val < idx.val := hwf_i.1
          have hrlt : right.val < idx.val := hwf_i.2
          have hln : left.val < nodes.val.length := Nat.lt_trans hllt hidx
          have hrn : right.val < nodes.val.length := Nat.lt_trans hrlt hidx
          have hast' : astOf nodes.val idx.val = .and (astOf nodes.val left.val) (astOf nodes.val right.val) := by
            simpa [hllt, hrlt] using hast
          rw [hast'] at htw hOCap hrest
          simp only [astSize, planOutBudget] at htw hOCap
          have hcl_pos := astSize_pos (astOf nodes.val left.val)
          have hcr_pos := astSize_pos (astOf nodes.val right.val)
          have hw1_lt : w1.val.length + 2 < Usize.max := by omega
          step as ⟨w2, hw2⟩
          have hw2l : w2.val.length < Usize.max := by simp [hw2]; omega
          step as ⟨w3, hw3⟩
          have hw3l : w3.val.length < Usize.max := by simp [hw3, hw2]; omega
          step as ⟨w4, hw4⟩
          have hww4 : rwStackWeight nodes.val w4.val =
              rwStackWeight nodes.val w1.val + 1 + astSize (astOf nodes.val left.val) + astSize (astOf nodes.val right.val) := by
            rw [hw4, hw3, hw2, rwStackWeight_append, rwStackWeight_append, rwStackWeight_append]
            simp [rwStackWeight, rwTaskWeight]; omega
          refine ⟨hwfO, hRsBnd, by omega, by omega,
            ⟨rem' + 1 + planOutBudget (astOf nodes.val right.val) + planOutBudget (astOf nodes.val left.val),
              by omega, ?_⟩, by omega⟩
          rw [hw4, hw3, hw2, List.reverse_append, List.reverse_append, List.reverse_append]
          simp only [List.reverse_singleton, List.cons_append, List.nil_append]
          apply PlanRel.visit hln
          apply PlanRel.visit hrn
          rw [List.append_assoc]
          apply PlanRel.emitAnd
          simpa [Calculus.Rule.F.plan] using hrest
        | Some dom body =>
          have hblt : body.val < idx.val := hwf_i
          have hbn : body.val < nodes.val.length := Nat.lt_trans hblt hidx
          have hast' : astOf nodes.val idx.val = .some dom.val (astOf nodes.val body.val) := by
            simpa [hblt] using hast
          rw [hast'] at htw hOCap hrest
          simp only [astSize, planOutBudget] at htw hOCap
          have hw1_lt : w1.val.length + 1 < Usize.max := by
            have := astSize_pos (astOf nodes.val body.val); omega
          step as ⟨w2, hw2⟩
          have hw2l : w2.val.length < Usize.max := by simp [hw2]; omega
          step as ⟨w3, hw3⟩
          have hww3 : rwStackWeight nodes.val w3.val =
              rwStackWeight nodes.val w1.val + 1 + astSize (astOf nodes.val body.val) := by
            rw [hw3, hw2, rwStackWeight_append, rwStackWeight_append]; simp [rwStackWeight, rwTaskWeight]
          have hsp : astSize (astOf nodes.val body.val).plan = astSize (astOf nodes.val body.val) := astSize_plan _
          refine ⟨hwfO, hRsBnd, by omega, by omega,
            ⟨rem' + (2 + astSize (astOf nodes.val body.val).plan) + planOutBudget (astOf nodes.val body.val),
              by rw [hsp]; omega, ?_⟩, by omega⟩
          rw [hw3, hw2, List.reverse_append, List.reverse_append]
          simp only [List.reverse_singleton, List.cons_append, List.nil_append]
          apply PlanRel.visit hbn
          apply PlanRel.emitSome
          rwa [plan_some_eq] at hrest
        | Reach dom body src dst =>
          have hblt : body.val < idx.val := hwf_i
          have hbn : body.val < nodes.val.length := Nat.lt_trans hblt hidx
          have hast' : astOf nodes.val idx.val = .reach dom.val (astOf nodes.val body.val) src.val dst.val := by
            simpa [hblt] using hast
          rw [hast'] at htw hOCap hrest
          simp only [astSize, planOutBudget] at htw hOCap
          have hw1_lt : w1.val.length + 1 < Usize.max := by
            have := astSize_pos (astOf nodes.val body.val); omega
          step as ⟨w2, hw2⟩
          have hw2l : w2.val.length < Usize.max := by simp [hw2]; omega
          step as ⟨w3, hw3⟩
          have hww3 : rwStackWeight nodes.val w3.val =
              rwStackWeight nodes.val w1.val + 1 + astSize (astOf nodes.val body.val) := by
            rw [hw3, hw2, rwStackWeight_append, rwStackWeight_append]; simp [rwStackWeight, rwTaskWeight]
          refine ⟨hwfO, hRsBnd, by omega, by omega,
            ⟨rem' + 1 + planOutBudget (astOf nodes.val body.val), by omega, ?_⟩, by omega⟩
          rw [hw3, hw2, List.reverse_append, List.reverse_append]
          simp only [List.reverse_singleton, List.cons_append, List.nil_append]
          apply PlanRel.visit hbn
          apply PlanRel.emitReach
          simpa [Calculus.Rule.F.plan] using hrest
      | emitNot hrest =>
        rename_i fs0 a0 rem'
        have hrslen : rs.val.length = fs0.length + 1 := by
          have := congrArg List.length hfsEq; simp at this; omega
        have hrvl : rs.len.val = rs.val.length := rfl
        step as ⟨b1, hb1⟩
        have hb1f : b1 = false := by
          cases hb1v : b1 with
          | false => rfl
          | true =>
            have h0 : rs.val.length = 0 := by simpa [hb1v] using hb1
            omega
        simp only [hb1f, Bool.false_eq_true, ↓reduceIte]
        step as ⟨i5, hi5⟩
        step as ⟨child, hchild⟩
        have hdvR : (alloc.vec.Vec.deref rs).val = rs.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
        have hsat : (core.num.Usize.saturating_sub rs.len 1#usize).val = fs0.length := by
          rw [usize_sat_sub_val]; omega
        simp only [lift, bind_ok]
        step with rule_take_usize_spec (alloc.vec.Vec.deref rs) _ (by rw [hdvR, hsat]; omega) as ⟨rs1, hrs1⟩
        have hchildBnd : child.val < o.val.length := hRsBnd child (by rw [hchild]; exact List.getElem_mem _)
        have holt : o.val.length < Usize.max := by omega
        step as ⟨o1, ho1⟩
        have hrs1len : rs1.val.length = fs0.length := by rw [hrs1, hdvR, hsat]; simp; omega
        have hrs1lt : rs1.val.length < Usize.max := by rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega
        step as ⟨rs2, hrs2⟩
        have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO hchildBnd
        have hchildAst : astOf o.val child.val = a0 := by
          have hi5' : i5.val = fs0.length := by omega
          have hget : (rs.val.map (fun r => astOf o.val r.val))[fs0.length]'(by rw [hfsEq]; simp) = a0 := by
            simp [hfsEq]
          rw [List.getElem_map] at hget; simpa [hchild, hi5'] using hget
        have holV : o.len.val = o.val.length := rfl
        have hlast : astOf o1.val o.len.val = .not a0 := by
          rw [ho1, holV, astOf_append_last o.val _ hwfO]; simp [hchildBnd, hchildAst]
        have hrs1Bnd : ∀ r ∈ rs1.val, r.val < o.val.length := fun r hr =>
          hRsBnd r (by rw [hrs1, hdvR] at hr; exact List.mem_of_mem_take hr)
        have hrs1Map : rs1.val.map (fun r => astOf o.val r.val) = fs0 := by
          rw [hrs1, hdvR, hsat, List.map_take, hfsEq, List.take_left]
        refine ⟨hwf1, ?_,
          by rw [hww] at hWCap'; simp [rwTaskWeight] at hWCap'; omega,
          by simp [hrs2, hrs1len]; rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega,
          ⟨rem', by simp [ho1]; omega, ?_⟩,
          by rw [hww]; simp [rwTaskWeight]⟩
        · intro r hr; rw [hrs2, List.mem_append, List.mem_singleton] at hr
          rcases hr with hr | rfl
          · have := hrs1Bnd r hr; simp [ho1]; omega
          · simp [ho1]
        · rw [hrs2, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs1.val hrs1Bnd, hrs1Map]
          exact hrest
      | emitAnd hrest =>
        rename_i fs0 a0 b0 rem'
        have hrslen : rs.val.length = fs0.length + 2 := by
          have := congrArg List.length hfsEq; simp at this; omega
        have hrvl : rs.len.val = rs.val.length := rfl
        have h2v : (2#usize).val = 2 := rfl
        have hge2 : rs.len ≥ 2#usize := by change (2#usize).val ≤ rs.val.length; omega
        simp only [hge2, ↓reduceIte]
        step as ⟨i6, hi6⟩
        step as ⟨left, hleft⟩
        step as ⟨i9, hi9⟩
        step as ⟨right, hright⟩
        have hdvR : (alloc.vec.Vec.deref rs).val = rs.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
        have hsat : (core.num.Usize.saturating_sub rs.len 2#usize).val = fs0.length := by
          rw [usize_sat_sub_val]; omega
        simp only [lift, bind_ok]
        step with rule_take_usize_spec (alloc.vec.Vec.deref rs) _ (by rw [hdvR, hsat]; omega) as ⟨rs1, hrs1⟩
        have hlBnd : left.val < o.val.length := hRsBnd left (by rw [hleft]; exact List.getElem_mem _)
        have hrBnd : right.val < o.val.length := hRsBnd right (by rw [hright]; exact List.getElem_mem _)
        have holt : o.val.length < Usize.max := by omega
        step as ⟨o1, ho1⟩
        have hrs1len : rs1.val.length = fs0.length := by rw [hrs1, hdvR, hsat]; simp; omega
        have hrs1lt : rs1.val.length < Usize.max := by rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega
        step as ⟨rs2, hrs2⟩
        have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO ⟨hlBnd, hrBnd⟩
        have hlAst : astOf o.val left.val = a0 := by
          have hi6' : i6.val = fs0.length := by omega
          have hget : (rs.val.map (fun r => astOf o.val r.val))[fs0.length]'(by rw [hfsEq]; simp) = a0 := by
            simp [hfsEq]
          rw [List.getElem_map] at hget; simpa [hleft, hi6'] using hget
        have hrAst : astOf o.val right.val = b0 := by
          have hi9' : i9.val = fs0.length + 1 := by omega
          have hget : (rs.val.map (fun r => astOf o.val r.val))[fs0.length + 1]'(by rw [hfsEq]; simp) = b0 := by
            simp [hfsEq]
          rw [List.getElem_map] at hget; simpa [hright, hi9'] using hget
        have holV : o.len.val = o.val.length := rfl
        have hlast : astOf o1.val o.len.val = .and a0 b0 := by
          rw [ho1, holV, astOf_append_last o.val _ hwfO]; simp [hlBnd, hrBnd, hlAst, hrAst]
        have hrs1Bnd : ∀ r ∈ rs1.val, r.val < o.val.length := fun r hr =>
          hRsBnd r (by rw [hrs1, hdvR] at hr; exact List.mem_of_mem_take hr)
        have hrs1Map : rs1.val.map (fun r => astOf o.val r.val) = fs0 := by
          rw [hrs1, hdvR, hsat, List.map_take, hfsEq, List.take_left]
        refine ⟨hwf1, ?_,
          by rw [hww] at hWCap'; simp [rwTaskWeight] at hWCap'; omega,
          by simp [hrs2, hrs1len]; rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega,
          ⟨rem', by simp [ho1]; omega, ?_⟩,
          by rw [hww]; simp [rwTaskWeight]⟩
        · intro r hr; rw [hrs2, List.mem_append, List.mem_singleton] at hr
          rcases hr with hr | rfl
          · have := hrs1Bnd r hr; simp [ho1]; omega
          · simp [ho1]
        · rw [hrs2, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs1.val hrs1Bnd, hrs1Map]
          exact hrest
      | emitSome hrest =>
        rename_i dom hoist fs0 a0 rem'
        have hrslen : rs.val.length = fs0.length + 1 := by
          have := congrArg List.length hfsEq; simp at this; omega
        have hrvl : rs.len.val = rs.val.length := rfl
        step as ⟨b1, hb1⟩
        have hb1f : b1 = false := by
          cases hb1v : b1 with
          | false => rfl
          | true =>
            have h0 : rs.val.length = 0 := by simpa [hb1v] using hb1
            omega
        simp only [hb1f, Bool.false_eq_true, ↓reduceIte]
        step as ⟨i5, hi5⟩
        step as ⟨body, hbody⟩
        have hdvR : (alloc.vec.Vec.deref rs).val = rs.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
        have hsat : (core.num.Usize.saturating_sub rs.len 1#usize).val = fs0.length := by
          rw [usize_sat_sub_val]; omega
        simp only [lift, bind_ok]
        step with rule_take_usize_spec (alloc.vec.Vec.deref rs) _ (by rw [hdvR, hsat]; omega) as ⟨rs1, hrs1⟩
        have hbodyBnd : body.val < o.val.length := hRsBnd body (by rw [hbody]; exact List.getElem_mem _)
        have hbodyAst : astOf o.val body.val = a0 := by
          have hi5' : i5.val = fs0.length := by omega
          have hget : (rs.val.map (fun r => astOf o.val r.val))[fs0.length]'(by rw [hfsEq]; simp) = a0 := by
            simp [hfsEq]
          rw [List.getElem_map] at hget; simpa [hbody, hi5'] using hget
        have hrs1len : rs1.val.length = fs0.length := by rw [hrs1, hdvR, hsat]; simp; omega
        have hrs1lt : rs1.val.length < Usize.max := by rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega
        have hrs1Bnd : ∀ r ∈ rs1.val, r.val < o.val.length := fun r hr =>
          hRsBnd r (by rw [hrs1, hdvR] at hr; exact List.mem_of_mem_take hr)
        have hrs1Map : rs1.val.map (fun r => astOf o.val r.val) = fs0 := by
          rw [hrs1, hdvR, hsat, List.map_take, hfsEq, List.take_left]
        have hhoist_step :
            rule.plan.emit_some_hoist dom body o ⦃ p =>
              WellFormedNodes p.1.val ∧
              (∀ r ∈ rs1.val, r.val < p.1.val.length) ∧
              p.2.val < p.1.val.length ∧
              p.1.val.length + rem' ≤ cap ∧
              rs1.val.map (fun r => astOf p.1.val r.val) = fs0 ∧
              astOf p.1.val p.2.val = planSome dom.val a0 ⦄ := by
          unfold rule.plan.emit_some_hoist
          dsimp only
          have hbltO : body < o.len := hbodyBnd
          simp only [hbltO, ↓reduceIte]
          have hwfBody := hwfO body.val hbodyBnd
          step as ⟨bnode, hbnode⟩
          have hbaUnf := astOf_unfold_plan o.val body.val hbodyBnd
          rw [← hbnode] at hbaUnf hwfBody
          cases bnode with
          | And left right =>
            have hllt : left.val < body.val := hwfBody.1
            have hrlt : right.val < body.val := hwfBody.2
            have hln : left.val < o.val.length := Nat.lt_trans hllt hbodyBnd
            have hrn : right.val < o.val.length := Nat.lt_trans hrlt hbodyBnd
            have haEq : a0 = .and (astOf o.val left.val) (astOf o.val right.val) := by
              rw [← hbodyAst, hbaUnf]; simp [hllt, hrlt]
            have hdvO : (alloc.vec.Vec.deref o).val = o.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
            have hszL : astSize (astOf o.val left.val) ≤ astSize a0 := by rw [haEq]; simp [astSize]; omega
            step with rule_uses_var_spec (alloc.vec.Vec.deref o) left 0#usize
              (by rw [hdvO]; exact hwfO) (by rw [hdvO]; exact hln)
              (by rw [hdvO]; change 0 + _ ≤ Usize.max; omega) as ⟨used, hused⟩
            rw [hdvO] at hused
            cases used with
            | true =>
              simp only [↓reduceIte, bind_ok]
              have holt : o.val.length < Usize.max := by omega
              step as ⟨o2, ho2⟩
              have hwf2 : WellFormedNodes o2.val := by rw [ho2]; exact wellFormedNodes_append_one o.val _ hwfO hbodyBnd
              have holV : o.len.val = o.val.length := rfl
              have hlast : astOf o2.val o.len.val = .some dom.val a0 := by
                rw [ho2, holV, astOf_append_last o.val _ hwfO]; simp [hbodyBnd, hbodyAst]
              refine ⟨hwf2, fun r hr => by have := hrs1Bnd r hr; simp [ho2]; omega,
                by simp [ho2], by simp [ho2]; omega,
                by rw [ho2, refs_map_astOf_extend o.val _ hwfO rs1.val hrs1Bnd, hrs1Map], ?_⟩
              rw [hlast, haEq]; simpa [planSome, ← hused]
            | false =>
              simp only [Bool.false_eq_true, ↓reduceIte]
              step with rule_copy_nodes_spec (alloc.vec.Vec.deref o) as ⟨snap, hsnap⟩
              rw [hdvO] at hsnap
              have hdvS : (alloc.vec.Vec.deref snap).val = o.val := by
                rw [← hsnap]; simp [alloc.vec.Vec.deref, Slice.from_val]
              step with rule_shift_down_into_spec (alloc.vec.Vec.deref snap) left 0#usize o
                (by rw [hdvS]; exact hwfO) (by rw [hdvS]; exact hln) hwfO
                (by rw [hdvS]; change 0 + _ ≤ Usize.max; omega)
                (by rw [hdvS]; omega) as ⟨p11, hwf11, ext11, hExt11, hlen11, hshLt, hshAst⟩
              rcases p11 with ⟨out11, shifted⟩
              dsimp only at hwf11 hExt11 hlen11 hshLt hshAst ⊢
              rw [hdvS] at hlen11 hshAst
              have h11lt : out11.val.length + 1 < Usize.max := by omega
              have hrn11 : right.val < out11.val.length := by rw [hExt11]; simp; omega
              step as ⟨out12, hout12⟩
              have hwf12 : WellFormedNodes out12.val := by
                rw [hout12]; exact wellFormedNodes_append_one out11.val _ hwf11 hrn11
              have hshLt12 : shifted.val < out12.val.length := by rw [hout12]; simp; omega
              have hspLt12 : out11.len.val < out12.val.length := by rw [hout12]; simp
              have h12lt : out12.val.length < Usize.max := by rw [hout12]; simp; omega
              step as ⟨out13, hout13⟩
              have hwf13 : WellFormedNodes out13.val := by
                rw [hout13]; exact wellFormedNodes_append_one out12.val _ hwf12 ⟨hshLt12, hspLt12⟩
              have h11lV : out11.len.val = out11.val.length := rfl
              have h12lV : out12.len.val = out12.val.length := rfl
              have hspAst : astOf out12.val out11.len.val = .some dom.val (astOf o.val right.val) := by
                rw [hout12, h11lV, astOf_append_last out11.val _ hwf11]
                have hrEq : astOf out11.val right.val = astOf o.val right.val := by
                  rw [hExt11]; exact astOf_extend o.val ext11 hwfO right.val hrn
                simp [hrn11, hrEq]
              have hshAst12 : astOf out12.val shifted.val = (astOf o.val left.val).shiftDown 0 := by
                rw [hout12, astOf_extend out11.val _ hwf11 shifted.val hshLt, hshAst]
              have hlast : astOf out13.val out12.len.val =
                  .and ((astOf o.val left.val).shiftDown 0) (.some dom.val (astOf o.val right.val)) := by
                rw [hout13, h12lV, astOf_append_last out12.val _ hwf12]
                simp only [hshLt12, hspLt12, hshAst12, hspAst, ↓reduceIte]
              have hExt13 : out13.val = o.val ++ (ext11 ++ [.Some dom right, .And shifted out11.len]) := by
                simp [hout13, hout12, hExt11]
              refine ⟨hwf13, fun r hr => by have := hrs1Bnd r hr; rw [hExt13]; simp; omega,
                by rw [hout13]; simp, by simp [hout13, hout12]; omega,
                by rw [hExt13, refs_map_astOf_extend o.val _ hwfO rs1.val hrs1Bnd, hrs1Map], ?_⟩
              rw [hlast, haEq]; simpa [planSome, ← hused]
          | Un _ _ | Bin _ _ _ | Same _ _ | Not _ | Some _ _ | Reach _ _ _ _ =>
            simp only [bind_ok]
            have holt : o.val.length < Usize.max := by omega
            step as ⟨o2, ho2⟩
            have hwf2 : WellFormedNodes o2.val := by rw [ho2]; exact wellFormedNodes_append_one o.val _ hwfO hbodyBnd
            have holV : o.len.val = o.val.length := rfl
            have hlast : astOf o2.val o.len.val = .some dom.val a0 := by
              rw [ho2, holV, astOf_append_last o.val _ hwfO]; simp [hbodyBnd, hbodyAst]
            have hnotAnd : planSome dom.val a0 = .some dom.val a0 := by
              rw [← hbodyAst, hbaUnf]
              dsimp only
              first | rfl | (split <;> rfl)
            refine ⟨hwf2, fun r hr => by have := hrs1Bnd r hr; simp [ho2]; omega,
              by simp [ho2], by simp [ho2]; omega,
              by rw [ho2, refs_map_astOf_extend o.val _ hwfO rs1.val hrs1Bnd, hrs1Map], ?_⟩
            rw [hlast, hnotAnd]
        step with hhoist_step as ⟨oH, posH, hwfH, hRsH, hposH, hOCapH, hMapH, hAstH⟩
        step as ⟨rs2, hrs2⟩
        refine ⟨hwfH, ?_,
          by rw [hww] at hWCap'; simp [rwTaskWeight] at hWCap'; omega,
          by simp [hrs2, hrs1len]; rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega,
          ⟨rem', hOCapH, ?_⟩,
          by rw [hww]; simp [rwTaskWeight]⟩
        · intro r hr; rw [hrs2, List.mem_append, List.mem_singleton] at hr
          rcases hr with hr | rfl
          · exact hRsH r hr
          · exact hposH
        · rw [hrs2, List.map_append, List.map_singleton, hMapH, hAstH]
          exact hrest
      | emitReach hrest =>
        rename_i dom src dst fs0 a0 rem'
        have hrslen : rs.val.length = fs0.length + 1 := by
          have := congrArg List.length hfsEq; simp at this; omega
        have hrvl : rs.len.val = rs.val.length := rfl
        step as ⟨b1, hb1⟩
        have hb1f : b1 = false := by
          cases hb1v : b1 with
          | false => rfl
          | true =>
            have h0 : rs.val.length = 0 := by simpa [hb1v] using hb1
            omega
        simp only [hb1f, Bool.false_eq_true, ↓reduceIte]
        step as ⟨i5, hi5⟩
        step as ⟨body, hbody⟩
        have hdvR : (alloc.vec.Vec.deref rs).val = rs.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
        have hsat : (core.num.Usize.saturating_sub rs.len 1#usize).val = fs0.length := by
          rw [usize_sat_sub_val]; omega
        simp only [lift, bind_ok]
        step with rule_take_usize_spec (alloc.vec.Vec.deref rs) _ (by rw [hdvR, hsat]; omega) as ⟨rs1, hrs1⟩
        have hbodyBnd : body.val < o.val.length := hRsBnd body (by rw [hbody]; exact List.getElem_mem _)
        have holt : o.val.length < Usize.max := by omega
        step as ⟨o1, ho1⟩
        have hrs1len : rs1.val.length = fs0.length := by rw [hrs1, hdvR, hsat]; simp; omega
        have hrs1lt : rs1.val.length < Usize.max := by rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega
        step as ⟨rs2, hrs2⟩
        have hwf1 : WellFormedNodes o1.val := by rw [ho1]; exact wellFormedNodes_append_one o.val _ hwfO hbodyBnd
        have hbodyAst : astOf o.val body.val = a0 := by
          have hi5' : i5.val = fs0.length := by omega
          have hget : (rs.val.map (fun r => astOf o.val r.val))[fs0.length]'(by rw [hfsEq]; simp) = a0 := by
            simp [hfsEq]
          rw [List.getElem_map] at hget; simpa [hbody, hi5'] using hget
        have holV : o.len.val = o.val.length := rfl
        have hlast : astOf o1.val o.len.val = .reach dom.val a0 src.val dst.val := by
          rw [ho1, holV, astOf_append_last o.val _ hwfO]; simp [hbodyBnd, hbodyAst]
        have hrs1Bnd : ∀ r ∈ rs1.val, r.val < o.val.length := fun r hr =>
          hRsBnd r (by rw [hrs1, hdvR] at hr; exact List.mem_of_mem_take hr)
        have hrs1Map : rs1.val.map (fun r => astOf o.val r.val) = fs0 := by
          rw [hrs1, hdvR, hsat, List.map_take, hfsEq, List.take_left]
        refine ⟨hwf1, ?_,
          by rw [hww] at hWCap'; simp [rwTaskWeight] at hWCap'; omega,
          by simp [hrs2, hrs1len]; rw [hww] at hRCap; simp [rwTaskWeight] at hRCap; omega,
          ⟨rem', by simp [ho1]; omega, ?_⟩,
          by rw [hww]; simp [rwTaskWeight]⟩
        · intro r hr; rw [hrs2, List.mem_append, List.mem_singleton] at hr
          rcases hr with hr | rfl
          · have := hrs1Bnd r hr; simp [ho1]; omega
          · simp [ho1]
        · rw [hrs2, List.map_append, List.map_singleton, hlast, ho1, refs_map_astOf_extend o.val _ hwfO rs1.val hrs1Bnd, hrs1Map]
          exact hrest
  · exact ⟨hwfOut0, hRefsBnd, hWCap, hRefCap, ⟨rem0, hOutCap, hrel⟩⟩

/-- `rule.plan.plan` implements `Calculus.Rule.F.plan` and refines evaluation (`plan_refines`, #1758). -/
theorem rule_plan_refines (nodes : Slice rule.Node) (root : Usize)
    (v : Calculus.Rule.View) (env : List Nat)
    (hwf : WellFormedNodes nodes.val) (hroot : root.val < nodes.val.length)
    (hcap : max (planOutBudget (astOf nodes.val root.val)) (astSize (astOf nodes.val root.val)) ≤ Usize.max) :
    rule.plan.plan nodes root ⦃ p =>
      WellFormedNodes p.1.val ∧
      p.2.val < p.1.val.length ∧
      astOf p.1.val p.2.val = (astOf nodes.val root.val).plan ∧
      Calculus.Rule.eval v (astOf nodes.val root.val) env ≤
        Calculus.Rule.eval v (astOf p.1.val p.2.val) env ⦄ := by
  unfold rule.plan.plan
  dsimp only
  have hnotge : ¬ root ≥ nodes.len := by change ¬ nodes.val.length ≤ root.val; omega
  simp only [hnotge, ↓reduceIte]
  step as ⟨w0, hw0⟩
  have hw0_eq : w0.val = [.Visit root 0#usize] := by simp [hw0, alloc.vec.Vec.new]
  let cap := max (planOutBudget (astOf nodes.val root.val)) (astSize (astOf nodes.val root.val))
  have hrel0 : PlanRel nodes.val w0.val.reverse
      ((alloc.vec.Vec.new Usize).val.map (fun r => astOf (alloc.vec.Vec.new rule.Node).val r.val))
      (astOf nodes.val root.val).plan
      (0 + planOutBudget (astOf nodes.val root.val)) := by
    simp only [hw0_eq, List.reverse_singleton, alloc.vec.Vec.new]
    apply PlanRel.visit hroot
    exact PlanRel.nil
  step with rule_plan_loop_spec nodes hwf (alloc.vec.Vec.new rule.Node) w0 (alloc.vec.Vec.new Usize)
    (astOf nodes.val root.val).plan cap hcap (0 + planOutBudget (astOf nodes.val root.val))
    (by intro i hi; simp [alloc.vec.Vec.new] at hi)
    (by intro r hr; simp [alloc.vec.Vec.new] at hr)
    (by simp [alloc.vec.Vec.new, cap])
    (by simp [hw0_eq, rwStackWeight, rwTaskWeight, cap])
    (by simp [alloc.vec.Vec.new, hw0_eq, rwStackWeight, rwTaskWeight, cap])
    hrel0 as ⟨out1, refs, hwf1, rOut, hrsEq, hrLt, hrAst⟩
  step as ⟨emp, hemp⟩
  have hempf : emp = false := by
    cases hempv : emp with
    | false => rfl
    | true =>
      have h0 : refs.val.length = 0 := by simpa [hempv] using hemp
      simp [hrsEq] at h0
  simp only [hempf, Bool.false_eq_true, ↓reduceIte]
  have hrslen : refs.val.length = 1 := by simp [hrsEq]
  step as ⟨i2, hi2⟩
  step as ⟨res, hres⟩
  have hi20 : i2.val = 0 := by have : refs.len.val = refs.val.length := rfl; omega
  have hresEq : res = rOut := by
    have h0 : refs.val[0]'(by omega) = rOut := by simp [hrsEq]
    rw [hres, ← h0]; exact getElem_idx_eq_plan refs.val _ _ _ _ hi20
  rw [hresEq]
  exact ⟨hwf1, hrLt, hrAst, hrAst ▸ Calculus.Rule.plan_refines v (astOf nodes.val root.val) env⟩

end Writfold.Core.Conform
