import Extracted.WritfoldCore.Rule
import Extracted.WritfoldCore.Rule.Types
import Calculus.Rule

/-!
# Conformance for `writfold_core::rule` base combinators and lookups (#1758)

Maps `guard.Fact ↔ Calculus.Tri`, `rule.View → Calculus.Rule.View`, and
post-order `rule.Node` arenas → `Calculus.Rule.F`, and proves conformance for
`sat_mul`, `not_t`, `and_t`, `some_t`, `lone_t`, `un_val`, `bin_val`, and `env_get`.
-/

namespace Writfold.Core.Conform

open Aeneas Aeneas.Std writfold_core

/-- Map `guard.Fact` to `Calculus.Tri`. -/
def ruleFactOf : guard.Fact → Calculus.Tri
  | .Met => .yes
  | .Unmet => .no
  | .Unknown => .unknown

theorem ruleFactOf_onto : Function.Surjective ruleFactOf := by
  intro t; cases t with
  | yes => exact ⟨.Met, rfl⟩
  | no => exact ⟨.Unmet, rfl⟩
  | unknown => exact ⟨.Unknown, rfl⟩

/-- Map a stack-ordered `env` (`env[len - 1]` is var `0`) to De Bruijn list `e`. -/
def ruleEnvOf (env : List U32) : List Nat :=
  env.reverse.map (·.val)

/-- Lookup a unary entry in a list of `rule.UnEntry`. -/
def unLookup : List rule.UnEntry → Nat → Nat → Calculus.Tri → Calculus.Tri
  | [], _, _, fb => fb
  | e :: rest, p, a, fb =>
    if e.pred.val = p ∧ e.item.val = a then ruleFactOf e.val else unLookup rest p a fb

/-- Lookup a binary entry in a list of `rule.BinEntry`. -/
def binLookup : List rule.BinEntry → Nat → Nat → Nat → Calculus.Tri → Calculus.Tri
  | [], _, _, _, fb => fb
  | e :: rest, q, a, b, fb =>
    if e.rel.val = q ∧ e.src.val = a ∧ e.dst.val = b then ruleFactOf e.val
    else binLookup rest q a b fb

/-- Map a `rule.View` to `Calculus.Rule.View`. -/
def ruleViewOf (v : rule.View) : Calculus.Rule.View where
  recs d := if h : d < v.domains.val.length then v.domains.val[d].recs.val.map (·.val) else []
  whole d := if h : d < v.domains.val.length then v.domains.val[d].whole else false
  un p a := unLookup v.un.val p a (ruleFactOf v.default_un)
  bin q a b := binLookup v.bin.val q a b (ruleFactOf v.default_bin)

/-- Post-order well-formedness: every child index in `nodes[i]` is strictly `< i`. -/
def WellFormedNodes (nodes : List rule.Node) : Prop :=
  ∀ i (hi : i < nodes.length),
    match nodes[i] with
    | .Un _ _ | .Bin _ _ _ | .Same _ _ => True
    | .Not c => c.val < i
    | .And l r => l.val < i ∧ r.val < i
    | .Some _ b => b.val < i
    | .Reach _ b _ _ => b.val < i

/-- Decode `nodes[idx]` into `Calculus.Rule.F` by structural recursion on `idx`. -/
def astOf (nodes : List rule.Node) : Nat → Calculus.Rule.F
  | idx =>
    if h : idx < nodes.length then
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
        if hb : b.val < idx then .reach d.val (astOf nodes b.val) s.val t.val else .same 0 0
    else .same 0 0
termination_by idx => idx

theorem astOf_extend (nodes more : List rule.Node) (hwf : WellFormedNodes nodes) :
    ∀ idx, idx < nodes.length → astOf (nodes ++ more) idx = astOf nodes idx := by
  intro idx
  induction idx using Nat.strong_induction_on with
  | h idx ih =>
    intro hlt
    have hlt' : idx < (nodes ++ more).length := by simp; omega
    have hget : (nodes ++ more)[idx]'hlt' = nodes[idx]'hlt := List.getElem_append_left hlt
    have hwf_i := hwf idx hlt
    unfold astOf
    simp only [hlt, hlt', ↓reduceDIte, hget]
    cases hn : nodes[idx]'hlt <;> simp only [hn] at hwf_i ⊢
    · rename_i c
      simp only [hwf_i, ↓reduceDIte, ih c.val hwf_i (Nat.lt_trans hwf_i hlt)]
    · rename_i l r
      simp only [hwf_i.1, hwf_i.2, ↓reduceDIte,
        ih l.val hwf_i.1 (Nat.lt_trans hwf_i.1 hlt),
        ih r.val hwf_i.2 (Nat.lt_trans hwf_i.2 hlt)]
    · rename_i d b
      simp only [hwf_i, ↓reduceDIte, ih b.val hwf_i (Nat.lt_trans hwf_i hlt)]
    · rename_i d b s t
      simp only [hwf_i, ↓reduceDIte, ih b.val hwf_i (Nat.lt_trans hwf_i hlt)]

theorem usize_sat_add_val (a b : Usize) (h : a.val + b.val ≤ Usize.max) :
    (core.num.Usize.saturating_add a b).val = a.val + b.val := by
  simp only [core.num.Usize.saturating_add, UScalar.saturating_add, UScalar.val]
  rw [BitVec.toNat_ofNat]
  rw [Nat.min_eq_right (by simp only [UScalar.val] at h; scalar_tac)]
  apply Nat.mod_eq_of_lt
  have : a.val + b.val < 2 ^ UScalarTy.Usize.numBits := by scalar_tac
  simpa only [UScalar.val] using this

theorem rule_sat_mul_spec (a b : Usize) :
    rule.sat_mul a b ⦃ r => r.val = min (a.val * b.val) Usize.max ⦄ := by
  unfold rule.sat_mul
  split
  · rename_i ha
    have ha0 : a.val = 0 := by scalar_tac
    simp [WP.spec_ok, ha0]
  · rename_i ha
    have ha0 : 0 < a.val := by
      have : a.val ≠ 0 := by intro h; apply ha; scalar_tac
      omega
    have hdiv : core.num.Usize.MAX / a ⦃ q => q.val = Usize.max / a.val ⦄ := by
      have hne : a ≠ 0#usize := ha
      step as ⟨q, hq⟩
      have hmax : core.num.Usize.MAX.val = Usize.max := rfl
      simp [WP.spec_ok, hq, hmax]
    step with hdiv as ⟨q, hq⟩
    split
    · rename_i hgt
      have hmul : Usize.max < a.val * b.val := by
        have hqb : q.val < b.val := by scalar_tac
        rw [hq] at hqb
        have h1 : Usize.max < a.val * (Usize.max / a.val + 1) := by
          have := Nat.div_add_mod Usize.max a.val
          have hmod := Nat.mod_lt Usize.max ha0
          rw [Nat.mul_add, Nat.mul_one]; omega
        have h2 : a.val * (Usize.max / a.val + 1) ≤ a.val * b.val :=
          Nat.mul_le_mul_left a.val hqb
        omega
      have hmax : core.num.Usize.MAX.val = Usize.max := rfl
      simp [WP.spec_ok, hmax, Nat.min_eq_right (Nat.le_of_lt hmul)]
    · rename_i hle
      have hqb : b.val ≤ Usize.max / a.val := by
        have : b.val ≤ q.val := by scalar_tac
        omega
      have hmul : a.val * b.val ≤ Usize.max := by
        calc a.val * b.val ≤ a.val * (Usize.max / a.val) := Nat.mul_le_mul_left a.val hqb
          _ ≤ Usize.max := Nat.mul_div_le Usize.max a.val
      step as ⟨prod, hprod⟩
      simp [WP.spec_ok, hprod, Nat.min_eq_left hmul]

theorem rule_not_t_implements (a : guard.Fact) :
    rule.not_t a ⦃ r => ruleFactOf r = Calculus.Tri.not (ruleFactOf a) ⦄ := by
  cases a <;> simp [rule.not_t, WP.spec_ok, ruleFactOf, Calculus.Tri.not]

theorem rule_and_t_implements (a b : guard.Fact) :
    rule.and_t a b ⦃ r => ruleFactOf r = Calculus.Tri.and (ruleFactOf a) (ruleFactOf b) ⦄ := by
  cases a <;> cases b <;> simp [rule.and_t, WP.spec_ok, ruleFactOf, Calculus.Tri.and]

theorem rule_some_t_loop_spec (whole : Bool) (vals : Slice guard.Fact)
    (allUnmet : Bool) (i : Usize) (hi : i.val ≤ vals.val.length)
    (hnoYes : ∀ j (hj : j < i.val) (hj' : j < vals.val.length), vals.val[j] ≠ .Met)
    (hall : allUnmet = true ↔
      ∀ j (hj : j < i.val) (hj' : j < vals.val.length), vals.val[j] = .Unmet) :
    rule.some_t_loop whole vals allUnmet i ⦃ r =>
      ruleFactOf r = Calculus.Rule.someT whole (vals.val.map ruleFactOf) ⦄ := by
  unfold rule.some_t_loop
  apply loop.spec_decr_nat (fun x : Bool × Usize => vals.val.length - x.2.val)
    (fun x : Bool × Usize => x.2.val ≤ vals.val.length ∧
      (∀ j (hj : j < x.2.val) (hj' : j < vals.val.length), vals.val[j] ≠ .Met) ∧
      (x.1 = true ↔
        ∀ j (hj : j < x.2.val) (hj' : j < vals.val.length), vals.val[j] = .Unmet))
  · rintro ⟨au, k⟩ ⟨hk, hny, hau⟩
    dsimp only at hk hny hau
    unfold rule.some_t_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < vals.val.length := by scalar_tac
      step as ⟨f, hf⟩
      cases f with
      | Met =>
        simp only [WP.spec_ok, ruleFactOf]
        symm
        apply Calculus.Rule.someT_yes.mpr
        exact List.mem_map.mpr ⟨.Met, by rw [hf]; exact List.getElem_mem hkl, rfl⟩
      | Unmet =>
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · intro j hj hj'
          by_cases hjk : j < k.val
          · exact hny j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hf]; intro h; cases h
        · rw [hau]
          constructor
          · intro h j hj hj'
            by_cases hjk : j < k.val
            · exact h j hjk hj'
            · have : j = k.val := by scalar_tac
              subst this; exact hf.symm
          · intro h j hj hj'
            exact h j (by omega) hj'
      | Unknown =>
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · intro j hj hj'
          by_cases hjk : j < k.val
          · exact hny j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hf]; intro h; cases h
        · simp only [Bool.false_eq_true, false_iff]
          intro h
          have := h k.val (by scalar_tac) hkl
          rw [← hf] at this; cases this
    · rename_i hge
      have hlen : k.val = vals.val.length := by scalar_tac
      have hno : Calculus.Tri.yes ∉ vals.val.map ruleFactOf := by
        intro hm
        obtain ⟨f, hf, hrf⟩ := List.mem_map.mp hm
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hf
        cases hv : vals.val[j] with
        | Met => exact hny j (by omega) hj hv
        | Unmet => rw [hv] at hrf; cases hrf
        | Unknown => rw [hv] at hrf; cases hrf
      cases whole with
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, ruleFactOf,
          Calculus.Rule.someT, hno, Bool.false_and]
      | true =>
        cases au with
        | true =>
          simp only [↓reduceIte, WP.spec_ok, ruleFactOf]
          symm
          apply Calculus.Rule.someT_no_intro
          intro t ht
          obtain ⟨f, hf, rfl⟩ := List.mem_map.mp ht
          obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hf
          have := hau.mp rfl j (by omega) hj
          simp [this, ruleFactOf]
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, ruleFactOf,
            Calculus.Rule.someT, hno, Bool.true_and]
          cases ha : (vals.val.map ruleFactOf).all (· == .no) with
          | false => rfl
          | true =>
            exfalso
            have hallu : ∀ j (hj : j < k.val) (hj' : j < vals.val.length), vals.val[j] = .Unmet := by
              intro j _ hj'
              have h1 := List.all_eq_true.mp ha (ruleFactOf vals.val[j])
                (List.mem_map.mpr ⟨vals.val[j], List.getElem_mem hj', rfl⟩)
              cases hv : vals.val[j] <;> simp [hv, ruleFactOf] at h1 ⊢
            have := hau.mpr hallu
            cases this
  · exact ⟨hi, hnoYes, hall⟩

theorem rule_some_t_implements (whole : Bool) (vals : Slice guard.Fact) :
    rule.some_t whole vals ⦃ r =>
      ruleFactOf r = Calculus.Rule.someT whole (vals.val.map ruleFactOf) ⦄ :=
  rule_some_t_loop_spec whole vals true 0#usize (by simp)
    (by intro j hj; simp at hj) (by simp)

private theorem count_take_succ {α : Type} [BEq α] (l : List α) (x : α) (k : Nat)
    (hk : k < l.length) :
    (l.take (k + 1)).count x = (l.take k).count x + (if l[k] == x then 1 else 0) := by
  rw [List.take_succ_eq_append_getElem hk, List.count_append, List.count_singleton]

theorem rule_lone_t_loop_spec (whole : Bool) (vals : Slice guard.Fact)
    (mets unks i : Usize) (hi : i.val ≤ vals.val.length)
    (hm : mets.val = ((vals.val.take i.val).map ruleFactOf).count .yes)
    (hm2 : mets.val < 2)
    (hu : unks.val = ((vals.val.take i.val).map ruleFactOf).count .unknown) :
    rule.lone_t_loop whole vals mets unks i ⦃ r =>
      ruleFactOf r = Calculus.Rule.loneT whole (vals.val.map ruleFactOf) ⦄ := by
  unfold rule.lone_t_loop
  apply loop.spec_decr_nat (fun x : Usize × Usize × Usize => vals.val.length - x.2.2.val)
    (fun x : Usize × Usize × Usize => x.2.2.val ≤ vals.val.length ∧
      x.1.val = ((vals.val.take x.2.2.val).map ruleFactOf).count .yes ∧
      x.1.val < 2 ∧
      x.2.1.val = ((vals.val.take x.2.2.val).map ruleFactOf).count .unknown)
  · rintro ⟨mc, uc, k⟩ ⟨hk, hmc, hmc2, huc⟩
    dsimp only at hk hmc hmc2 huc
    unfold rule.lone_t_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < vals.val.length := by scalar_tac
      have hlenm : k.val < (vals.val.map ruleFactOf).length := by simp [hkl]
      have htake : ∀ t, ((vals.val.take (k.val + 1)).map ruleFactOf).count t =
          ((vals.val.take k.val).map ruleFactOf).count t +
            (if ruleFactOf vals.val[k.val] == t then 1 else 0) := by
        intro t
        rw [List.map_take, List.map_take, count_take_succ (vals.val.map ruleFactOf) t k.val hlenm]
        simp
      step as ⟨f, hf⟩
      cases f with
      | Met =>
        have hsat : (core.num.Usize.saturating_add mc 1#usize).val = mc.val + 1 :=
          usize_sat_add_val mc 1#usize (by scalar_tac)
        simp only [lift, bind_ok]
        split
        · rename_i hge2
          simp only [WP.spec_ok, ruleFactOf]
          have hge_all : 2 ≤ (vals.val.map ruleFactOf).count .yes := by
            have h1 : ((vals.val.take (k.val + 1)).map ruleFactOf).count .yes = mc.val + 1 := by
              rw [htake .yes, ← hf]; simp [ruleFactOf, hmc]
            have hsub : ((vals.val.take (k.val + 1)).map ruleFactOf).count .yes ≤
                (vals.val.map ruleFactOf).count .yes := by
              conv_rhs => rw [← List.take_append_drop (k.val + 1) vals.val]
              rw [List.map_append, List.count_append]
              omega
            have h2 : 2 ≤ mc.val + 1 := by scalar_tac
            omega
          exact ((Calculus.Rule.lone_is_counted whole (vals.val.map ruleFactOf)).2.mpr hge_all).symm
        · rename_i hlt2
          step as ⟨k', hk'⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac, ?_, by scalar_tac⟩
          · have hk1 : k'.val = k.val + 1 := by scalar_tac
            rw [hk1, htake .yes, ← hf]; simp [ruleFactOf, hmc, hsat]
          · have hk1 : k'.val = k.val + 1 := by scalar_tac
            rw [hk1, htake .unknown, ← hf]; simp [ruleFactOf, huc]
      | Unmet =>
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, hmc2, ?_, by scalar_tac⟩
        · have hk1 : k'.val = k.val + 1 := by scalar_tac
          rw [hk1, htake .yes, ← hf]; simp [ruleFactOf, hmc]
        · have hk1 : k'.val = k.val + 1 := by scalar_tac
          rw [hk1, htake .unknown, ← hf]; simp [ruleFactOf, huc]
      | Unknown =>
        have huc_le : uc.val ≤ k.val := by
          rw [huc]
          have h1 := List.count_le_length (a := Calculus.Tri.unknown)
            (l := (vals.val.take k.val).map ruleFactOf)
          have h2 : ((vals.val.take k.val).map ruleFactOf).length = k.val := by
            simp [Nat.min_eq_left (Nat.le_of_lt hkl)]
          omega
        have hsat : (core.num.Usize.saturating_add uc 1#usize).val = uc.val + 1 :=
          usize_sat_add_val uc 1#usize (by scalar_tac)
        simp only [lift, bind_ok]
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, hmc2, ?_, by scalar_tac⟩
        · have hk1 : k'.val = k.val + 1 := by scalar_tac
          rw [hk1, htake .yes, ← hf]; simp [ruleFactOf, hmc]
        · have hk1 : k'.val = k.val + 1 := by scalar_tac
          rw [hk1, htake .unknown, ← hf]; simp [ruleFactOf, huc, hsat]
    · rename_i hge
      have hlen : k.val = vals.val.length := by scalar_tac
      have htake_all : vals.val.take k.val = vals.val := by rw [hlen, List.take_length]
      rw [htake_all] at hmc huc
      have hnot2 : ¬ 2 ≤ (vals.val.map ruleFactOf).count .yes := by omega
      cases whole with
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, ruleFactOf,
          Calculus.Rule.loneT, hnot2, Bool.false_and]
      | true =>
        simp only [↓reduceIte]
        split
        · rename_i hu0
          have hu0' : (vals.val.map ruleFactOf).count .unknown = 0 := by scalar_tac
          simp only [WP.spec_ok, ruleFactOf, Calculus.Rule.loneT,
            hnot2, hu0', beq_self_eq_true, Bool.and_self, ↓reduceIte]
        · rename_i hune
          have hu0' : (vals.val.map ruleFactOf).count .unknown ≠ 0 := by
            intro h; apply hune; scalar_tac
          have hbeq : ((vals.val.map ruleFactOf).count .unknown == 0) = false :=
            beq_false_of_ne hu0'
          simp only [WP.spec_ok, ruleFactOf, Calculus.Rule.loneT,
            hnot2, hbeq, Bool.and_false, Bool.false_eq_true, ↓reduceIte]
  · exact ⟨hi, hm, hm2, hu⟩

theorem rule_lone_t_implements (whole : Bool) (vals : Slice guard.Fact) :
    rule.lone_t whole vals ⦃ r =>
      ruleFactOf r = Calculus.Rule.loneT whole (vals.val.map ruleFactOf) ⦄ :=
  rule_lone_t_loop_spec whole vals 0#usize 0#usize 0#usize (by simp) (by simp) (by simp) (by simp)

theorem rule_un_val_loop_spec (entries : Slice rule.UnEntry) (pred item : U32)
    (fb : guard.Fact) (i : Usize) (hi : i.val ≤ entries.val.length) :
    rule.un_val_loop entries pred item fb i ⦃ r =>
      ruleFactOf r = unLookup (entries.val.drop i.val) pred.val item.val (ruleFactOf fb) ⦄ := by
  unfold rule.un_val_loop
  apply loop.spec_decr_nat (fun k : Usize => entries.val.length - k.val)
    (fun k : Usize => k.val ≤ entries.val.length ∧
      unLookup (entries.val.drop k.val) pred.val item.val (ruleFactOf fb) =
      unLookup (entries.val.drop i.val) pred.val item.val (ruleFactOf fb))
  · intro k ⟨hk, hpk⟩
    unfold rule.un_val_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < entries.val.length := by scalar_tac
      step as ⟨e, he⟩
      have hdrop : entries.val.drop k.val = e :: entries.val.drop (k.val + 1) := by
        rw [List.drop_eq_getElem_cons hkl, ← he]
      rw [hdrop] at hpk
      simp only [unLookup] at hpk
      split
      · rename_i hp
        split
        · rename_i hr
          have hpv : e.pred.val = pred.val := by rw [hp]
          have hrv : e.item.val = item.val := by rw [hr]
          simp [WP.spec_ok, ← hpk, hpv, hrv]
        · rename_i hr
          have hrv : e.item.val ≠ item.val := by intro h; apply hr; scalar_tac
          step as ⟨k', hk'⟩
          have hk1 : k'.val = k.val + 1 := by scalar_tac
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hk1]; simpa [hrv] using hpk
      · rename_i hp
        have hpv : e.pred.val ≠ pred.val := by intro h; apply hp; scalar_tac
        step as ⟨k', hk'⟩
        have hk1 : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hk1]; simpa [hpv] using hpk
    · rename_i hge
      have hlen : k.val = entries.val.length := by scalar_tac
      rw [hlen, List.drop_length] at hpk
      simp [WP.spec_ok, ← hpk, unLookup]
  · exact ⟨hi, rfl⟩

theorem rule_un_val_spec (entries : Slice rule.UnEntry) (pred item : U32) (fb : guard.Fact) :
    rule.un_val entries pred item fb ⦃ r =>
      ruleFactOf r = unLookup entries.val pred.val item.val (ruleFactOf fb) ⦄ := by
  simpa using rule_un_val_loop_spec entries pred item fb 0#usize (by simp)

theorem rule_bin_val_loop_spec (entries : Slice rule.BinEntry) (rel src dst : U32)
    (fb : guard.Fact) (i : Usize) (hi : i.val ≤ entries.val.length) :
    rule.bin_val_loop entries rel src dst fb i ⦃ r =>
      ruleFactOf r = binLookup (entries.val.drop i.val) rel.val src.val dst.val (ruleFactOf fb) ⦄ := by
  unfold rule.bin_val_loop
  apply loop.spec_decr_nat (fun k : Usize => entries.val.length - k.val)
    (fun k : Usize => k.val ≤ entries.val.length ∧
      binLookup (entries.val.drop k.val) rel.val src.val dst.val (ruleFactOf fb) =
      binLookup (entries.val.drop i.val) rel.val src.val dst.val (ruleFactOf fb))
  · intro k ⟨hk, hpk⟩
    unfold rule.bin_val_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < entries.val.length := by scalar_tac
      step as ⟨e, he⟩
      have hdrop : entries.val.drop k.val = e :: entries.val.drop (k.val + 1) := by
        rw [List.drop_eq_getElem_cons hkl, ← he]
      rw [hdrop] at hpk
      simp only [binLookup] at hpk
      split
      · rename_i hrl
        split
        · rename_i hs
          split
          · rename_i hd
            have h1 : e.rel.val = rel.val := by rw [hrl]
            have h2 : e.src.val = src.val := by rw [hs]
            have h3 : e.dst.val = dst.val := by rw [hd]
            simp [WP.spec_ok, ← hpk, h1, h2, h3]
          · rename_i hd
            have h3 : e.dst.val ≠ dst.val := by intro h; apply hd; scalar_tac
            step as ⟨k', hk'⟩
            have hk1 : k'.val = k.val + 1 := by scalar_tac
            refine ⟨by scalar_tac, ?_, by scalar_tac⟩
            rw [hk1]; simpa [h3] using hpk
        · rename_i hs
          have h2 : e.src.val ≠ src.val := by intro h; apply hs; scalar_tac
          step as ⟨k', hk'⟩
          have hk1 : k'.val = k.val + 1 := by scalar_tac
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hk1]; simpa [h2] using hpk
      · rename_i hrl
        have h1 : e.rel.val ≠ rel.val := by intro h; apply hrl; scalar_tac
        step as ⟨k', hk'⟩
        have hk1 : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hk1]; simpa [h1] using hpk
    · rename_i hge
      have hlen : k.val = entries.val.length := by scalar_tac
      rw [hlen, List.drop_length] at hpk
      simp [WP.spec_ok, ← hpk, binLookup]
  · exact ⟨hi, rfl⟩

theorem rule_bin_val_spec (entries : Slice rule.BinEntry) (rel src dst : U32) (fb : guard.Fact) :
    rule.bin_val entries rel src dst fb ⦃ r =>
      ruleFactOf r = binLookup entries.val rel.val src.val dst.val (ruleFactOf fb) ⦄ := by
  simpa using rule_bin_val_loop_spec entries rel src dst fb 0#usize (by simp)

theorem rule_env_get_spec (env : Slice U32) (var : Usize) :
    rule.env_get env var ⦃ r => r.val = (ruleEnvOf env.val).getD var.val 0 ⦄ := by
  unfold rule.env_get
  dsimp only
  split
  · rename_i hlt
    have hvl : var.val < env.val.length := by scalar_tac
    step as ⟨i2, hi2⟩
    step as ⟨i3, hi3⟩
    step as ⟨v, hv⟩
    simp only [WP.spec_ok, ruleEnvOf, List.getD_eq_getElem?_getD,
      List.getElem?_eq_getElem (show var.val < (env.val.reverse.map (·.val)).length by simp [hvl]),
      Option.getD_some, List.getElem_map, List.getElem_reverse]
    have hi3' : i3.val = env.val.length - 1 - var.val := by scalar_tac
    simpa [hi3'] using congrArg UScalar.val hv
  · rename_i hge
    have hvge : env.val.length ≤ var.val := by scalar_tac
    have hnone : (ruleEnvOf env.val)[var.val]? = none :=
      List.getElem?_eq_none (by simp [ruleEnvOf, hvge])
    simp [WP.spec_ok, List.getD_eq_getElem?_getD, hnone]

end Writfold.Core.Conform
