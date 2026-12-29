import Extracted.WritfoldCore.Rule.Eval
import Writfold.Conform.RuleBase
import Writfold.Conform.RuleReach

/-!
# Conformance for `writfold_core::rule::eval` (`eval` and `witness`, #1758)

Proves `rule_eval_is_calculus` (iterative stack machine matches `Calculus.Rule.eval`
on any well-formed post-order formula arena whose static cost fits in `Usize.max`)
and `rule_witness_breaks` (`rule.eval.witness` matches `Calculus.Rule.witness`).
-/

namespace Writfold.Core.Conform

open Aeneas Aeneas.Std Result writfold_core

private theorem spec_bind_cont {α β : Type _} (m : Result α) (f : α → β) (P : β → Prop)
    (h : m ⦃ a => P (f a) ⦄) :
    (do let a ← m; ok (f a)) ⦃ b => P b ⦄ := by
  apply WP.spec_bind h
  intro a ha; simp [WP.spec_ok, ha]

private theorem getElem_idx_eq {α : Type _} (l : List α) (i j : Nat)
    (hi : i < l.length) (hj : j < l.length) (h : i = j) : l[i]'hi = l[j]'hj := by
  subst h; rfl

private theorem astOf_unfold (nodes : List rule.Node) (idx : Nat) (hidx : idx < nodes.length) :
    astOf nodes idx =
      match nodes[idx] with
      | .Un p v => .un p.val v.val
      | .Bin q l r => .bin q.val l.val r.val
      | .Same l r => .same l.val r.val
      | .Not c => if hc : c.val < idx then .not (astOf nodes c.val) else .same 0 0
      | .And l r =>
        if hl : l.val < idx then
          if hr : r.val < idx then .and (astOf nodes l.val) (astOf nodes r.val)
          else .same 0 0
        else .same 0 0
      | .Some d b => if hb : b.val < idx then .some d.val (astOf nodes b.val) else .same 0 0
      | .Reach d b s t =>
        if hb : b.val < idx then .reach d.val (astOf nodes b.val) s.val t.val else .same 0 0 := by
  conv_lhs => unfold astOf
  simp only [hidx, ↓reduceDIte]
  cases nodes[idx] <;> rfl

/-! ## Helper loop specs -/

theorem rule_copy_u32_loop_spec (xs : Slice U32) (out : alloc.vec.Vec U32) (i : Usize)
    (hi : i.val ≤ xs.val.length) (hout : out.val = xs.val.take i.val) :
    rule.eval.copy_u32_loop xs out i ⦃ res => res.val = xs.val ⦄ := by
  unfold rule.eval.copy_u32_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec U32 × Usize => xs.val.length - x.2.val)
    (fun x : alloc.vec.Vec U32 × Usize => x.2.val ≤ xs.val.length ∧ x.1.val = xs.val.take x.2.val)
  · rintro ⟨acc, k⟩ ⟨hk, hacc⟩
    dsimp only at hk hacc
    unfold rule.eval.copy_u32_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < xs.val.length := by scalar_tac
      have hal : acc.val.length = k.val := by rw [hacc]; simp [Nat.min_eq_left (Nat.le_of_lt hkl)]
      step as ⟨v, hv⟩
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      have hk1 : k'.val = k.val + 1 := by scalar_tac
      rw [hacc', hacc, hk1, List.take_succ_eq_append_getElem hkl, hv]
    · rename_i hge
      have hlen : k.val = xs.val.length := by scalar_tac
      simp [WP.spec_ok, hacc, hlen]
  · exact ⟨hi, hout⟩

theorem rule_copy_u32_spec (xs : Slice U32) :
    rule.eval.copy_u32 xs ⦃ res => res.val = xs.val ⦄ :=
  rule_copy_u32_loop_spec xs (alloc.vec.Vec.new U32) 0#usize (by simp)
    (by simp [alloc.vec.Vec.new])

theorem rule_push_env1_spec (env : Slice U32) (val : U32)
    (hlen : env.val.length < Usize.max) :
    rule.eval.push_env1 env val ⦃ res =>
      res.val = env.val ++ [val] ∧ ruleEnvOf res.val = val.val :: ruleEnvOf env.val ⦄ := by
  unfold rule.eval.push_env1
  step with rule_copy_u32_spec as ⟨out, hout⟩
  have houtl : out.val.length = env.val.length := by rw [hout]
  step as ⟨res, hres⟩
  simp [WP.spec_ok, hres, hout, ruleEnvOf]

theorem rule_push_env2_spec (env : Slice U32) (first second : U32)
    (hlen : env.val.length + 1 < Usize.max) :
    rule.eval.push_env2 env first second ⦃ res =>
      res.val = env.val ++ [first, second] ∧
      ruleEnvOf res.val = second.val :: first.val :: ruleEnvOf env.val ⦄ := by
  unfold rule.eval.push_env2
  step with rule_copy_u32_spec as ⟨out, hout⟩
  have houtl : out.val.length = env.val.length := by rw [hout]
  step as ⟨out1, hout1⟩
  have hout1l : out1.val.length = env.val.length + 1 := by simp [hout1, hout]
  step as ⟨res, hres⟩
  simp [WP.spec_ok, hres, hout1, hout, ruleEnvOf]

private theorem listN_eq_of_toList {α : Type _} :
    ∀ {n m : Nat} {a : Data.ListN.ListN α n} {b : Data.ListN.ListN α m},
      a.toList = b.toList → n = m ∧ HEq a b
  | 0, 0, .nil, .nil, _ => ⟨rfl, HEq.rfl⟩
  | 0, _ + 1, .nil, .cons _ _, h => by cases h
  | _ + 1, 0, .cons _ _, .nil, h => by cases h
  | _ + 1, _ + 1, .cons x xs, .cons y ys, h => by
    simp only [Data.ListN.ListN.toList, List.cons.injEq] at h
    obtain ⟨rfl, htail⟩ := h
    obtain ⟨rfl, hheq⟩ := listN_eq_of_toList htail
    exact ⟨rfl, by cases hheq; rfl⟩

theorem rule_copy_action_spec (act : rule.eval.Action) :
    rule.eval.copy_action act ⦃ res => res = act ⦄ := by
  unfold rule.eval.copy_action
  cases act with
  | Eval idx env =>
    step with rule_copy_u32_spec as ⟨v, hv⟩
    have hdv : (alloc.vec.Vec.deref env).val = env.val := by
      simp [alloc.vec.Vec.deref, Slice.from_val]
    rw [hdv] at hv
    congr 1
    cases v with | mk s1 => cases env with | mk s2 =>
    cases s1 with | mk l1 xs1 b1 => cases s2 with | mk l2 xs2 b2 =>
    obtain ⟨rfl, hheq⟩ := listN_eq_of_toList hv
    cases hheq
    rfl
  | ApplyNot | ApplyAnd | ApplySome _ _ | ApplyReach _ _ =>
    simp [WP.spec_ok]

theorem rule_take_actions_loop_spec (work : Slice rule.eval.Action) (keep : Usize)
    (out : alloc.vec.Vec rule.eval.Action) (i : Usize)
    (hk : keep.val ≤ work.val.length) (hi : i.val ≤ keep.val)
    (hout : out.val = work.val.take i.val) :
    rule.eval.take_actions_loop work keep out i ⦃ res => res.val = work.val.take keep.val ⦄ := by
  unfold rule.eval.take_actions_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec rule.eval.Action × Usize => keep.val - x.2.val)
    (fun x : alloc.vec.Vec rule.eval.Action × Usize =>
      x.2.val ≤ keep.val ∧ x.1.val = work.val.take x.2.val)
  · rintro ⟨acc, k⟩ ⟨hk1, hacc⟩
    dsimp only at hk1 hacc
    unfold rule.eval.take_actions_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkw : k.val < work.val.length := by scalar_tac
      have hltw : k < work.len := by scalar_tac
      simp only [hltw, ↓reduceIte]
      have hal : acc.val.length = k.val := by rw [hacc]; simp [Nat.min_eq_left (Nat.le_of_lt hkw)]
      step as ⟨a, ha⟩
      step with rule_copy_action_spec as ⟨a1, ha1⟩
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      have hk2 : k'.val = k.val + 1 := by scalar_tac
      rw [hacc', hacc, hk2, List.take_succ_eq_append_getElem hkw, ha1, ha]
    · rename_i hge
      have hkeq : k.val = keep.val := by scalar_tac
      simp [WP.spec_ok, hacc, hkeq]
  · exact ⟨hi, hout⟩

theorem rule_take_actions_spec (work : Slice rule.eval.Action) (keep : Usize)
    (hk : keep.val ≤ work.val.length) :
    rule.eval.take_actions work keep ⦃ res => res.val = work.val.take keep.val ⦄ :=
  rule_take_actions_loop_spec work keep (alloc.vec.Vec.new rule.eval.Action) 0#usize hk
    (by simp) (by simp [alloc.vec.Vec.new])

theorem rule_slice_facts_loop_spec (vals : Slice guard.Fact) (start «end» : Usize)
    (out : alloc.vec.Vec guard.Fact) (i : Usize)
    (hse : start.val ≤ «end».val) (hev : «end».val ≤ vals.val.length)
    (hsi : start.val ≤ i.val) (hie : i.val ≤ «end».val)
    (hout : out.val = (vals.val.drop start.val).take (i.val - start.val)) :
    rule.eval.slice_facts_loop vals «end» out i ⦃ res =>
      res.val = (vals.val.drop start.val).take («end».val - start.val) ⦄ := by
  unfold rule.eval.slice_facts_loop
  apply loop.spec_decr_nat (fun x : alloc.vec.Vec guard.Fact × Usize => «end».val - x.2.val)
    (fun x : alloc.vec.Vec guard.Fact × Usize =>
      start.val ≤ x.2.val ∧ x.2.val ≤ «end».val ∧
      x.1.val = (vals.val.drop start.val).take (x.2.val - start.val))
  · rintro ⟨acc, k⟩ ⟨hsk, hke, hacc⟩
    dsimp only at hsk hke hacc
    unfold rule.eval.slice_facts_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkv : k.val < vals.val.length := by scalar_tac
      have hltv : k < vals.len := by scalar_tac
      simp only [hltv, ↓reduceIte]
      have hdrop_lt : k.val - start.val < (vals.val.drop start.val).length := by
        rw [List.length_drop]; omega
      have hal : acc.val.length = k.val - start.val := by
        rw [hacc, List.length_take]; omega
      step as ⟨f, hf⟩
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
      have hk1 : k'.val - start.val = (k.val - start.val) + 1 := by scalar_tac
      rw [hacc', hacc, hk1, List.take_succ_eq_append_getElem hdrop_lt]
      simp only [List.getElem_drop]
      have hadd : start.val + (k.val - start.val) = k.val := by omega
      have hget : vals.val[start.val + (k.val - start.val)]'(by omega) = f := by
        rw [hf]; exact getElem_idx_eq vals.val _ _ _ _ hadd
      rw [hget]
    · rename_i hge
      have hkeq : k.val = «end».val := by scalar_tac
      simp [WP.spec_ok, hacc, hkeq]
  · exact ⟨hsi, hie, hout⟩

theorem rule_slice_facts_spec (vals : Slice guard.Fact) (start «end» : Usize)
    (hse : start.val ≤ «end».val) (hev : «end».val ≤ vals.val.length) :
    rule.eval.slice_facts vals start «end» ⦃ res =>
      res.val = (vals.val.drop start.val).take («end».val - start.val) ⦄ :=
  rule_slice_facts_loop_spec vals start «end» (alloc.vec.Vec.new guard.Fact) start
    hse hev (Nat.le_refl _) hse (by simp [alloc.vec.Vec.new])

/-! ## Task pushing specs -/

theorem rule_push_some_tasks_loop_spec (work : alloc.vec.Vec rule.eval.Action)
    (body : Usize) (env recs : Slice U32) (rem : Usize)
    (hrem : rem.val ≤ recs.val.length)
    (henv : env.val.length < Usize.max)
    (hcap : work.val.length + rem.val ≤ Usize.max) :
    rule.eval.push_some_tasks_loop work body env recs rem ⦃ res =>
      ∃ pushed : List rule.eval.Action,
        res.val = work.val ++ pushed ∧
        pushed.length = rem.val ∧
        ∀ k (hk : k < rem.val) (hk' : k < pushed.length),
          ∃ e : alloc.vec.Vec U32,
            pushed[k] = .Eval body e ∧
            e.val = env.val ++ [recs.val[rem.val - 1 - k]'(by omega)] ⦄ := by
  unfold rule.eval.push_some_tasks_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec rule.eval.Action × Usize => p.2.val)
    (fun p : alloc.vec.Vec rule.eval.Action × Usize =>
      p.2.val ≤ rem.val ∧ p.1.val.length + p.2.val ≤ Usize.max ∧
      ∃ acc : List rule.eval.Action,
        p.1.val = work.val ++ acc ∧ acc.length = rem.val - p.2.val ∧
        ∀ k (hk : k < rem.val - p.2.val) (hk' : k < acc.length),
          ∃ e : alloc.vec.Vec U32,
            acc[k] = .Eval body e ∧
            e.val = env.val ++ [recs.val[rem.val - 1 - k]'(by omega)])
  · rintro ⟨w, r⟩ ⟨hr, hwcap, acc, hwacc, hacclen, hacc⟩
    dsimp only at hr hwcap hwacc hacclen hacc
    unfold rule.eval.push_some_tasks_loop.body
    dsimp only
    split
    · rename_i hgt
      step as ⟨r', hr'⟩
      have hr1 : r'.val = r.val - 1 := by scalar_tac
      have hrl : r'.val < recs.val.length := by omega
      step as ⟨recVal, hrecVal⟩
      step with rule_push_env1_spec env recVal henv as ⟨e, he, _⟩
      have hwl : w.val.length < Usize.max := by omega
      step as ⟨w', hw'⟩
      refine ⟨by omega, by simp [hw']; omega, ⟨acc ++ [.Eval body e], ?_, ?_, ?_⟩, by omega⟩
      · simp [hw', hwacc]
      · simp [hacclen]; omega
      · intro k hk hk'
        by_cases hka : k < acc.length
        · have hget : (acc ++ [.Eval body e])[k] = acc[k] := List.getElem_append_left hka
          rw [hget]; exact hacc k (by omega) hka
        · have hkeq : k = acc.length := by simp at hk'; omega
          subst hkeq
          refine ⟨e, by simp, ?_⟩
          have hidx : rem.val - 1 - acc.length = r'.val := by omega
          rw [he]; congr 2; rw [hrecVal]; exact getElem_idx_eq recs.val _ _ _ _ hidx.symm
    · rename_i hle
      have hr0 : r.val = 0 := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨acc, hwacc, by omega, fun k hk hk' => hacc k (by omega) hk'⟩
  · exact ⟨Nat.le_refl _, hcap, [], by simp, by simp, by intro k hk; dsimp only at hk; omega⟩

theorem rule_push_some_tasks_spec (work : alloc.vec.Vec rule.eval.Action)
    (body : Usize) (env recs : Slice U32)
    (henv : env.val.length < Usize.max)
    (hcap : work.val.length + recs.val.length ≤ Usize.max) :
    rule.eval.push_some_tasks work body env recs ⦃ res =>
      ∃ pushed : List rule.eval.Action,
        res.val = work.val ++ pushed ∧
        pushed.length = recs.val.length ∧
        ∀ k (hk : k < recs.val.length) (hk' : k < pushed.length),
          ∃ e : alloc.vec.Vec U32,
            pushed[k] = .Eval body e ∧
            e.val = env.val ++ [recs.val[recs.val.length - 1 - k]'(by omega)] ⦄ := by
  unfold rule.eval.push_some_tasks
  exact rule_push_some_tasks_loop_spec work body env recs (Slice.len recs) (by simp) henv
    (by simpa using hcap)

theorem rule_push_reach_row_loop_spec (work : alloc.vec.Vec rule.eval.Action)
    (body : Usize) (env : Slice U32) (srcVal : U32) (recs : Slice U32) (j : Usize)
    (hj : j.val ≤ recs.val.length)
    (henv : env.val.length + 1 < Usize.max)
    (hcap : work.val.length + j.val ≤ Usize.max) :
    rule.eval.push_reach_row_loop work body env srcVal recs j ⦃ res =>
      ∃ pushed : List rule.eval.Action,
        res.val = work.val ++ pushed ∧
        pushed.length = j.val ∧
        ∀ k (hk : k < j.val) (hk' : k < pushed.length),
          ∃ e : alloc.vec.Vec U32,
            pushed[k] = .Eval body e ∧
            e.val = env.val ++ [srcVal, recs.val[j.val - 1 - k]'(by omega)] ⦄ := by
  unfold rule.eval.push_reach_row_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec rule.eval.Action × Usize => p.2.val)
    (fun p : alloc.vec.Vec rule.eval.Action × Usize =>
      p.2.val ≤ j.val ∧ p.1.val.length + p.2.val ≤ Usize.max ∧
      ∃ acc : List rule.eval.Action,
        p.1.val = work.val ++ acc ∧ acc.length = j.val - p.2.val ∧
        ∀ k (hk : k < j.val - p.2.val) (hk' : k < acc.length),
          ∃ e : alloc.vec.Vec U32,
            acc[k] = .Eval body e ∧
            e.val = env.val ++ [srcVal, recs.val[j.val - 1 - k]'(by omega)])
  · rintro ⟨w, r⟩ ⟨hr, hwcap, acc, hwacc, hacclen, hacc⟩
    dsimp only at hr hwcap hwacc hacclen hacc
    unfold rule.eval.push_reach_row_loop.body
    dsimp only
    split
    · rename_i hgt
      step as ⟨r', hr'⟩
      have hr1 : r'.val = r.val - 1 := by scalar_tac
      have hrl : r'.val < recs.val.length := by omega
      step as ⟨dstVal, hdstVal⟩
      step with rule_push_env2_spec env srcVal dstVal henv as ⟨e, he, _⟩
      have hwl : w.val.length < Usize.max := by omega
      step as ⟨w', hw'⟩
      refine ⟨by omega, by simp [hw']; omega, ⟨acc ++ [.Eval body e], ?_, ?_, ?_⟩, by omega⟩
      · simp [hw', hwacc]
      · simp [hacclen]; omega
      · intro k hk hk'
        by_cases hka : k < acc.length
        · have hget : (acc ++ [.Eval body e])[k] = acc[k] := List.getElem_append_left hka
          rw [hget]; exact hacc k (by omega) hka
        · have hkeq : k = acc.length := by simp at hk'; omega
          subst hkeq
          refine ⟨e, by simp, ?_⟩
          have hidx : j.val - 1 - acc.length = r'.val := by omega
          rw [he]; congr 2; congr 1; congr 1; rw [hdstVal]; exact getElem_idx_eq recs.val _ _ _ _ hidx.symm
    · rename_i hle
      have hr0 : r.val = 0 := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨acc, hwacc, by omega, fun k hk hk' => hacc k (by omega) hk'⟩
  · exact ⟨Nat.le_refl _, hcap, [], by simp, by simp, by intro k hk; dsimp only at hk; omega⟩

theorem rule_push_reach_row_spec (work : alloc.vec.Vec rule.eval.Action)
    (body : Usize) (env : Slice U32) (srcVal : U32) (recs : Slice U32)
    (henv : env.val.length + 1 < Usize.max)
    (hcap : work.val.length + recs.val.length ≤ Usize.max) :
    rule.eval.push_reach_row work body env srcVal recs ⦃ res =>
      ∃ pushed : List rule.eval.Action,
        res.val = work.val ++ pushed ∧
        pushed.length = recs.val.length ∧
        ∀ k (hk : k < recs.val.length) (hk' : k < pushed.length),
          ∃ e : alloc.vec.Vec U32,
            pushed[k] = .Eval body e ∧
            e.val = env.val ++ [srcVal, recs.val[recs.val.length - 1 - k]'(by omega)] ⦄ := by
  unfold rule.eval.push_reach_row
  exact rule_push_reach_row_loop_spec work body env srcVal recs (Slice.len recs) (by simp) henv
    (by simpa using hcap)

theorem rule_push_reach_between_loop_spec (work : alloc.vec.Vec rule.eval.Action)
    (body : Usize) (env recs : Slice U32) (i : Usize)
    (hi : i.val ≤ recs.val.length)
    (henv : env.val.length + 1 < Usize.max)
    (hcap : work.val.length + i.val * recs.val.length ≤ Usize.max) :
    rule.eval.push_reach_between_loop work body env recs i ⦃ res =>
      ∃ pushed : List rule.eval.Action,
        res.val = work.val ++ pushed ∧
        pushed.length = i.val * recs.val.length ∧
        ∀ r (hr : r < i.val) c (hc : c < recs.val.length)
          (hrc : r * recs.val.length + c < pushed.length),
          ∃ e : alloc.vec.Vec U32,
            pushed[r * recs.val.length + c]'hrc = .Eval body e ∧
            e.val = env.val ++ [recs.val[i.val - 1 - r]'(by omega),
                                recs.val[recs.val.length - 1 - c]'(by omega)] ⦄ := by
  unfold rule.eval.push_reach_between_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec rule.eval.Action × Usize => p.2.val)
    (fun p : alloc.vec.Vec rule.eval.Action × Usize =>
      p.2.val ≤ i.val ∧ p.1.val.length + p.2.val * recs.val.length ≤ Usize.max ∧
      ∃ acc : List rule.eval.Action,
        p.1.val = work.val ++ acc ∧ acc.length = (i.val - p.2.val) * recs.val.length ∧
        ∀ r (hr : r < i.val - p.2.val) c (hc : c < recs.val.length)
          (hrc : r * recs.val.length + c < acc.length),
          ∃ e : alloc.vec.Vec U32,
            acc[r * recs.val.length + c]'hrc = .Eval body e ∧
            e.val = env.val ++ [recs.val[i.val - 1 - r]'(by omega),
                                recs.val[recs.val.length - 1 - c]'(by omega)])
  · rintro ⟨w, k⟩ ⟨hk, hwcap, acc, hwacc, hacclen, hacc⟩
    dsimp only at hk hwcap hwacc hacclen hacc
    unfold rule.eval.push_reach_between_loop.body
    dsimp only
    split
    · rename_i hgt
      step as ⟨k', hk'⟩
      have hk1 : k'.val = k.val - 1 := by scalar_tac
      have hkl : k'.val < recs.val.length := by omega
      step as ⟨srcVal, hsrcVal⟩
      have hcap1 : w.val.length + recs.val.length ≤ Usize.max := by
        have : 1 * recs.val.length ≤ k.val * recs.val.length :=
          Nat.mul_le_mul_right _ (by scalar_tac)
        omega
      step with rule_push_reach_row_spec w body env srcVal recs henv hcap1 as
        ⟨w', row, hrow, hrowlen, hrowEl⟩
      have hmul_step : (i.val - k'.val) * recs.val.length =
          (i.val - k.val) * recs.val.length + recs.val.length := by
        have : i.val - k'.val = (i.val - k.val) + 1 := by omega
        rw [this, Nat.add_mul, Nat.one_mul]
      have hcap2 : (work.val ++ (acc ++ row)).length + k'.val * recs.val.length ≤ Usize.max := by
        have : k.val * recs.val.length = k'.val * recs.val.length + recs.val.length := by
          have : k.val = k'.val + 1 := by omega
          rw [this, Nat.add_mul, Nat.one_mul]
        simp [hwacc] at hwcap
        simp [hrowlen]; omega
      refine ⟨by omega, by simpa [hrow, hwacc, List.append_assoc] using hcap2,
        ⟨acc ++ row, by simp [hrow, hwacc], by simp [hacclen, hrowlen, hmul_step], ?_⟩,
        by omega⟩
      intro r hr c hc hrc
      by_cases hra : r < i.val - k.val
      · have hidx_lt : r * recs.val.length + c < acc.length := by
          have : r * recs.val.length + recs.val.length ≤ (i.val - k.val) * recs.val.length := by
            rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right _ hra
          omega
        have hget : (acc ++ row)[r * recs.val.length + c]'hrc =
            acc[r * recs.val.length + c]'hidx_lt := List.getElem_append_left hidx_lt
        rw [hget]; exact hacc r hra c hc hidx_lt
      · have hreq : r = i.val - k.val := by omega
        subst hreq
        have hidx_ge : acc.length ≤ (i.val - k.val) * recs.val.length + c := by omega
        have hsub : (i.val - k.val) * recs.val.length + c - acc.length = c := by omega
        have hget : (acc ++ row)[(i.val - k.val) * recs.val.length + c]'hrc =
            row[c]'(by omega) := by
          rw [List.getElem_append_right hidx_ge]; exact getElem_idx_eq row _ _ _ _ hsub
        rw [hget]
        obtain ⟨e, he1, he2⟩ := hrowEl c hc (by omega)
        refine ⟨e, he1, ?_⟩
        have hidx : i.val - 1 - (i.val - k.val) = k'.val := by omega
        rw [he2]; congr 2; congr 1; rw [hsrcVal]; exact getElem_idx_eq recs.val _ _ _ _ hidx.symm
    · rename_i hle
      have hk0 : k.val = 0 := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨acc, hwacc, by simpa [hk0] using hacclen, fun r hr c hc hrc => hacc r (by omega) c hc hrc⟩
  · exact ⟨Nat.le_refl _, hcap, [], by simp, by simp, by intro r hr; dsimp only at hr; omega⟩

theorem rule_push_reach_between_spec (work : alloc.vec.Vec rule.eval.Action)
    (body : Usize) (env recs : Slice U32)
    (henv : env.val.length + 1 < Usize.max)
    (hcap : work.val.length + recs.val.length * recs.val.length ≤ Usize.max) :
    rule.eval.push_reach_between work body env recs ⦃ res =>
      ∃ pushed : List rule.eval.Action,
        res.val = work.val ++ pushed ∧
        pushed.length = recs.val.length * recs.val.length ∧
        ∀ r (hr : r < recs.val.length) c (hc : c < recs.val.length)
          (hrc : r * recs.val.length + c < pushed.length),
          ∃ e : alloc.vec.Vec U32,
            pushed[r * recs.val.length + c]'hrc = .Eval body e ∧
            e.val = env.val ++ [recs.val[recs.val.length - 1 - r]'(by omega),
                                recs.val[recs.val.length - 1 - c]'(by omega)] ⦄ := by
  unfold rule.eval.push_reach_between
  exact rule_push_reach_between_loop_spec work body env recs (Slice.len recs) (by simp) henv
    (by simpa using hcap)

theorem rule_push_reach_to_y_loop_spec (work : alloc.vec.Vec rule.eval.Action)
    (body : Usize) (env recs : Slice U32) (y : U32) (i : Usize)
    (hi : i.val ≤ recs.val.length)
    (henv : env.val.length + 1 < Usize.max)
    (hcap : work.val.length + i.val ≤ Usize.max) :
    rule.eval.push_reach_to_y_loop work body env recs y i ⦃ res =>
      ∃ pushed : List rule.eval.Action,
        res.val = work.val ++ pushed ∧
        pushed.length = i.val ∧
        ∀ k (hk : k < i.val) (hk' : k < pushed.length),
          ∃ e : alloc.vec.Vec U32,
            pushed[k] = .Eval body e ∧
            e.val = env.val ++ [recs.val[i.val - 1 - k]'(by omega), y] ⦄ := by
  unfold rule.eval.push_reach_to_y_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec rule.eval.Action × Usize => p.2.val)
    (fun p : alloc.vec.Vec rule.eval.Action × Usize =>
      p.2.val ≤ i.val ∧ p.1.val.length + p.2.val ≤ Usize.max ∧
      ∃ acc : List rule.eval.Action,
        p.1.val = work.val ++ acc ∧ acc.length = i.val - p.2.val ∧
        ∀ k (hk : k < i.val - p.2.val) (hk' : k < acc.length),
          ∃ e : alloc.vec.Vec U32,
            acc[k] = .Eval body e ∧
            e.val = env.val ++ [recs.val[i.val - 1 - k]'(by omega), y])
  · rintro ⟨w, r⟩ ⟨hr, hwcap, acc, hwacc, hacclen, hacc⟩
    dsimp only at hr hwcap hwacc hacclen hacc
    unfold rule.eval.push_reach_to_y_loop.body
    dsimp only
    split
    · rename_i hgt
      step as ⟨r', hr'⟩
      have hr1 : r'.val = r.val - 1 := by scalar_tac
      have hrl : r'.val < recs.val.length := by omega
      step as ⟨srcVal, hsrcVal⟩
      step with rule_push_env2_spec env srcVal y henv as ⟨e, he, _⟩
      have hwl : w.val.length < Usize.max := by omega
      step as ⟨w', hw'⟩
      refine ⟨by omega, by simp [hw']; omega, ⟨acc ++ [.Eval body e], ?_, ?_, ?_⟩, by omega⟩
      · simp [hw', hwacc]
      · simp [hacclen]; omega
      · intro k hk hk'
        by_cases hka : k < acc.length
        · have hget : (acc ++ [.Eval body e])[k] = acc[k] := List.getElem_append_left hka
          rw [hget]; exact hacc k (by omega) hka
        · have hkeq : k = acc.length := by simp at hk'; omega
          subst hkeq
          refine ⟨e, by simp, ?_⟩
          have hidx : i.val - 1 - acc.length = r'.val := by omega
          rw [he]; congr 2; congr 1; rw [hsrcVal]; exact getElem_idx_eq recs.val _ _ _ _ hidx.symm
    · rename_i hle
      have hr0 : r.val = 0 := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨acc, hwacc, by omega, fun k hk hk' => hacc k (by omega) hk'⟩
  · exact ⟨Nat.le_refl _, hcap, [], by simp, by simp, by intro k hk; dsimp only at hk; omega⟩

theorem rule_push_reach_to_y_spec (work : alloc.vec.Vec rule.eval.Action)
    (body : Usize) (env recs : Slice U32) (y : U32)
    (henv : env.val.length + 1 < Usize.max)
    (hcap : work.val.length + recs.val.length ≤ Usize.max) :
    rule.eval.push_reach_to_y work body env recs y ⦃ res =>
      ∃ pushed : List rule.eval.Action,
        res.val = work.val ++ pushed ∧
        pushed.length = recs.val.length ∧
        ∀ k (hk : k < recs.val.length) (hk' : k < pushed.length),
          ∃ e : alloc.vec.Vec U32,
            pushed[k] = .Eval body e ∧
            e.val = env.val ++ [recs.val[recs.val.length - 1 - k]'(by omega), y] ⦄ := by
  unfold rule.eval.push_reach_to_y
  exact rule_push_reach_to_y_loop_spec work body env recs y (Slice.len recs) (by simp) henv
    (by simpa using hcap)

theorem rule_push_reach_from_x_loop_spec (work : alloc.vec.Vec rule.eval.Action)
    (body : Usize) (env : Slice U32) (x : U32) (recs : Slice U32) (j : Usize)
    (hj : j.val ≤ recs.val.length)
    (henv : env.val.length + 1 < Usize.max)
    (hcap : work.val.length + j.val ≤ Usize.max) :
    rule.eval.push_reach_from_x_loop work body env x recs j ⦃ res =>
      ∃ pushed : List rule.eval.Action,
        res.val = work.val ++ pushed ∧
        pushed.length = j.val ∧
        ∀ k (hk : k < j.val) (hk' : k < pushed.length),
          ∃ e : alloc.vec.Vec U32,
            pushed[k] = .Eval body e ∧
            e.val = env.val ++ [x, recs.val[j.val - 1 - k]'(by omega)] ⦄ := by
  unfold rule.eval.push_reach_from_x_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec rule.eval.Action × Usize => p.2.val)
    (fun p : alloc.vec.Vec rule.eval.Action × Usize =>
      p.2.val ≤ j.val ∧ p.1.val.length + p.2.val ≤ Usize.max ∧
      ∃ acc : List rule.eval.Action,
        p.1.val = work.val ++ acc ∧ acc.length = j.val - p.2.val ∧
        ∀ k (hk : k < j.val - p.2.val) (hk' : k < acc.length),
          ∃ e : alloc.vec.Vec U32,
            acc[k] = .Eval body e ∧
            e.val = env.val ++ [x, recs.val[j.val - 1 - k]'(by omega)])
  · rintro ⟨w, r⟩ ⟨hr, hwcap, acc, hwacc, hacclen, hacc⟩
    dsimp only at hr hwcap hwacc hacclen hacc
    unfold rule.eval.push_reach_from_x_loop.body
    dsimp only
    split
    · rename_i hgt
      step as ⟨r', hr'⟩
      have hr1 : r'.val = r.val - 1 := by scalar_tac
      have hrl : r'.val < recs.val.length := by omega
      step as ⟨dstVal, hdstVal⟩
      step with rule_push_env2_spec env x dstVal henv as ⟨e, he, _⟩
      have hwl : w.val.length < Usize.max := by omega
      step as ⟨w', hw'⟩
      refine ⟨by omega, by simp [hw']; omega, ⟨acc ++ [.Eval body e], ?_, ?_, ?_⟩, by omega⟩
      · simp [hw', hwacc]
      · simp [hacclen]; omega
      · intro k hk hk'
        by_cases hka : k < acc.length
        · have hget : (acc ++ [.Eval body e])[k] = acc[k] := List.getElem_append_left hka
          rw [hget]; exact hacc k (by omega) hka
        · have hkeq : k = acc.length := by simp at hk'; omega
          subst hkeq
          refine ⟨e, by simp, ?_⟩
          have hidx : j.val - 1 - acc.length = r'.val := by omega
          rw [he]; congr 2; congr 1; congr 1; rw [hdstVal]; exact getElem_idx_eq recs.val _ _ _ _ hidx.symm
    · rename_i hle
      have hr0 : r.val = 0 := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨acc, hwacc, by omega, fun k hk hk' => hacc k (by omega) hk'⟩
  · exact ⟨Nat.le_refl _, hcap, [], by simp, by simp, by intro k hk; dsimp only at hk; omega⟩

theorem rule_push_reach_from_x_spec (work : alloc.vec.Vec rule.eval.Action)
    (body : Usize) (env : Slice U32) (x : U32) (recs : Slice U32)
    (henv : env.val.length + 1 < Usize.max)
    (hcap : work.val.length + recs.val.length ≤ Usize.max) :
    rule.eval.push_reach_from_x work body env x recs ⦃ res =>
      ∃ pushed : List rule.eval.Action,
        res.val = work.val ++ pushed ∧
        pushed.length = recs.val.length ∧
        ∀ k (hk : k < recs.val.length) (hk' : k < pushed.length),
          ∃ e : alloc.vec.Vec U32,
            pushed[k] = .Eval body e ∧
            e.val = env.val ++ [x, recs.val[recs.val.length - 1 - k]'(by omega)] ⦄ := by
  unfold rule.eval.push_reach_from_x
  exact rule_push_reach_from_x_loop_spec work body env x recs (Slice.len recs) (by simp) henv
    (by simpa using hcap)

/-! ## Stack machine invariant (`EvalRel`) and `rule_eval_is_calculus` -/

/-- Domain sizes of a `rule.View`. -/
def domSizeOf (v : rule.View) (d : Nat) : Nat :=
  if h : d < v.domains.val.length then v.domains.val[d].recs.val.length else 0

/-- Static work weight of one `Action` (matches `Calculus.Rule.cost`). -/
def actWeight (v : rule.View) (nodes : List rule.Node) : rule.eval.Action → Nat
  | .Eval idx _ => Calculus.Rule.cost (domSizeOf v) (astOf nodes idx.val)
  | .ApplyNot | .ApplyAnd | .ApplySome _ _ | .ApplyReach _ _ => 1

/-- Total weight of a stack of actions. -/
def workWeight (v : rule.View) (nodes : List rule.Node) (work : List rule.eval.Action) : Nat :=
  (work.map (actWeight v nodes)).sum

theorem cost_pos (ds : Nat → Nat) (f : Calculus.Rule.F) : 1 ≤ Calculus.Rule.cost ds f := by
  cases f <;> simp [Calculus.Rule.cost] <;> omega

theorem actWeight_pos (v : rule.View) (nodes : List rule.Node) (a : rule.eval.Action) :
    1 ≤ actWeight v nodes a := by
  cases a with
  | Eval idx _ => exact cost_pos _ _
  | _ => exact Nat.le_refl 1

theorem workWeight_ge_len (v : rule.View) (nodes : List rule.Node) (work : List rule.eval.Action) :
    work.length ≤ workWeight v nodes work := by
  induction work with
  | nil => simp [workWeight]
  | cons a rest ih =>
    simp only [workWeight, List.map_cons, List.sum_cons, List.length_cons]
    simp only [workWeight] at ih
    have := actWeight_pos v nodes a
    omega

theorem workWeight_append (v : rule.View) (nodes : List rule.Node) (a b : List rule.eval.Action) :
    workWeight v nodes (a ++ b) = workWeight v nodes a + workWeight v nodes b := by
  simp [workWeight, List.map_append, List.sum_append]

theorem workWeight_const (v : rule.View) (nodes : List rule.Node) (l : List rule.eval.Action)
    (c : Nat) (h : ∀ a ∈ l, actWeight v nodes a = c) :
    workWeight v nodes l = l.length * c := by
  induction l with
  | nil => simp [workWeight]
  | cons x xs ih =>
    simp only [workWeight, List.map_cons, List.sum_cons, List.length_cons, Nat.add_mul, Nat.one_mul]
    have h1 := h x (by simp)
    have h2 := ih (fun a ha => h a (List.mem_cons_of_mem _ ha))
    simp only [workWeight] at h2
    omega

/-- Small-step semantic relation on top-first action stack `stack` and bottom-first value stack `vals`. -/
inductive EvalRel (v : rule.View) (nodes : List rule.Node) :
    List rule.eval.Action → List Calculus.Tri → Calculus.Tri → Prop where
  | nil {res : Calculus.Tri} : EvalRel v nodes [] [res] res
  | evalNode {idx : Usize} {env : alloc.vec.Vec U32} {rest : List rule.eval.Action}
      {vals : List Calculus.Tri} {res : Calculus.Tri}
      (hidx : idx.val < nodes.length)
      (henv : env.val.length + 2 * Calculus.Rule.cost (domSizeOf v) (astOf nodes idx.val) ≤ Usize.max) :
      EvalRel v nodes rest
        (vals ++ [Calculus.Rule.eval (ruleViewOf v) (astOf nodes idx.val) (ruleEnvOf env.val)]) res →
      EvalRel v nodes (.Eval idx env :: rest) vals res
  | applyNot {rest : List rule.eval.Action} {vals : List Calculus.Tri} {a res : Calculus.Tri} :
      EvalRel v nodes rest (vals ++ [a.not]) res →
      EvalRel v nodes (.ApplyNot :: rest) (vals ++ [a]) res
  | applyAnd {rest : List rule.eval.Action} {vals : List Calculus.Tri} {a b res : Calculus.Tri} :
      EvalRel v nodes rest (vals ++ [a.and b]) res →
      EvalRel v nodes (.ApplyAnd :: rest) (vals ++ [a, b]) res
  | applySome {whole : Bool} {cnt : Usize} {rest : List rule.eval.Action}
      {vals items : List Calculus.Tri} {res : Calculus.Tri}
      (hlen : items.length = cnt.val) :
      EvalRel v nodes rest (vals ++ [Calculus.Rule.someT whole items]) res →
      EvalRel v nodes (.ApplySome whole cnt :: rest) (vals ++ items) res
  | applyReach {whole : Bool} {cnt : Usize} {rest : List rule.eval.Action}
      {vals fromX toY between : List Calculus.Tri} {direct res : Calculus.Tri}
      (N : List Nat) (r : Nat → Nat → Calculus.Tri) (x y : Nat)
      (hn : cnt.val = N.length)
      (hmax : 1 + cnt.val + cnt.val + cnt.val * cnt.val ≤ Usize.max)
      (hdir : direct = r x y)
      (hfxLen : fromX.length = cnt.val)
      (hfx : ∀ j (hj : j < cnt.val), fromX[j]'(by omega) = r x (N[j]'(by omega)))
      (htyLen : toY.length = cnt.val)
      (hty : ∀ j (hj : j < cnt.val), toY[j]'(by omega) = r (N[j]'(by omega)) y)
      (hbetLen : between.length = cnt.val * cnt.val)
      (hbet : ∀ i (hi : i < cnt.val) j (hj : j < cnt.val),
        between[i * cnt.val + j]'(by
          have : i * cnt.val + cnt.val ≤ cnt.val * cnt.val := by
            rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right _ hi
          omega) = r (N[i]'(by omega)) (N[j]'(by omega))) :
      EvalRel v nodes rest (vals ++ [Calculus.Rule.reachT N whole r x y]) res →
      EvalRel v nodes (.ApplyReach whole cnt :: rest)
        (vals ++ [direct] ++ fromX ++ toY ++ between) res

private theorem evalRel_push_evals (v : rule.View) (nodes : List rule.Node)
    (body : Usize) (hbody : body.val < nodes.length)
    (rest : List rule.eval.Action) (vals : List Calculus.Tri) (res : Calculus.Tri) :
    ∀ (tasks : List rule.eval.Action) (envs : List (alloc.vec.Vec U32))
      (hlen : tasks.length = envs.length),
      (∀ k (hk : k < envs.length), tasks[k]'(by omega) = .Eval body (envs[k]'hk) ∧
        (envs[k]'hk).val.length + 2 * Calculus.Rule.cost (domSizeOf v) (astOf nodes body.val) ≤ Usize.max) →
      EvalRel v nodes rest
        (vals ++ envs.map (fun e => Calculus.Rule.eval (ruleViewOf v) (astOf nodes body.val) (ruleEnvOf e.val))) res →
      EvalRel v nodes (tasks ++ rest) vals res
  | [], [], _, _, hrest => by simpa using hrest
  | t :: ts, e :: es, hlen, hmatch, hrest => by
    have h0 := hmatch 0 (by simp)
    simp only [List.getElem_cons_zero] at h0
    rw [h0.1]
    simp only [List.cons_append]
    apply EvalRel.evalNode hbody h0.2
    apply evalRel_push_evals v nodes body hbody rest _ res ts es (by simpa using hlen)
    · intro k hk
      have h := hmatch (k + 1) (by simpa using Nat.succ_lt_succ hk)
      simpa only [List.getElem_cons_succ] using h
    · simpa [List.append_assoc] using hrest

set_option maxHeartbeats 800000 in
theorem rule_eval_loop_spec (view : rule.View) (nodes : Slice rule.Node)
    (hwf : WellFormedNodes nodes.val)
    (work : alloc.vec.Vec rule.eval.Action) (vals : alloc.vec.Vec guard.Fact)
    (res : Calculus.Tri) (cap : Nat) (hcapMax : cap ≤ Usize.max)
    (hbound : vals.val.length + workWeight view nodes.val work.val ≤ cap)
    (hrel : EvalRel view nodes.val work.val.reverse (vals.val.map ruleFactOf) res) :
    rule.eval.eval_loop view nodes work vals ⦃ out =>
      ∃ f : guard.Fact, out.val = [f] ∧ ruleFactOf f = res ⦄ := by
  unfold rule.eval.eval_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec rule.eval.Action × alloc.vec.Vec guard.Fact =>
      workWeight view nodes.val p.1.val)
    (fun p : alloc.vec.Vec rule.eval.Action × alloc.vec.Vec guard.Fact =>
      p.2.val.length + workWeight view nodes.val p.1.val ≤ cap ∧
      EvalRel view nodes.val p.1.val.reverse (p.2.val.map ruleFactOf) res)
  · rintro ⟨w, vs⟩ ⟨hb, hinv⟩
    dsimp only at hb hinv
    unfold rule.eval.eval_loop.body
    dsimp only
    step as ⟨emp, hemp⟩
    cases emp with
    | true =>
      simp only [↓reduceIte, WP.spec_ok]
      have hwnil : w.val = [] := List.eq_nil_of_length_eq_zero (by
        have hlen0 : w.val.length = 0 := by simpa using hemp
        exact hlen0)
      rw [hwnil] at hinv
      generalize hvsEq : vs.val.map ruleFactOf = vsM at hinv
      cases hinv with
      | nil =>
        cases hvs0 : vs.val with
        | nil => simp [hvs0] at hvsEq
        | cons f fs =>
          cases fs with
          | nil =>
            simp [hvs0] at hvsEq
            exact ⟨f, rfl, hvsEq⟩
          | cons _ _ => simp [hvs0] at hvsEq
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      have hwpos : 0 < w.val.length := by
        by_contra h0
        have hlen0 : w.val.length = 0 := by omega
        have : false = true := by rw [hemp]; exact hlen0
        cases this
      step as ⟨i1, hi1⟩
      have hi1' : i1.val = w.val.length - 1 := by scalar_tac
      step as ⟨a, ha⟩
      step with rule_copy_action_spec as ⟨top, htop⟩
      step as ⟨i3, hi3⟩
      have hi3' : i3.val = w.val.length - 1 := by scalar_tac
      have hdvW : (alloc.vec.Vec.deref w).val = w.val := by
        simp [alloc.vec.Vec.deref, Slice.from_val]
      step with rule_take_actions_spec (alloc.vec.Vec.deref w) i3 (by rw [hdvW]; omega) as
        ⟨w1, hw1⟩
      have hw_split : w.val = w1.val ++ [top] := by
        rw [hw1, hdvW, hi3', htop, ha]
        have h1 : w.val.length - 1 < w.val.length := by omega
        have := List.take_succ_eq_append_getElem h1
        have h2 : w.val.length - 1 + 1 = w.val.length := by omega
        rw [h2, List.take_length] at this
        simpa [hi1'] using this
      have hrev : w.val.reverse = top :: w1.val.reverse := by
        rw [hw_split, List.reverse_append]; rfl
      have hww : workWeight view nodes.val w.val =
          workWeight view nodes.val w1.val + actWeight view nodes.val top := by
        rw [hw_split, workWeight_append]; simp [workWeight]
      rw [hrev] at hinv
      generalize hvsEq : vs.val.map ruleFactOf = vsM at hinv
      cases hinv with
      | evalNode hidx henv hrest =>
        rename_i idx cur
        rw [← hvsEq] at hrest
        apply spec_bind_cont
        unfold rule.eval.eval_visit
        dsimp only
        have hnotge : ¬ idx ≥ nodes.len := by change ¬ nodes.val.length ≤ idx.val; omega
        simp only [hnotge, ↓reduceIte]
        have hwf_i := hwf idx.val hidx
        step as ⟨node, hnode⟩
        have hcost_eq : actWeight view nodes.val (.Eval idx cur) =
            Calculus.Rule.cost (domSizeOf view) (astOf nodes.val idx.val) := rfl
        have hast := astOf_unfold nodes.val idx.val hidx
        rw [← hnode] at hast hwf_i
        cases node with
        | Un pred var =>
          have hdvC : (alloc.vec.Vec.deref cur).val = cur.val := by
            simp [alloc.vec.Vec.deref, Slice.from_val]
          have hdvU : (alloc.vec.Vec.deref view.un).val = view.un.val := by
            simp [alloc.vec.Vec.deref, Slice.from_val]
          step with rule_env_get_spec as ⟨a1, ha1⟩
          step with rule_un_val_spec as ⟨f, hf⟩
          have hvsl : vs.val.length < Usize.max := by
            have := actWeight_pos view nodes.val (.Eval idx cur); omega
          step as ⟨vs1, hvs1⟩
          refine ⟨by simp [hvs1]; rw [hww] at hb; simp [hcost_eq, hast, Calculus.Rule.cost] at hb; omega, ?_,
            by rw [hww]; simp [hcost_eq, hast, Calculus.Rule.cost]⟩
          rw [hvs1, List.map_append, List.map_singleton, hf, hdvU]
          rw [hast] at hrest
          simpa [Calculus.Rule.eval, ruleViewOf, ha1, hdvC] using hrest
        | Bin rel left right =>
          have hdvC : (alloc.vec.Vec.deref cur).val = cur.val := by
            simp [alloc.vec.Vec.deref, Slice.from_val]
          have hdvB : (alloc.vec.Vec.deref view.bin).val = view.bin.val := by
            simp [alloc.vec.Vec.deref, Slice.from_val]
          step with rule_env_get_spec as ⟨a1, ha1⟩
          step with rule_env_get_spec as ⟨b1, hb1⟩
          step with rule_bin_val_spec as ⟨f, hf⟩
          have hvsl : vs.val.length < Usize.max := by
            have := actWeight_pos view nodes.val (.Eval idx cur); omega
          step as ⟨vs1, hvs1⟩
          refine ⟨by simp [hvs1]; rw [hww] at hb; simp [hcost_eq, hast, Calculus.Rule.cost] at hb; omega, ?_,
            by rw [hww]; simp [hcost_eq, hast, Calculus.Rule.cost]⟩
          rw [hvs1, List.map_append, List.map_singleton, hf, hdvB]
          rw [hast] at hrest
          simpa [Calculus.Rule.eval, ruleViewOf, ha1, hb1, hdvC] using hrest
        | Same left right =>
          have hdvC : (alloc.vec.Vec.deref cur).val = cur.val := by
            simp [alloc.vec.Vec.deref, Slice.from_val]
          step with rule_env_get_spec as ⟨a1, ha1⟩
          step with rule_env_get_spec as ⟨b1, hb1⟩
          have hvsl : vs.val.length < Usize.max := by
            have := actWeight_pos view nodes.val (.Eval idx cur); omega
          split
          · rename_i heq
            step as ⟨vs1, hvs1⟩
            refine ⟨by simp [hvs1]; rw [hww] at hb; simp [hcost_eq, hast, Calculus.Rule.cost] at hb; omega, ?_,
              by rw [hww]; simp [hcost_eq, hast, Calculus.Rule.cost]⟩
            rw [hvs1, List.map_append, List.map_singleton]
            have heqv : (ruleEnvOf cur.val).getD left.val 0 = (ruleEnvOf cur.val).getD right.val 0 := by
              rw [← hdvC, ← ha1, ← hb1, heq]
            rw [hast, Calculus.Rule.eval, heqv] at hrest
            simpa [Calculus.Rule.ofBool, ruleFactOf] using hrest
          · rename_i hne
            step as ⟨vs1, hvs1⟩
            refine ⟨by simp [hvs1]; rw [hww] at hb; simp [hcost_eq, hast, Calculus.Rule.cost] at hb; omega, ?_,
              by rw [hww]; simp [hcost_eq, hast, Calculus.Rule.cost]⟩
            rw [hvs1, List.map_append, List.map_singleton]
            have hnev : (ruleEnvOf cur.val).getD left.val 0 ≠ (ruleEnvOf cur.val).getD right.val 0 := by
              intro h; apply hne; rw [← hdvC] at h; rw [← ha1, ← hb1] at h
              exact UScalar.eq_of_val_eq h
            have hbeq : ((ruleEnvOf cur.val).getD left.val 0 == (ruleEnvOf cur.val).getD right.val 0) = false :=
              beq_false_of_ne hnev
            rw [hast, Calculus.Rule.eval, hbeq] at hrest
            simpa [Calculus.Rule.ofBool, ruleFactOf] using hrest
        | Not child =>
          have hclt : child.val < idx.val := hwf_i
          have hcn : child.val < nodes.val.length := Nat.lt_trans hclt hidx
          have hast' : astOf nodes.val idx.val = .not (astOf nodes.val child.val) := by
            simpa [hclt] using hast
          have hcost_n : actWeight view nodes.val (.Eval idx cur) =
              2 + Calculus.Rule.cost (domSizeOf view) (astOf nodes.val child.val) := by
            rw [hcost_eq, hast']; rfl
          have hw1len : w1.val.length ≤ workWeight view nodes.val w1.val := workWeight_ge_len _ _ _
          have hw1_lt : w1.val.length + 1 < Usize.max := by
            have := cost_pos (domSizeOf view) (astOf nodes.val child.val); omega
          step as ⟨w2, hw2⟩
          have hw2l : w2.val.length < Usize.max := by simp [hw2]; omega
          step as ⟨w3, hw3⟩
          have hww3 : workWeight view nodes.val w3.val =
              workWeight view nodes.val w1.val + 1 +
                Calculus.Rule.cost (domSizeOf view) (astOf nodes.val child.val) := by
            rw [hw3, hw2, workWeight_append, workWeight_append]; simp [workWeight, actWeight]
          refine ⟨by omega, ?_, by omega⟩
          rw [hw3, hw2, List.reverse_append, List.reverse_append]
          simp only [List.reverse_singleton, List.cons_append, List.nil_append]
          apply EvalRel.evalNode hcn (by rw [hast'] at henv; simp [Calculus.Rule.cost] at henv; omega)
          apply EvalRel.applyNot
          rw [hast'] at hrest
          simpa [Calculus.Rule.eval] using hrest
        | And left right =>
          have hllt : left.val < idx.val := hwf_i.1
          have hrlt : right.val < idx.val := hwf_i.2
          have hln : left.val < nodes.val.length := Nat.lt_trans hllt hidx
          have hrn : right.val < nodes.val.length := Nat.lt_trans hrlt hidx
          have hast' : astOf nodes.val idx.val =
              .and (astOf nodes.val left.val) (astOf nodes.val right.val) := by
            simpa [hllt, hrlt] using hast
          have hcost_a : actWeight view nodes.val (.Eval idx cur) =
              2 + Calculus.Rule.cost (domSizeOf view) (astOf nodes.val left.val) +
                  Calculus.Rule.cost (domSizeOf view) (astOf nodes.val right.val) := by
            rw [hcost_eq, hast']; rfl
          have hw1len : w1.val.length ≤ workWeight view nodes.val w1.val := workWeight_ge_len _ _ _
          have hcl_pos := cost_pos (domSizeOf view) (astOf nodes.val left.val)
          have hcr_pos := cost_pos (domSizeOf view) (astOf nodes.val right.val)
          have hw1_lt : w1.val.length + 2 < Usize.max := by omega
          step as ⟨w2, hw2⟩
          step with rule_copy_u32_spec as ⟨curCopy, hcurCopy⟩
          have hcur_eq : curCopy.val = cur.val := by
            simpa [alloc.vec.Vec.deref, Slice.from_val] using hcurCopy
          have hw2l : w2.val.length < Usize.max := by simp [hw2]; omega
          step as ⟨w3, hw3⟩
          have hw3l : w3.val.length < Usize.max := by simp [hw3, hw2]; omega
          step as ⟨w4, hw4⟩
          have hww4 : workWeight view nodes.val w4.val =
              workWeight view nodes.val w1.val + 1 +
                Calculus.Rule.cost (domSizeOf view) (astOf nodes.val left.val) +
                Calculus.Rule.cost (domSizeOf view) (astOf nodes.val right.val) := by
            rw [hw4, hw3, hw2, workWeight_append, workWeight_append, workWeight_append]
            simp [workWeight, actWeight]; omega
          refine ⟨by omega, ?_, by omega⟩
          rw [hw4, hw3, hw2, List.reverse_append, List.reverse_append, List.reverse_append]
          simp only [List.reverse_singleton, List.cons_append, List.nil_append]
          rw [hast'] at henv hrest
          simp only [Calculus.Rule.cost] at henv
          apply EvalRel.evalNode hln (by omega)
          apply EvalRel.evalNode hrn (by rw [hcur_eq]; omega)
          have hpush2 : vs.val.map ruleFactOf ++
              [Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val left.val) (ruleEnvOf cur.val)] ++
              [Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val right.val) (ruleEnvOf curCopy.val)] =
              vs.val.map ruleFactOf ++
              [Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val left.val) (ruleEnvOf cur.val),
               Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val right.val) (ruleEnvOf cur.val)] := by
            simp [hcur_eq]
          rw [hpush2]
          apply EvalRel.applyAnd
          simpa [Calculus.Rule.eval] using hrest
        | Some dom body =>
          have hblt : body.val < idx.val := hwf_i
          have hbn : body.val < nodes.val.length := Nat.lt_trans hblt hidx
          have hast' : astOf nodes.val idx.val = .some dom.val (astOf nodes.val body.val) := by
            simpa [hblt] using hast
          have hcost_s : actWeight view nodes.val (.Eval idx cur) =
              2 + domSizeOf view dom.val * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) := by
            rw [hcost_eq, hast']; rfl
          have hcb_pos := cost_pos (domSizeOf view) (astOf nodes.val body.val)
          have hdom_get :
              (if dom < view.domains.len then
                do
                  let d ← view.domains.index_usize dom
                  ok (d.whole, alloc.vec.Vec.deref d.recs)
              else do
                let s1 ← lift (Array.to_slice (Std.Array.empty U32))
                ok (false, s1)) ⦃ p =>
                p.1 = (ruleViewOf view).whole dom.val ∧
                p.2.val.map (·.val) = (ruleViewOf view).recs dom.val ∧
                p.2.val.length = domSizeOf view dom.val ⦄ := by
            split
            · rename_i hdlt
              have hdlt' : dom.val < view.domains.val.length := hdlt
              step as ⟨d, hd⟩
              simp [ruleViewOf, domSizeOf, hdlt', ← hd, alloc.vec.Vec.deref, Slice.from_val]
            · rename_i hdge
              have hdge' : ¬ dom.val < view.domains.val.length := hdge
              simp [ruleViewOf, domSizeOf, hdge', lift, bind_ok, Std.Array.empty, Array.to_slice]
          step with hdom_get as ⟨whole, recs, hwhole, hrecs_map, hrecs_len⟩
          have hw1len : w1.val.length ≤ workWeight view nodes.val w1.val := workWeight_ge_len _ _ _
          have hn_le : domSizeOf view dom.val ≤ domSizeOf view dom.val * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) :=
            Nat.le_mul_of_pos_right _ hcb_pos
          have hw1_lt : w1.val.length < Usize.max := by omega
          step as ⟨w2, hw2⟩
          have hdvC : (alloc.vec.Vec.deref cur).val = cur.val := by
            simp [alloc.vec.Vec.deref, Slice.from_val]
          have henv_cur : (alloc.vec.Vec.deref cur).val.length < Usize.max := by
            rw [hdvC]; rw [hast'] at henv; simp [Calculus.Rule.cost] at henv; omega
          have hw2_cap : w2.val.length + recs.val.length ≤ Usize.max := by
            simp [hw2, hrecs_len]; omega
          step with rule_push_some_tasks_spec w2 body (alloc.vec.Vec.deref cur) recs henv_cur hw2_cap as
            ⟨w3, pushed, hpushed, hplen, hpEl⟩
          have hpw : workWeight view nodes.val pushed =
              recs.val.length * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) := by
            rw [← hplen]
            apply workWeight_const
            intro a ha
            obtain ⟨k, hk, rfl⟩ := List.getElem_of_mem ha
            obtain ⟨e, he, _⟩ := hpEl k (by omega) hk
            rw [he]; rfl
          have hww3 : workWeight view nodes.val w3.val =
              workWeight view nodes.val w1.val + 1 +
                domSizeOf view dom.val * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) := by
            rw [hpushed, hw2, workWeight_append, workWeight_append, hpw, hrecs_len]
            simp [workWeight, actWeight]
          refine ⟨by omega, ?_, by omega⟩
          rw [hpushed, hw2, List.reverse_append, List.reverse_append]
          simp only [List.reverse_singleton, List.cons_append, List.nil_append]
          let getEnv : rule.eval.Action → alloc.vec.Vec U32
            | .Eval _ e => e
            | _ => cur
          have hemap : (pushed.reverse.map getEnv).map
              (fun e => Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val body.val) (ruleEnvOf e.val)) =
              ((ruleViewOf view).recs dom.val).map (fun a =>
                Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val body.val) (a :: ruleEnvOf cur.val)) := by
            rw [← hrecs_map, List.map_map, List.map_map]
            apply List.ext_getElem (by simp [hplen])
            intro k hk1 hk2
            simp only [List.getElem_map, Function.comp_def]
            have hkl : k < pushed.length := by simpa using hk1
            have hrev_idx : pushed.length - 1 - k < pushed.length := by omega
            obtain ⟨e, he1, he2⟩ := hpEl (pushed.length - 1 - k) (by omega) hrev_idx
            have hget_rev : pushed.reverse[k]'(by simpa using hkl) = .Eval body e := by
              rw [List.getElem_reverse]; exact he1
            rw [hget_rev]
            simp only [getEnv]
            have hidx_eq : recs.val.length - 1 - (pushed.length - 1 - k) = k := by omega
            have hev : e.val = cur.val ++ [recs.val[k]'(by omega)] := by
              rw [he2, hdvC]; congr 2; exact getElem_idx_eq recs.val _ _ _ _ hidx_eq
            simp [ruleEnvOf, hev]
          apply evalRel_push_evals view nodes.val body hbn _ _ res pushed.reverse (pushed.reverse.map getEnv) (by simp)
          · intro k hk
            have hkl : k < pushed.length := by simpa using hk
            have hrev_idx : pushed.length - 1 - k < pushed.length := by omega
            obtain ⟨e, he1, he2⟩ := hpEl (pushed.length - 1 - k) (by omega) hrev_idx
            have hget_rev : pushed.reverse[k]'(by simpa using hkl) = .Eval body e := by
              rw [List.getElem_reverse]; exact he1
            have hget_env : (pushed.reverse.map getEnv)[k]'hk = e := by
              rw [List.getElem_map, hget_rev]
            rw [hget_env, hget_rev]
            refine ⟨rfl, ?_⟩
            rw [he2, hdvC]
            rw [hast'] at henv; simp [Calculus.Rule.cost] at henv
            have hn1 : 1 ≤ domSizeOf view dom.val := by omega
            have h1 : Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) ≤
                domSizeOf view dom.val * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) :=
              Nat.le_mul_of_pos_left _ hn1
            simp; omega
          · rw [hemap]
            apply EvalRel.applySome (by simp [← hrecs_map])
            rw [hast'] at hrest
            simpa [Calculus.Rule.eval, hwhole] using hrest
        | Reach dom body src dst =>
          have hblt : body.val < idx.val := hwf_i
          have hbn : body.val < nodes.val.length := Nat.lt_trans hblt hidx
          have hast' : astOf nodes.val idx.val =
              .reach dom.val (astOf nodes.val body.val) src.val dst.val := by
            simpa [hblt] using hast
          have hcost_r : actWeight view nodes.val (.Eval idx cur) =
              2 + (1 + domSizeOf view dom.val + domSizeOf view dom.val +
                   domSizeOf view dom.val * domSizeOf view dom.val) *
                  Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) := by
            rw [hcost_eq, hast']; rfl
          have hcb_pos := cost_pos (domSizeOf view) (astOf nodes.val body.val)
          have hdvC : (alloc.vec.Vec.deref cur).val = cur.val := by
            simp [alloc.vec.Vec.deref, Slice.from_val]
          step with rule_env_get_spec as ⟨x, hx⟩
          step with rule_env_get_spec as ⟨y, hy⟩
          have hdom_get :
              (if dom < view.domains.len then
                do
                  let d ← view.domains.index_usize dom
                  ok (d.whole, alloc.vec.Vec.deref d.recs)
              else do
                let s1 ← lift (Array.to_slice (Std.Array.empty U32))
                ok (false, s1)) ⦃ p =>
                p.1 = (ruleViewOf view).whole dom.val ∧
                p.2.val.map (·.val) = (ruleViewOf view).recs dom.val ∧
                p.2.val.length = domSizeOf view dom.val ⦄ := by
            split
            · rename_i hdlt
              have hdlt' : dom.val < view.domains.val.length := hdlt
              step as ⟨d, hd⟩
              simp [ruleViewOf, domSizeOf, hdlt', ← hd, alloc.vec.Vec.deref, Slice.from_val]
            · rename_i hdge
              have hdge' : ¬ dom.val < view.domains.val.length := hdge
              simp [ruleViewOf, domSizeOf, hdge', lift, bind_ok, Std.Array.empty, Array.to_slice]
          step with hdom_get as ⟨whole, recs, hwhole, hrecs_map, hrecs_len⟩
          have hw1len : w1.val.length ≤ workWeight view nodes.val w1.val := workWeight_ge_len _ _ _
          have hedges_le : 1 + domSizeOf view dom.val + domSizeOf view dom.val +
              domSizeOf view dom.val * domSizeOf view dom.val ≤
              (1 + domSizeOf view dom.val + domSizeOf view dom.val +
                domSizeOf view dom.val * domSizeOf view dom.val) *
                Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) :=
            Nat.le_mul_of_pos_right _ hcb_pos
          have hw1_lt : w1.val.length < Usize.max := by omega
          step as ⟨w2, hw2⟩
          have henv_cur : (alloc.vec.Vec.deref cur).val.length + 1 < Usize.max := by
            rw [hdvC]; rw [hast'] at henv; simp [Calculus.Rule.cost] at henv
            have : 1 ≤ (1 + domSizeOf view dom.val + domSizeOf view dom.val +
                domSizeOf view dom.val * domSizeOf view dom.val) *
                Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) := by
              exact Nat.mul_pos (by omega) hcb_pos
            omega
          have hw2_capB : w2.val.length + recs.val.length * recs.val.length ≤ Usize.max := by
            simp [hw2, hrecs_len]; omega
          step with rule_push_reach_between_spec w2 body (alloc.vec.Vec.deref cur) recs henv_cur hw2_capB as
            ⟨w3, pBet, hpBet, hpBetLen, hpBetEl⟩
          have hw3_capT : w3.val.length + recs.val.length ≤ Usize.max := by
            simp [hpBet, hw2, hpBetLen, hrecs_len]; omega
          step with rule_push_reach_to_y_spec w3 body (alloc.vec.Vec.deref cur) recs y henv_cur hw3_capT as
            ⟨w4, pToY, hpToY, hpToYLen, hpToYEl⟩
          have hw4_capF : w4.val.length + recs.val.length ≤ Usize.max := by
            simp [hpToY, hpBet, hw2, hpToYLen, hpBetLen, hrecs_len]; omega
          step with rule_push_reach_from_x_spec w4 body (alloc.vec.Vec.deref cur) x recs henv_cur hw4_capF as
            ⟨w5, pFromX, hpFromX, hpFromXLen, hpFromXEl⟩
          step with rule_push_env2_spec (alloc.vec.Vec.deref cur) x y henv_cur as
            ⟨eDir, heDir, heDirEnv⟩
          have hw5_lt : w5.val.length < Usize.max := by
            simp [hpFromX, hpToY, hpBet, hw2, hpFromXLen, hpToYLen, hpBetLen, hrecs_len]; omega
          step as ⟨w6, hw6⟩
          -- Weights of pushed chunks
          have hpwBet : workWeight view nodes.val pBet =
              recs.val.length * recs.val.length * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) := by
            rw [← hpBetLen]
            apply workWeight_const
            intro a ha
            obtain ⟨k, hk, rfl⟩ := List.getElem_of_mem ha
            have hn_pos : 0 < recs.val.length := by
              by_contra h0
              have hrl : recs.val.length = 0 := by omega
              rw [hrl, Nat.zero_mul] at hpBetLen; omega
            have hr_lt : k / recs.val.length < recs.val.length := Nat.div_lt_of_lt_mul (by rw [← hpBetLen]; exact hk)
            have hc_lt : k % recs.val.length < recs.val.length := Nat.mod_lt _ hn_pos
            have hk_eq : k / recs.val.length * recs.val.length + k % recs.val.length = k := by
              rw [Nat.mul_comm]; exact Nat.div_add_mod k recs.val.length
            obtain ⟨e, he, _⟩ := hpBetEl (k / recs.val.length) hr_lt (k % recs.val.length) hc_lt (by rw [hk_eq]; exact hk)
            have hget : pBet[k] = .Eval body e := by
              rw [← he]; exact getElem_idx_eq pBet _ _ _ _ hk_eq.symm
            rw [hget]; rfl
          have hpwToY : workWeight view nodes.val pToY =
              recs.val.length * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) := by
            rw [← hpToYLen]; apply workWeight_const; intro a ha
            obtain ⟨k, hk, rfl⟩ := List.getElem_of_mem ha
            obtain ⟨e, he, _⟩ := hpToYEl k (by omega) hk
            rw [he]; rfl
          have hpwFromX : workWeight view nodes.val pFromX =
              recs.val.length * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) := by
            rw [← hpFromXLen]; apply workWeight_const; intro a ha
            obtain ⟨k, hk, rfl⟩ := List.getElem_of_mem ha
            obtain ⟨e, he, _⟩ := hpFromXEl k (by omega) hk
            rw [he]; rfl
          have hww6 : workWeight view nodes.val w6.val =
              workWeight view nodes.val w1.val + 1 +
                (1 + domSizeOf view dom.val + domSizeOf view dom.val +
                 domSizeOf view dom.val * domSizeOf view dom.val) *
                Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) := by
            rw [hw6, hpFromX, hpToY, hpBet, hw2,
              workWeight_append, workWeight_append, workWeight_append, workWeight_append, workWeight_append,
              hpwBet, hpwToY, hpwFromX, hrecs_len]
            simp only [workWeight, List.map_singleton, List.sum_singleton, actWeight]
            ring
          refine ⟨by omega, ?_, by omega⟩
          rw [hw6, hpFromX, hpToY, hpBet, hw2]
          simp only [List.reverse_append, List.reverse_cons, List.reverse_nil, List.cons_append, List.nil_append,
            List.append_assoc]
          have hcb_bound : cur.val.length + 2 + 2 * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) ≤ Usize.max := by
            rw [hast'] at henv; simp only [Calculus.Rule.cost] at henv
            have h1 : 1 * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) ≤
                (1 + domSizeOf view dom.val + domSizeOf view dom.val +
                 domSizeOf view dom.val * domSizeOf view dom.val) *
                Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) :=
              Nat.mul_le_mul_right _ (by omega)
            omega
          let rFn : Nat → Nat → Calculus.Tri :=
            fun a b => Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val body.val) (b :: a :: ruleEnvOf cur.val)
          let getEnv : rule.eval.Action → alloc.vec.Vec U32
            | .Eval _ e => e
            | _ => cur
          -- Push direct
          apply EvalRel.evalNode hbn (by simp [heDir, hdvC]; omega)
          -- Push pFromX.reverse
          have hrlen : recs.len.val = recs.val.length := rfl
          have hfx_push : EvalRel view nodes.val
              (pFromX.reverse ++ (pToY.reverse ++ (pBet.reverse ++ (.ApplyReach whole (Slice.len recs) :: w1.val.reverse))))
              (vs.val.map ruleFactOf ++ [rFn x.val y.val]) res := by
            apply evalRel_push_evals view nodes.val body hbn _ _ res pFromX.reverse (pFromX.reverse.map getEnv) (by simp)
            · intro k hk
              have hkl : k < pFromX.length := by simpa using hk
              have hrev_idx : pFromX.length - 1 - k < pFromX.length := by omega
              obtain ⟨e, he1, he2⟩ := hpFromXEl (pFromX.length - 1 - k) (by omega) hrev_idx
              have hgr : pFromX.reverse[k]'(by simpa using hkl) = .Eval body e := by
                rw [List.getElem_reverse]; exact he1
              have hge : (pFromX.reverse.map getEnv)[k]'hk = e := by rw [List.getElem_map, hgr]
              rw [hge, hgr]; refine ⟨rfl, ?_⟩; simp [he2, hdvC]; omega
            · -- Push pToY.reverse
              apply evalRel_push_evals view nodes.val body hbn _ _ res pToY.reverse (pToY.reverse.map getEnv) (by simp)
              · intro k hk
                have hkl : k < pToY.length := by simpa using hk
                have hrev_idx : pToY.length - 1 - k < pToY.length := by omega
                obtain ⟨e, he1, he2⟩ := hpToYEl (pToY.length - 1 - k) (by omega) hrev_idx
                have hgr : pToY.reverse[k]'(by simpa using hkl) = .Eval body e := by
                  rw [List.getElem_reverse]; exact he1
                have hge : (pToY.reverse.map getEnv)[k]'hk = e := by rw [List.getElem_map, hgr]
                rw [hge, hgr]; refine ⟨rfl, ?_⟩; simp [he2, hdvC]; omega
              · -- Push pBet.reverse
                apply evalRel_push_evals view nodes.val body hbn _ _ res pBet.reverse (pBet.reverse.map getEnv) (by simp)
                · intro k hk
                  have hk_lt : k < pBet.length := by simpa using hk
                  have hrev_idx : pBet.length - 1 - k < pBet.length := by omega
                  have hn_pos : 0 < recs.val.length := by
                    by_contra h0
                    have hrl : recs.val.length = 0 := by omega
                    rw [hrl, Nat.zero_mul] at hpBetLen; omega
                  let idx' := pBet.length - 1 - k
                  have hr_lt : idx' / recs.val.length < recs.val.length := Nat.div_lt_of_lt_mul (by rw [← hpBetLen]; exact hrev_idx)
                  have hc_lt : idx' % recs.val.length < recs.val.length := Nat.mod_lt _ hn_pos
                  have hidx_eq : idx' / recs.val.length * recs.val.length + idx' % recs.val.length = idx' := by
                    rw [Nat.mul_comm]; exact Nat.div_add_mod idx' recs.val.length
                  obtain ⟨e, he1, he2⟩ := hpBetEl (idx' / recs.val.length) hr_lt (idx' % recs.val.length) hc_lt (by rw [hidx_eq]; exact hrev_idx)
                  have hgr : pBet.reverse[k]'(by simpa using hk_lt) = .Eval body e := by
                    rw [List.getElem_reverse]; rw [← he1]; exact getElem_idx_eq pBet _ _ _ _ hidx_eq.symm
                  have hge : (pBet.reverse.map getEnv)[k]'hk = e := by rw [List.getElem_map, hgr]
                  rw [hge, hgr]; refine ⟨rfl, ?_⟩; simp [he2, hdvC]; omega
                · -- ApplyReach!
                  apply EvalRel.applyReach ((ruleViewOf view).recs dom.val) rFn x.val y.val
                    (by simp [← hrecs_map]) (by rw [hrlen, hrecs_len]; omega) rfl
                    (by simp [hpFromXLen])
                    (by
                      intro j hj
                      rw [hrlen] at hj
                      simp only [List.getElem_map]
                      have hrev_idx : pFromX.length - 1 - j < pFromX.length := by omega
                      obtain ⟨e, he1, he2⟩ := hpFromXEl (pFromX.length - 1 - j) (by omega) hrev_idx
                      have hgr : pFromX.reverse[j]'(by simp [hpFromXLen]; omega) = .Eval body e := by
                        rw [List.getElem_reverse]; exact he1
                      rw [hgr]; simp only [getEnv]
                      have hidx : recs.val.length - 1 - (pFromX.length - 1 - j) = j := by omega
                      have hev : e.val = cur.val ++ [x, recs.val[j]'hj] := by
                        rw [he2, hdvC]; congr 2; congr 1; exact getElem_idx_eq recs.val _ _ _ _ hidx
                      simp [rFn, ruleEnvOf, hev, ← hrecs_map])
                    (by simp [hpToYLen])
                    (by
                      intro j hj
                      rw [hrlen] at hj
                      simp only [List.getElem_map]
                      have hrev_idx : pToY.length - 1 - j < pToY.length := by omega
                      obtain ⟨e, he1, he2⟩ := hpToYEl (pToY.length - 1 - j) (by omega) hrev_idx
                      have hgr : pToY.reverse[j]'(by simp [hpToYLen]; omega) = .Eval body e := by
                        rw [List.getElem_reverse]; exact he1
                      rw [hgr]; simp only [getEnv]
                      have hidx : recs.val.length - 1 - (pToY.length - 1 - j) = j := by omega
                      have hev : e.val = cur.val ++ [recs.val[j]'hj, y] := by
                        rw [he2, hdvC]; congr 2; exact getElem_idx_eq recs.val _ _ _ _ hidx
                      simp [rFn, ruleEnvOf, hev, ← hrecs_map])
                    (by simp [hpBetLen])
                    (by
                      intro r hr c hc
                      rw [hrlen] at hr hc
                      simp only [List.getElem_map]
                      have hrc_lt : r * recs.val.length + c < recs.val.length * recs.val.length := by
                        have : r * recs.val.length + recs.val.length ≤ recs.val.length * recs.val.length := by
                          rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right _ hr
                        omega
                      let r' := recs.val.length - 1 - r
                      let c' := recs.val.length - 1 - c
                      have hr'_lt : r' < recs.val.length := by omega
                      have hc'_lt : c' < recs.val.length := by omega
                      have hr'c'_lt : r' * recs.val.length + c' < pBet.length := by
                        have : r' * recs.val.length + recs.val.length ≤ recs.val.length * recs.val.length := by
                          rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right _ hr'_lt
                        omega
                      have hrev_eq : pBet.length - 1 - (r * recs.val.length + c) = r' * recs.val.length + c' := by
                        have hsub : r' * recs.val.length + r * recs.val.length = (recs.val.length - 1) * recs.val.length := by
                          rw [← Nat.add_mul]; congr 1; omega
                        have htot : (recs.val.length - 1) * recs.val.length + recs.val.length =
                            recs.val.length * recs.val.length := by
                          rw [← Nat.succ_mul]; congr 1; omega
                        omega
                      obtain ⟨e, he1, he2⟩ := hpBetEl r' hr'_lt c' hc'_lt hr'c'_lt
                      have hgr : pBet.reverse[r * recs.len.val + c]'(by simp [hpBetLen, hrlen]; exact hrc_lt) = .Eval body e := by
                        rw [List.getElem_reverse]; rw [← he1]; exact getElem_idx_eq pBet _ _ _ _ (by rw [hrlen]; exact hrev_eq)
                      rw [hgr]; simp only [getEnv]
                      have hre : recs.val.length - 1 - r' = r := by omega
                      have hce : recs.val.length - 1 - c' = c := by omega
                      have hev : e.val = cur.val ++ [recs.val[r]'hr, recs.val[c]'hc] := by
                        rw [he2, hdvC]; congr 2
                        · exact getElem_idx_eq recs.val _ _ _ _ hre
                        · congr 1; exact getElem_idx_eq recs.val _ _ _ _ hce
                      simp [rFn, ruleEnvOf, hev, ← hrecs_map])
                  · rw [hast'] at hrest
                    have hx' : x.val = (ruleEnvOf cur.val).getD src.val 0 := by simpa [hdvC] using hx
                    have hy' : y.val = (ruleEnvOf cur.val).getD dst.val 0 := by simpa [hdvC] using hy
                    simpa [Calculus.Rule.eval, hwhole, hx', hy', rFn] using hrest
          simpa [rFn, heDirEnv, hdvC] using hfx_push
      | applyNot hrest =>
        rename_i vals0 a0
        apply spec_bind_cont
        unfold rule.eval.eval_apply
        dsimp only
        have hvslen : vs.val.length = vals0.length + 1 := by
          have := congrArg List.length hvsEq; simp at this; omega
        have hvl : vs.len.val = vs.val.length := rfl
        have h1v : (1#usize).val = 1 := rfl
        step as ⟨b1, hb1⟩
        have hb1f : b1 = false := by
          cases hb1v : b1 with
          | false => rfl
          | true =>
            have h0 : vs.val.length = 0 := by simpa [hb1v] using hb1
            omega
        simp only [hb1f, Bool.false_eq_true, ↓reduceIte]
        step as ⟨i5, hi5⟩
        step as ⟨a1, ha1⟩
        step as ⟨i7, hi7⟩
        have hdvV : (alloc.vec.Vec.deref vs).val = vs.val := by
          simp [alloc.vec.Vec.deref, Slice.from_val]
        step with rule_slice_facts_spec (alloc.vec.Vec.deref vs) 0#usize i7
          (by change 0 ≤ i7.val; omega) (by rw [hdvV]; omega) as ⟨vs1, hvs1⟩
        step with rule_not_t_implements as ⟨nf, hnf⟩
        have hvs1_len : vs1.val.length = vals0.length := by
          rw [hvs1, hdvV]; simp; omega
        have hvs1_lt : vs1.val.length < Usize.max := by omega
        step as ⟨vs2, hvs2⟩
        have hvs1_map : vs1.val.map ruleFactOf = vals0 := by
          rw [hvs1, hdvV]
          have : i7.val = vals0.length := by omega
          rw [List.drop_zero, this, Nat.sub_zero, List.map_take, hvsEq, List.take_left]
        have ha1_eq : ruleFactOf a1 = a0 := by
          have hi5' : i5.val = vals0.length := by omega
          have hget : (vs.val.map ruleFactOf)[vals0.length]'(by rw [hvsEq]; simp) = a0 := by
            simp [hvsEq]
          rw [List.getElem_map] at hget
          simpa [ha1, hi5'] using hget
        refine ⟨by simp [hvs2, hvs1_len]; rw [hww] at hb; simp [actWeight] at hb; omega, ?_,
          by rw [hww]; simp [actWeight]⟩
        rw [hvs2, List.map_append, List.map_singleton, hvs1_map, hnf, ha1_eq]
        exact hrest
      | applyAnd hrest =>
        rename_i vals0 a0 b0
        apply spec_bind_cont
        unfold rule.eval.eval_apply
        dsimp only
        have hvslen : vs.val.length = vals0.length + 2 := by
          have := congrArg List.length hvsEq; simp at this; omega
        have hvl : vs.len.val = vs.val.length := rfl
        have h1v : (1#usize).val = 1 := rfl
        have h2v : (2#usize).val = 2 := rfl
        have hge2 : vs.len ≥ 2#usize := by change (2#usize).val ≤ vs.val.length; omega
        simp only [hge2, ↓reduceIte]
        step as ⟨i6, hi6⟩
        step as ⟨a1, ha1⟩
        step as ⟨i8, hi8⟩
        step as ⟨b1, hb1⟩
        step as ⟨i10, hi10⟩
        have hdvV : (alloc.vec.Vec.deref vs).val = vs.val := by
          simp [alloc.vec.Vec.deref, Slice.from_val]
        step with rule_slice_facts_spec (alloc.vec.Vec.deref vs) 0#usize i10
          (by change 0 ≤ i10.val; omega) (by rw [hdvV]; omega) as ⟨vs1, hvs1⟩
        step with rule_and_t_implements as ⟨af, haf⟩
        have hvs1_len : vs1.val.length = vals0.length := by
          rw [hvs1, hdvV]; simp; omega
        have hvs1_lt : vs1.val.length < Usize.max := by omega
        step as ⟨vs2, hvs2⟩
        have hvs1_map : vs1.val.map ruleFactOf = vals0 := by
          rw [hvs1, hdvV]
          have : i10.val = vals0.length := by omega
          rw [List.drop_zero, this, Nat.sub_zero, List.map_take, hvsEq, List.take_left]
        have ha1_eq : ruleFactOf a1 = a0 := by
          have hi6' : i6.val = vals0.length := by omega
          have hget : (vs.val.map ruleFactOf)[vals0.length]'(by rw [hvsEq]; simp) = a0 := by
            simp [hvsEq]
          rw [List.getElem_map] at hget
          simpa [ha1, hi6'] using hget
        have hb1_eq : ruleFactOf b1 = b0 := by
          have hi8' : i8.val = vals0.length + 1 := by omega
          have hget : (vs.val.map ruleFactOf)[vals0.length + 1]'(by rw [hvsEq]; simp) = b0 := by
            simp [hvsEq]
          rw [List.getElem_map] at hget
          simpa [hb1, hi8'] using hget
        refine ⟨by simp [hvs2, hvs1_len]; rw [hww] at hb; simp [actWeight] at hb; omega, ?_,
          by rw [hww]; simp [actWeight]⟩
        rw [hvs2, List.map_append, List.map_singleton, hvs1_map, haf, ha1_eq, hb1_eq]
        exact hrest
      | applySome hilen hrest =>
        rename_i whole cnt vals0 items
        apply spec_bind_cont
        unfold rule.eval.eval_apply
        dsimp only
        have hvslen : vs.val.length = vals0.length + cnt.val := by
          have := congrArg List.length hvsEq; simp [hilen] at this; omega
        have hvl : vs.len.val = vs.val.length := rfl
        have hgec : vs.len ≥ cnt := by change cnt.val ≤ vs.val.length; omega
        simp only [hgec, ↓reduceIte]
        step as ⟨start, hstart⟩
        have hst : start.val = vals0.length := by omega
        have hdvV : (alloc.vec.Vec.deref vs).val = vs.val := by
          simp [alloc.vec.Vec.deref, Slice.from_val]
        step with rule_slice_facts_spec (alloc.vec.Vec.deref vs) start vs.len
          (by omega) (by rw [hdvV]; exact Nat.le_refl _) as ⟨itVec, hitVec⟩
        have hdvI : (alloc.vec.Vec.deref itVec).val = itVec.val := by
          simp [alloc.vec.Vec.deref, Slice.from_val]
        step with rule_some_t_implements whole (alloc.vec.Vec.deref itVec) as ⟨sf, hsf⟩
        step with rule_slice_facts_spec (alloc.vec.Vec.deref vs) 0#usize start
          (by change 0 ≤ start.val; omega) (by rw [hdvV]; omega) as ⟨vs1, hvs1⟩
        have hvs1_len : vs1.val.length = vals0.length := by
          rw [hvs1, hdvV]; simp; omega
        have hvs1_lt : vs1.val.length < Usize.max := by
          rw [hww] at hb; simp [actWeight] at hb; omega
        step as ⟨vs2, hvs2⟩
        have hit_map : itVec.val.map ruleFactOf = items := by
          rw [hitVec, hdvV, hst, List.map_take, List.map_drop, hvsEq, List.drop_left]
          have : vs.len.val - vals0.length = items.length := by omega
          rw [this, List.take_length]
        have hvs1_map : vs1.val.map ruleFactOf = vals0 := by
          rw [hvs1, hdvV, hst, List.drop_zero, Nat.sub_zero, List.map_take, hvsEq, List.take_left]
        refine ⟨by simp [hvs2, hvs1_len]; rw [hww] at hb; simp [actWeight] at hb; omega, ?_,
          by rw [hww]; simp [actWeight]⟩
        rw [hvs2, List.map_append, List.map_singleton, hvs1_map, hsf, hdvI, hit_map]
        exact hrest
      | applyReach N r x y hn hrmax hdir hfxLen hfx htyLen hty hbetLen hbet hrest =>
        rename_i whole cnt vals0 fromX toY between direct
        apply spec_bind_cont
        unfold rule.eval.eval_apply
        dsimp only
        have hvslen : vs.val.length = vals0.length + (1 + cnt.val + cnt.val + cnt.val * cnt.val) := by
          have := congrArg List.length hvsEq; simp [hfxLen, htyLen, hbetLen] at this; omega
        have hvl : vs.len.val = vs.val.length := rfl
        have h1val : (1#usize).val = 1 := rfl
        have hsat1 : (core.num.Usize.saturating_add 1#usize cnt).val = 1 + cnt.val :=
          usize_sat_add_val 1#usize cnt (by omega)
        have hsat2 : (core.num.Usize.saturating_add (core.num.Usize.saturating_add 1#usize cnt) cnt).val =
            1 + cnt.val + cnt.val := by
          rw [usize_sat_add_val _ cnt (by omega), hsat1]
        simp only [lift, bind_ok]
        step with rule_sat_mul_spec cnt cnt as ⟨c2, hc2⟩
        have hc2' : c2.val = cnt.val * cnt.val := by rw [hc2, Nat.min_eq_left (by omega)]
        have hneed : (core.num.Usize.saturating_add
            (core.num.Usize.saturating_add (core.num.Usize.saturating_add 1#usize cnt) cnt) c2).val =
            1 + cnt.val + cnt.val + cnt.val * cnt.val := by
          rw [usize_sat_add_val _ c2 (by omega), hsat2, hc2']
        have hgen : vs.len ≥ core.num.Usize.saturating_add
            (core.num.Usize.saturating_add (core.num.Usize.saturating_add 1#usize cnt) cnt) c2 := by
          change (core.num.Usize.saturating_add _ _).val ≤ vs.val.length; omega
        simp only [hgen, ↓reduceIte]
        step as ⟨start, hstart⟩
        have hst : start.val = vals0.length := by omega
        step as ⟨dirF, hdirF⟩
        step as ⟨i9, hi9⟩
        step as ⟨i10, hi10⟩
        have hdvV : (alloc.vec.Vec.deref vs).val = vs.val := by
          simp [alloc.vec.Vec.deref, Slice.from_val]
        step with rule_slice_facts_spec (alloc.vec.Vec.deref vs) i9 i10
          (by omega) (by rw [hdvV]; omega) as ⟨fxVec, hfxVec⟩
        step as ⟨i11, hi11⟩
        step as ⟨i12, hi12⟩
        step as ⟨i13, hi13⟩
        step with rule_slice_facts_spec (alloc.vec.Vec.deref vs) i11 i13
          (by omega) (by rw [hdvV]; omega) as ⟨tyVec, htyVec⟩
        step as ⟨i14, hi14⟩
        step as ⟨i15, hi15⟩
        step with rule_slice_facts_spec (alloc.vec.Vec.deref vs) i15 vs.len
          (by omega) (by rw [hdvV]; exact Nat.le_refl _) as ⟨btVec, hbtVec⟩
        have hdir_eq : ruleFactOf dirF = r x y := by
          have hget : (vs.val.map ruleFactOf)[vals0.length]'(by rw [hvsEq]; simp) = direct := by
            simp [hvsEq, List.append_assoc]
          rw [List.getElem_map] at hget
          rw [← hdir]; simpa [hdirF, hst] using hget
        have hfx_map : fxVec.val.map ruleFactOf = fromX := by
          rw [hfxVec, hdvV, List.map_take, List.map_drop, hvsEq]
          have hi9' : i9.val = vals0.length + 1 := by omega
          have hdiff : i10.val - i9.val = fromX.length := by omega
          rw [hdiff, hi9']
          have : vals0 ++ [direct] ++ fromX ++ toY ++ between =
              (vals0 ++ [direct]) ++ (fromX ++ (toY ++ between)) := by simp [List.append_assoc]
          rw [this, List.drop_left' (by simp), List.take_left]
        have hty_map : tyVec.val.map ruleFactOf = toY := by
          rw [htyVec, hdvV, List.map_take, List.map_drop, hvsEq]
          have hi11' : i11.val = vals0.length + 1 + fromX.length := by omega
          have hdiff : i13.val - i11.val = toY.length := by omega
          rw [hdiff, hi11']
          have : vals0 ++ [direct] ++ fromX ++ toY ++ between =
              (vals0 ++ [direct] ++ fromX) ++ (toY ++ between) := by simp [List.append_assoc]
          rw [this, List.drop_left' (by simp [List.length_append]; omega), List.take_left]
        have hbt_map : btVec.val.map ruleFactOf = between := by
          rw [hbtVec, hdvV, List.map_take, List.map_drop, hvsEq]
          have hi15' : i15.val = vals0.length + 1 + fromX.length + toY.length := by omega
          have hdiff : vs.len.val - i15.val = between.length := by omega
          rw [hdiff, hi15']
          have : vals0 ++ [direct] ++ fromX ++ toY ++ between =
              (vals0 ++ [direct] ++ fromX ++ toY) ++ between := by simp [List.append_assoc]
          rw [this, List.drop_left' (by simp [List.length_append]; omega), List.take_length]
        have hdvF : (alloc.vec.Vec.deref fxVec).val = fxVec.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
        have hdvT : (alloc.vec.Vec.deref tyVec).val = tyVec.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
        have hdvB : (alloc.vec.Vec.deref btVec).val = btVec.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
        have hfxLen' : cnt.val ≤ (alloc.vec.Vec.deref fxVec).val.length := by
          rw [hdvF]; have := congrArg List.length hfx_map; simp at this; omega
        have htyLen' : cnt.val ≤ (alloc.vec.Vec.deref tyVec).val.length := by
          rw [hdvT]; have := congrArg List.length hty_map; simp at this; omega
        have hbtLen' : cnt.val * cnt.val ≤ (alloc.vec.Vec.deref btVec).val.length := by
          rw [hdvB]; have := congrArg List.length hbt_map; simp at this; omega
        step with rule_reach_computes N r x y whole cnt dirF
          (alloc.vec.Vec.deref fxVec) (alloc.vec.Vec.deref tyVec) (alloc.vec.Vec.deref btVec)
          hn hfxLen' htyLen' hbtLen' (by omega) hdir_eq
          (by
            intro j hj
            have hjf : j < fxVec.val.length := by rw [← hdvF]; omega
            have h2 := congrArg (fun l => l[j]?) hfx_map
            simp only [List.getElem?_map, List.getElem?_eq_getElem hjf, Option.map_some,
              List.getElem?_eq_getElem (show j < fromX.length by omega), Option.some.injEq] at h2
            rw [← hfx j hj, ← h2]
            congr 1; simp [hdvF])
          (by
            intro j hj
            have hjt : j < tyVec.val.length := by rw [← hdvT]; omega
            have h2 := congrArg (fun l => l[j]?) hty_map
            simp only [List.getElem?_map, List.getElem?_eq_getElem hjt, Option.map_some,
              List.getElem?_eq_getElem (show j < toY.length by omega), Option.some.injEq] at h2
            rw [← hty j hj, ← h2]
            congr 1; simp [hdvT])
          (by
            intro i hi j hj
            have hij : i * cnt.val + j < cnt.val * cnt.val := by
              have : i * cnt.val + cnt.val ≤ cnt.val * cnt.val := by
                rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right _ hi
              omega
            have hjb : i * cnt.val + j < btVec.val.length := by rw [← hdvB]; omega
            have h2 := congrArg (fun l => l[i * cnt.val + j]?) hbt_map
            simp only [List.getElem?_map, List.getElem?_eq_getElem hjb, Option.map_some,
              List.getElem?_eq_getElem (show i * cnt.val + j < between.length by omega), Option.some.injEq] at h2
            rw [← hbet i hi j hj, ← h2]
            congr 1; simp [hdvB]) as
          ⟨rf, hrf⟩
        step with rule_slice_facts_spec (alloc.vec.Vec.deref vs) 0#usize start
          (by change 0 ≤ start.val; omega) (by rw [hdvV]; omega) as ⟨vs1, hvs1⟩
        have hvs1_len : vs1.val.length = vals0.length := by rw [hvs1, hdvV]; simp; omega
        have hvs1_lt : vs1.val.length < Usize.max := by rw [hww] at hb; simp [actWeight] at hb; omega
        step as ⟨vs2, hvs2⟩
        have hvs1_map : vs1.val.map ruleFactOf = vals0 := by
          rw [hvs1, hdvV, hst, List.drop_zero, Nat.sub_zero, List.map_take, hvsEq]
          have : vals0 ++ [direct] ++ fromX ++ toY ++ between =
              vals0 ++ ([direct] ++ fromX ++ toY ++ between) := by simp [List.append_assoc]
          rw [this, List.take_left]
        refine ⟨by simp [hvs2, hvs1_len]; rw [hww] at hb; simp [actWeight] at hb; omega, ?_,
          by rw [hww]; simp [actWeight]⟩
        rw [hvs2, List.map_append, List.map_singleton, hvs1_map, hrf]
        exact hrest
  · exact ⟨hbound, hrel⟩

/-- `rule.eval.eval` computes `Calculus.Rule.eval` (`eval_is_calculus`, #1758). -/
theorem rule_eval_is_calculus (view : rule.View) (nodes : Slice rule.Node)
    (root : Usize) (env : Slice U32)
    (hwf : WellFormedNodes nodes.val) (hroot : root.val < nodes.val.length)
    (hcap : env.val.length + 2 * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val root.val) ≤ Usize.max) :
    rule.eval.eval view nodes root env ⦃ r =>
      ruleFactOf r = Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val root.val) (ruleEnvOf env.val) ⦄ := by
  unfold rule.eval.eval
  dsimp only
  have hnotge : ¬ root ≥ nodes.len := by change ¬ nodes.val.length ≤ root.val; omega
  simp only [hnotge, ↓reduceIte]
  step with rule_copy_u32_spec as ⟨ev, hev⟩
  step as ⟨w0, hw0⟩
  have hw0_eq : w0.val = [.Eval root ev] := by simp [hw0, alloc.vec.Vec.new]
  have hcap' : Calculus.Rule.cost (domSizeOf view) (astOf nodes.val root.val) ≤ Usize.max := by omega
  have hbd : (alloc.vec.Vec.new guard.Fact).val.length + workWeight view nodes.val w0.val ≤
      Calculus.Rule.cost (domSizeOf view) (astOf nodes.val root.val) := by
    simp [alloc.vec.Vec.new, hw0_eq, workWeight, actWeight]
  have hrel0 : EvalRel view nodes.val w0.val.reverse
      ((alloc.vec.Vec.new guard.Fact).val.map ruleFactOf)
      (Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val root.val) (ruleEnvOf env.val)) := by
    simp only [hw0_eq, List.reverse_singleton, alloc.vec.Vec.new]
    apply EvalRel.evalNode hroot (by rw [hev]; omega)
    simpa [hev] using EvalRel.nil
  step with rule_eval_loop_spec view nodes hwf w0 (alloc.vec.Vec.new guard.Fact)
    (Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val root.val) (ruleEnvOf env.val))
    (Calculus.Rule.cost (domSizeOf view) (astOf nodes.val root.val)) hcap' hbd hrel0 as
    ⟨out, fOut, houtEq, hfOut⟩
  step as ⟨emp, hemp⟩
  have hempf : emp = false := by
    cases hempv : emp with
    | false => rfl
    | true =>
      have h0 : out.val.length = 0 := by simpa [hempv] using hemp
      simp [houtEq] at h0
  simp only [hempf, Bool.false_eq_true, ↓reduceIte]
  have houtLen : out.val.length = 1 := by simp [houtEq]
  step as ⟨i2, hi2⟩
  step as ⟨rf, hrf⟩
  have hi20 : i2.val = 0 := by
    have : out.len.val = out.val.length := rfl
    omega
  rw [hrf]
  have hrfEq : out.val[i2.val]'(by omega) = fOut := by
    have h0 : out.val[0]'(by omega) = fOut := by simp [houtEq]
    rw [← h0]; exact getElem_idx_eq out.val _ _ _ _ hi20
  rw [hrfEq]
  exact hfOut

/-! ## Witness (`rule_witness_breaks`) -/

theorem rule_witness_loop_spec (view : rule.View) (nodes : Slice rule.Node)
    (body : Usize) (env : Slice U32) (recs : alloc.vec.Vec U32) (i : Usize)
    (hwf : WellFormedNodes nodes.val) (hbody : body.val < nodes.val.length)
    (hcap : env.val.length + 1 + 2 * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) ≤ Usize.max)
    (hi : i.val ≤ recs.val.length) :
    rule.eval.witness_loop view.domains view.un view.bin view.default_un view.default_bin
      nodes body env recs i ⦃ opt =>
        opt.map (·.val) =
          ((recs.val.drop i.val).map (·.val)).find? (fun a =>
            decide (Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val body.val)
              (a :: ruleEnvOf env.val) = .no)) ⦄ := by
  unfold rule.eval.witness_loop
  apply loop.spec_decr_nat (fun k : Usize => recs.val.length - k.val)
    (fun k : Usize => k.val ≤ recs.val.length ∧
      ((recs.val.drop k.val).map (·.val)).find? (fun a =>
        decide (Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val body.val)
          (a :: ruleEnvOf env.val) = .no)) =
      ((recs.val.drop i.val).map (·.val)).find? (fun a =>
        decide (Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val body.val)
          (a :: ruleEnvOf env.val) = .no)))
  · intro k ⟨hk, hpk⟩
    unfold rule.eval.witness_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < recs.val.length := by scalar_tac
      step as ⟨a, ha⟩
      step with rule_push_env1_spec env a (by omega) as ⟨nxt, hnxt, hnxtEnv⟩
      have hdvN : (alloc.vec.Vec.deref nxt).val = nxt.val := by
        simp [alloc.vec.Vec.deref, Slice.from_val]
      have hcapN : (alloc.vec.Vec.deref nxt).val.length +
          2 * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) ≤ Usize.max := by
        rw [hdvN, hnxt]; simp; omega
      step with rule_eval_is_calculus view nodes body (alloc.vec.Vec.deref nxt) hwf hbody hcapN as
        ⟨f2, hf2⟩
      have hdrop : recs.val.drop k.val = a :: recs.val.drop (k.val + 1) := by
        rw [List.drop_eq_getElem_cons hkl, ← ha]
      rw [hdrop, List.map_cons, List.find?_cons] at hpk
      have hf2' : ruleFactOf f2 =
          Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val body.val) (a.val :: ruleEnvOf env.val) := by
        simpa [hdvN, hnxtEnv] using hf2
      cases f2 with
      | Unmet =>
        simp only [bind_ok, ↓reduceIte, WP.spec_ok, Option.map_some]
        have hno : Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val body.val)
            (a.val :: ruleEnvOf env.val) = .no := hf2'.symm
        simp only [hno, decide_true] at hpk
        exact hpk
      | Met =>
        simp only [bind_ok, Bool.false_eq_true, ↓reduceIte]
        have hne : Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val body.val)
            (a.val :: ruleEnvOf env.val) ≠ .no := by rw [← hf2']; simp [ruleFactOf]
        step as ⟨k', hk'⟩
        have hk1 : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hk1]; simpa [hne] using hpk
      | Unknown =>
        simp only [bind_ok, Bool.false_eq_true, ↓reduceIte]
        have hne : Calculus.Rule.eval (ruleViewOf view) (astOf nodes.val body.val)
            (a.val :: ruleEnvOf env.val) ≠ .no := by rw [← hf2']; simp [ruleFactOf]
        step as ⟨k', hk'⟩
        have hk1 : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hk1]; simpa [hne] using hpk
    · rename_i hge
      have hlen : k.val = recs.val.length := by scalar_tac
      rw [hlen, List.drop_length, List.map_nil, List.find?_nil] at hpk
      simp only [WP.spec_ok, Option.map_none]
      exact hpk
  · exact ⟨hi, rfl⟩

/-- `rule.eval.witness` computes `Calculus.Rule.witness` (`witness_breaks`, #1758). -/
theorem rule_witness_breaks (view : rule.View) (nodes : Slice rule.Node)
    (dom body : Usize) (env : Slice U32)
    (hwf : WellFormedNodes nodes.val) (hbody : body.val < nodes.val.length)
    (hcap : env.val.length + 1 + 2 * Calculus.Rule.cost (domSizeOf view) (astOf nodes.val body.val) ≤ Usize.max) :
    rule.eval.witness view nodes dom body env ⦃ opt =>
      opt.map (·.val) =
        Calculus.Rule.witness (ruleViewOf view) dom.val (astOf nodes.val body.val) (ruleEnvOf env.val) ⦄ := by
  unfold rule.eval.witness
  dsimp only
  split
  · rename_i hdge
    have hdge' : ¬ dom.val < view.domains.val.length := by scalar_tac
    simp [WP.spec_ok, Calculus.Rule.witness, ruleViewOf, hdge']
  · rename_i hdlt
    have hdlt' : dom.val < view.domains.val.length := by scalar_tac
    step as ⟨d, hd⟩
    apply WP.spec_mono (rule_witness_loop_spec view nodes body env d.recs 0#usize hwf hbody hcap (by simp))
    intro opt hopt
    simp [hopt, Calculus.Rule.witness, ruleViewOf, hdlt', ← hd]

end Writfold.Core.Conform
