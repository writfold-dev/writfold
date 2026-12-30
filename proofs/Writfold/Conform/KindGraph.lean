import Extracted.WritfoldCore.Vocab.Graph
import Calculus.KindGraph
import Writfold.Account
import Writfold.Vocab
import Writfold.Instance
import Writfold.Conform.Search
import Writfold.Conform.WordsVocab
import Writfold.Conform.Counted
import Writfold.Conform.RuleBase

/-!
# Conformance of `writfold_core::vocab::graph` to `Calculus.KindGraph` (#1814, #1763, #1756)

Links the extracted pure Rust kernels `is_a_graph`, `kinds_acyclic`,
`shape_narrows`, `field_meet`, `one_lifecycle`, `extension_valid`, and
`abstract_fit` to the laws in `Calculus.KindGraph`.
-/

open Aeneas Aeneas.Std Result
open writfold_core
open Calculus Calculus.KindGraph

namespace Writfold.Core.Conform

/-- Abstraction of `vocab.graph.LifeCheck` into `Calculus.KindGraph.LifeCheck`. -/
def lifeCheckOf : vocab.graph.LifeCheck → Calculus.KindGraph.LifeCheck
  | .None => .none
  | .One x => .one x.val
  | .Conflict a b => .conflict a.val b.val

theorem lifeCheckOf_onto (c : Calculus.KindGraph.LifeCheck)
    (hb : match c with
      | .none => True
      | .one x => x ≤ U32.max
      | .conflict a b => a ≤ U32.max ∧ b ≤ U32.max) :
    ∃ r, lifeCheckOf r = c := by
  cases c with
  | none => exact ⟨.None, rfl⟩
  | one x => exact ⟨.One ⟨x, by scalar_tac⟩, rfl⟩
  | conflict a b => exact ⟨.Conflict ⟨a, by scalar_tac⟩ ⟨b, by scalar_tac⟩, rfl⟩

/-- Abstraction of `vocab.Shape` into `Calculus.Shape`. -/
def graphShapeOf : vocab.Shape → Calculus.Shape
  | .Text => .text
  | .Int lo hi => .int (lo.map fun x => x.val) (hi.map fun x => x.val)
  | .Bool => .bool
  | .OneOf => .oneOf

/-- Helper: exact `idx_mul` when product fits in `Usize.max`. -/
theorem kg_idx_mul_spec (a b : Usize) (h : a.val * b.val ≤ Usize.max) :
    vocab.graph.idx_mul a b ⦃ r => r.val = a.val * b.val ⦄ := by
  unfold vocab.graph.idx_mul
  split
  · rename_i h0
    have : a.val = 0 := by scalar_tac
    simp only [WP.spec_ok, this, Nat.zero_mul]; rfl
  · rename_i hne
    have ha : 0 < a.val := by scalar_tac
    step as ⟨q, hq⟩
    have hqv : q.val = Usize.max / a.val := by scalar_tac
    have hle : b.val ≤ Usize.max / a.val := (Nat.le_div_iff_mul_le ha).mpr (by rw [Nat.mul_comm]; exact h)
    have hng : ¬(b > q) := by
      change ¬(b.val > q.val); omega
    simp only [hng, ↓reduceIte]
    step as ⟨p, hp⟩
    scalar_tac

private theorem kg_getElem_eq {α : Type} {l : List α} {i j : Nat}
    (hij : i = j) (hj : j < l.length) : l[i]'(by omega) = l[j] := by
  subst hij; rfl

/-- Boolean predicate view of a `Slice Bool`. -/
def sliceBoolFn (s : Slice Bool) (i : Nat) : Bool :=
  if h : i < s.val.length then s.val[i] else false

/-- Edge matrix view of a flat `n × n` `Slice Bool`. -/
def sliceEdgeFn (n : Nat) (edges : Slice Bool) (src dst : Nat) : Bool :=
  if h : src * n + dst < edges.val.length then edges.val[src * n + dst] else false

theorem kg_parent_edge_spec (n : Usize) (read edges : Slice Bool) (src dst : Usize)
    (hmax : n.val * n.val ≤ Usize.max) :
    vocab.graph.parent_edge n read edges src dst ⦃ b =>
      b = parentEdge n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) src.val dst.val ⦄ := by
  unfold vocab.graph.parent_edge
  dsimp only
  split
  · rename_i hs
    have : ¬(src.val < n.val) := by scalar_tac
    simp [WP.spec_ok, parentEdge, this]
  · rename_i hs
    have hsn : src.val < n.val := by scalar_tac
    split
    · rename_i hd
      have : ¬(dst.val < n.val) := by scalar_tac
      simp [WP.spec_ok, parentEdge, this]
    · rename_i hd
      have hdn : dst.val < n.val := by scalar_tac
      split
      · rename_i hr
        have hsr : ¬(src.val < read.val.length) := by scalar_tac
        simp [WP.spec_ok, parentEdge, sliceBoolFn, hsn, hdn, hsr]
      · rename_i hr
        have hsr : src.val < read.val.length := by scalar_tac
        step as ⟨rb, hrb⟩
        have hrf : sliceBoolFn read src.val = rb := by
          unfold sliceBoolFn; rw [dif_pos hsr]; exact hrb.symm
        cases rb with
        | false =>
          simp [WP.spec_ok, parentEdge, hsn, hdn, hrf]
        | true =>
          simp only [↓reduceIte]
          have hmul_le : src.val * n.val ≤ Usize.max :=
            Nat.le_trans (Nat.mul_le_mul_right n.val (Nat.le_of_lt hsn)) hmax
          step with kg_idx_mul_spec src n hmul_le as ⟨p, hp⟩
          have hadd_le : p.val + dst.val ≤ Usize.max := by
            have : src.val * n.val + n.val ≤ n.val * n.val := by
              rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hsn
            omega
          have hsat : (core.num.Usize.saturating_add p dst).val = src.val * n.val + dst.val := by
            rw [usize_sat_add_val p dst hadd_le, hp]
          simp only [lift, bind_ok]
          split
          · rename_i he
            have he' : (core.num.Usize.saturating_add p dst).val < edges.val.length := by
              change (core.num.Usize.saturating_add p dst).val < (Slice.len edges).val at he
              simpa [Slice.len] using he
            have hel : src.val * n.val + dst.val < edges.val.length := by omega
            step as ⟨eb, heb⟩
            have hef : sliceEdgeFn n.val edges src.val dst.val = eb := by
              unfold sliceEdgeFn; rw [dif_pos hel]
              exact (kg_getElem_eq hsat.symm (by omega)).trans heb.symm
            simp [parentEdge, hsn, hdn, hrf, hef]
          · rename_i he
            have he' : ¬((core.num.Usize.saturating_add p dst).val < edges.val.length) := by
              change ¬((core.num.Usize.saturating_add p dst).val < (Slice.len edges).val) at he
              simpa [Slice.len] using he
            have hel : ¬(src.val * n.val + dst.val < edges.val.length) := by omega
            simp only [WP.spec_ok, parentEdge, hsn, hdn, hrf, decide_true, Bool.true_and]
            unfold sliceEdgeFn; rw [dif_neg hel]

theorem kg_step_scan_loop_spec (n : Usize) (read edges reached : Slice Bool) (dst src : Usize)
    (hsrc : src.val ≤ n.val) (hmax : n.val * n.val ≤ Usize.max)
    (hpre : ∀ k, k < src.val →
      (sliceBoolFn reached k && parentEdge n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) k dst.val) = false) :
    vocab.graph.step_scan_loop n read edges reached dst src ⦃ b =>
      b = (List.range n.val).any (fun k =>
        sliceBoolFn reached k && parentEdge n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) k dst.val) ⦄ := by
  unfold vocab.graph.step_scan_loop
  apply loop.spec_decr_nat (fun k : Usize => n.val - k.val)
    (fun k : Usize => k.val ≤ n.val ∧ ∀ j, j < k.val →
      (sliceBoolFn reached j && parentEdge n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) j dst.val) = false)
  · intro k ⟨hk, hpk⟩
    unfold vocab.graph.step_scan_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkn : k.val < n.val := by scalar_tac
      split
      · rename_i hrl
        have hkr : k.val < reached.val.length := by scalar_tac
        step as ⟨rb, hrb⟩
        have hrf : sliceBoolFn reached k.val = rb := by
          unfold sliceBoolFn; rw [dif_pos hkr]; exact hrb.symm
        cases rb with
        | true =>
          simp only [↓reduceIte]
          step with kg_parent_edge_spec n read edges k dst hmax as ⟨pe, hpe⟩
          cases pe with
          | true =>
            simp only [↓reduceIte, WP.spec_ok]
            symm
            rw [List.any_eq_true]
            exact ⟨k.val, List.mem_range.mpr hkn, by simp [hrf, ← hpe]⟩
          | false =>
            simp only [Bool.false_eq_true, ↓reduceIte]
            step as ⟨k', hk'⟩
            have hkv : k'.val = k.val + 1 := by scalar_tac
            refine ⟨by omega, ?_, by omega⟩
            intro j hj
            by_cases hjk : j < k.val
            · exact hpk j hjk
            · have : j = k.val := by omega
              subst this; simp [← hpe]
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩
          have hkv : k'.val = k.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, by omega⟩
          intro j hj
          by_cases hjk : j < k.val
          · exact hpk j hjk
          · have : j = k.val := by omega
            subst this; simp [hrf]
      · rename_i hrl
        have hkr : ¬(k.val < reached.val.length) := by scalar_tac
        have hrf : sliceBoolFn reached k.val = false := by unfold sliceBoolFn; rw [dif_neg hkr]
        step as ⟨k', hk'⟩
        have hkv : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        intro j hj
        by_cases hjk : j < k.val
        · exact hpk j hjk
        · have : j = k.val := by omega
          subst this; simp [hrf]
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      symm
      rw [Bool.eq_false_iff]
      intro hany
      rw [List.any_eq_true] at hany
      obtain ⟨j, hj, hjb⟩ := hany
      have := hpk j (by have := List.mem_range.mp hj; omega)
      simp [this] at hjb
  · exact ⟨hsrc, hpre⟩

theorem kg_step_one_spec (n : Usize) (read edges reached : Slice Bool) (dst : Usize)
    (hmax : n.val * n.val ≤ Usize.max) :
    vocab.graph.step_one n read edges reached dst ⦃ b =>
      b = stepGraph n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) (sliceBoolFn reached) dst.val ⦄ := by
  unfold vocab.graph.step_one
  dsimp only
  split
  · rename_i hdl
    have hdr : dst.val < reached.val.length := by scalar_tac
    step as ⟨rb, hrb⟩
    have hrf : sliceBoolFn reached dst.val = rb := by
      unfold sliceBoolFn; rw [dif_pos hdr]; exact hrb.symm
    cases rb with
    | true => simp [WP.spec_ok, stepGraph, hrf]
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      apply WP.spec_mono (kg_step_scan_loop_spec n read edges reached dst 0#usize
        (by simp) hmax (by intro k hk; simp at hk))
      intro b hb
      simp [stepGraph, hrf, hb]
  · rename_i hdl
    have hdr : ¬(dst.val < reached.val.length) := by scalar_tac
    have hrf : sliceBoolFn reached dst.val = false := by unfold sliceBoolFn; rw [dif_neg hdr]
    apply WP.spec_mono (kg_step_scan_loop_spec n read edges reached dst 0#usize
      (by simp) hmax (by intro k hk; simp at hk))
    intro b hb
    simp [stepGraph, hrf, hb]

theorem kg_step_graph_loop_spec (n : Usize) (read edges reached : Slice Bool)
    (next : alloc.vec.Vec Bool) (dst : Usize)
    (hdst : dst.val ≤ n.val) (hlen : next.val.length = dst.val)
    (hmax : n.val * n.val ≤ Usize.max) (hnmax : n.val ≤ Usize.max)
    (hacc : ∀ j (hj : j < dst.val),
      next.val[j]'(by omega) = stepGraph n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) (sliceBoolFn reached) j) :
    vocab.graph.step_graph_loop n read edges reached next dst ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length),
        res.val[j] = stepGraph n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) (sliceBoolFn reached) j ⦄ := by
  unfold vocab.graph.step_graph_loop
  apply loop.spec_decr_nat (fun q : alloc.vec.Vec Bool × Usize => n.val - q.2.val)
    (fun q : alloc.vec.Vec Bool × Usize => q.2.val ≤ n.val ∧ q.1.val.length = q.2.val ∧
      ∀ j (hj : j < q.2.val) (hj' : j < q.1.val.length),
        q.1.val[j] = stepGraph n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) (sliceBoolFn reached) j)
  · rintro ⟨cur, k⟩ ⟨hk, hclen, hck⟩
    dsimp only at hk hclen hck
    unfold vocab.graph.step_graph_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkn : k.val < n.val := by scalar_tac
      step with kg_step_one_spec n read edges reached k hmax as ⟨b, hb⟩
      have hpush : cur.val.length < Usize.max := by omega
      step with alloc.vec.Vec.push_spec as ⟨cur', hcur'⟩
      step as ⟨k', hk'⟩
      have hkv : k'.val = k.val + 1 := by scalar_tac
      have hlen' : cur'.val.length = k'.val := by simp [hcur', hclen, hkv]
      refine ⟨by omega, hlen', ?_, by omega⟩
      intro j hj hj'
      have h1 : cur'.val[j] = (cur.val ++ [b])[j]'(by simp [hclen]; omega) := by
        simp only [hcur']
      rw [h1]
      by_cases hjk : j < k.val
      · rw [List.getElem_append_left (by omega)]
        exact hck j hjk (by omega)
      · have hjeq : j = k.val := by omega
        subst hjeq
        rw [List.getElem_append_right (by omega)]
        simp [hclen, hb]
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨by omega, fun j hj hj' => hck j (by omega) hj'⟩
  · exact ⟨hdst, hlen, fun j hj _ => hacc j hj⟩

theorem kg_step_graph_spec (n : Usize) (read edges reached : Slice Bool)
    (hmax : n.val * n.val ≤ Usize.max) :
    vocab.graph.step_graph n read edges reached ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length),
        res.val[j] = stepGraph n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) (sliceBoolFn reached) j ⦄ :=
  kg_step_graph_loop_spec n read edges reached (alloc.vec.Vec.new Bool) 0#usize
    (by simp) (by simp [alloc.vec.Vec.new]) hmax (by scalar_tac) (by intro j hj; simp at hj)

/-- Vector-to-predicate bridge when vector has length `n` and `f j = false` for `j ≥ n`. -/
private theorem sliceBoolFn_eq_of_len {v : alloc.vec.Vec Bool} {n : Nat} {f : Nat → Bool}
    (hlen : v.val.length = n)
    (heq : ∀ j (hj : j < n), v.val[j]'(by omega) = f j)
    (hhi : ∀ j, n ≤ j → f j = false) :
    sliceBoolFn (alloc.vec.Vec.deref v) = f := by
  funext j
  unfold sliceBoolFn
  have hd : (alloc.vec.Vec.deref v).val = v.val := by simp [alloc.vec.Vec.deref]
  by_cases hj : j < n
  · have hjl : j < (alloc.vec.Vec.deref v).val.length := by rw [hd]; omega
    rw [dif_pos hjl]
    have : (alloc.vec.Vec.deref v).val[j]'hjl = v.val[j]'(by omega) := by
      simp [alloc.vec.Vec.deref]
    rw [this, heq j hj]
  · have hjl : ¬(j < (alloc.vec.Vec.deref v).val.length) := by rw [hd]; omega
    rw [dif_neg hjl]
    exact (hhi j (Nat.le_of_not_lt hj)).symm

private theorem stepGraph_out_of_range {n : Nat} {read : Nat → Bool} {edge : Nat → Nat → Bool}
    {cur : Nat → Bool} (hcur : ∀ j, n ≤ j → cur j = false) :
    ∀ j, n ≤ j → stepGraph n read edge cur j = false := by
  intro j hj
  unfold stepGraph
  have hc : cur j = false := hcur j hj
  simp only [hc, Bool.false_or]
  rw [Bool.eq_false_iff]
  intro hany
  rw [List.any_eq_true] at hany
  obtain ⟨s, _, hs⟩ := hany
  simp only [Bool.and_eq_true, parentEdge, decide_eq_true_eq] at hs
  omega

private theorem reachRounds_out_of_range {n : Nat} {read : Nat → Bool} {edge : Nat → Nat → Bool} :
    ∀ (r : Nat) (cur : Nat → Bool),
      (∀ j, n ≤ j → cur j = false) →
      ∀ j, n ≤ j → reachRounds n read edge r cur j = false
  | 0, cur, hcur, j, hj => hcur j hj
  | r + 1, cur, hcur, j, hj =>
      reachRounds_out_of_range r (stepGraph n read edge cur) (stepGraph_out_of_range hcur) j hj

private theorem reachRounds_add {n : Nat} {read : Nat → Bool} {edge : Nat → Nat → Bool} :
    ∀ (a b : Nat) (cur : Nat → Bool),
      reachRounds n read edge (a + b) cur =
        reachRounds n read edge b (reachRounds n read edge a cur)
  | 0, b, cur => by simp [reachRounds]
  | a + 1, b, cur => by
      have : a + 1 + b = (a + b) + 1 := by omega
      rw [this]
      exact reachRounds_add a b (stepGraph n read edge cur)

theorem kg_reach_from_loop_spec (n : Usize) (read edges : Slice Bool)
    (initFn : Nat → Bool) (hinitHi : ∀ j, n.val ≤ j → initFn j = false)
    (cur : alloc.vec.Vec Bool) (round : Usize)
    (hround : round.val ≤ n.val) (hmax : n.val * n.val ≤ Usize.max)
    (hlen : cur.val.length = n.val)
    (hcur : ∀ j (hj : j < n.val),
      cur.val[j]'(by omega) =
        reachRounds n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) round.val initFn j) :
    vocab.graph.reach_from_loop n read edges cur round ⦃ res =>
      res.val.length = n.val ∧
      sliceBoolFn (alloc.vec.Vec.deref res) =
        reachFrom n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) initFn ⦄ := by
  unfold vocab.graph.reach_from_loop
  apply loop.spec_decr_nat (fun q : alloc.vec.Vec Bool × Usize => n.val - q.2.val)
    (fun q : alloc.vec.Vec Bool × Usize => q.2.val ≤ n.val ∧ q.1.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < q.1.val.length),
        q.1.val[j] =
          reachRounds n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) q.2.val initFn j)
  · rintro ⟨c, r⟩ ⟨hr, hclen, hce⟩
    dsimp only at hr hclen hce
    unfold vocab.graph.reach_from_loop.body
    dsimp only
    split
    · rename_i hlt
      have hrn : r.val < n.val := by scalar_tac
      have hcFn : sliceBoolFn (alloc.vec.Vec.deref c) =
          reachRounds n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) r.val initFn :=
        sliceBoolFn_eq_of_len hclen (fun j hj => hce j hj (by omega))
          (reachRounds_out_of_range r.val initFn hinitHi)
      step with kg_step_graph_spec n read edges (alloc.vec.Vec.deref c) hmax as ⟨c', hc'len, hc'e⟩
      step as ⟨r', hr'⟩
      have hrv : r'.val = r.val + 1 := by scalar_tac
      refine ⟨by omega, hc'len, ?_, by omega⟩
      intro j hj hj'
      rw [hc'e j hj hj', hcFn, hrv, reachRounds_add r.val 1 initFn]
      rfl
    · rename_i hge
      have hrn : r.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      refine ⟨hclen, ?_⟩
      unfold reachFrom
      have hrf := sliceBoolFn_eq_of_len hclen (fun j hj => hce j hj (by omega))
        (reachRounds_out_of_range r.val initFn hinitHi)
      rw [hrn] at hrf
      exact hrf
  · exact ⟨hround, hlen, fun j hj _ => hcur j hj⟩

theorem kg_singleton_loop_spec (n kind : Usize) (out : alloc.vec.Vec Bool) (i : Usize)
    (hi : i.val ≤ n.val) (hlen : out.val.length = i.val)
    (hacc : ∀ j (hj : j < i.val), out.val[j]'(by omega) = decide (j = kind.val)) :
    vocab.graph.singleton_loop n kind out i ⦃ res =>
      res.val.length = n.val ∧
      ∀ j (hj : j < n.val) (hj' : j < res.val.length), res.val[j] = decide (j = kind.val) ⦄ := by
  unfold vocab.graph.singleton_loop
  apply loop.spec_decr_nat (fun q : alloc.vec.Vec Bool × Usize => n.val - q.2.val)
    (fun q : alloc.vec.Vec Bool × Usize => q.2.val ≤ n.val ∧ q.1.val.length = q.2.val ∧
      ∀ j (hj : j < q.2.val) (hj' : j < q.1.val.length), q.1.val[j] = decide (j = kind.val))
  · rintro ⟨cur, k⟩ ⟨hk, hclen, hck⟩
    dsimp only at hk hclen hck
    unfold vocab.graph.singleton_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkn : k.val < n.val := by scalar_tac
      have hpush : cur.val.length < Usize.max := by scalar_tac
      step with alloc.vec.Vec.push_spec as ⟨cur', hcur'⟩
      step as ⟨k', hk'⟩
      have hkv : k'.val = k.val + 1 := by scalar_tac
      have hlen' : cur'.val.length = k'.val := by simp [hcur', hclen, hkv]
      refine ⟨by omega, hlen', ?_, by omega⟩
      intro j hj hj'
      have h1 : cur'.val[j] = (cur.val ++ [decide (k = kind)])[j]'(by simp [hclen]; omega) := by
        simp only [hcur']
      rw [h1]
      by_cases hjk : j < k.val
      · rw [List.getElem_append_left (by omega)]
        exact hck j hjk (by omega)
      · have hjeq : j = k.val := by omega
        subst hjeq
        rw [List.getElem_append_right (by omega)]
        simp only [hclen, Nat.sub_self, List.getElem_cons_zero]
        by_cases heq : k = kind
        · subst heq; simp
        · have : k.val ≠ kind.val := fun h => heq (by scalar_tac)
          simp [heq, this]
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨by omega, fun j hj hj' => hck j (by omega) hj'⟩
  · exact ⟨hi, hlen, fun j hj _ => hacc j hj⟩

theorem kg_parents_of_loop_spec (n : Usize) (read edges : Slice Bool) (kind : Usize)
    (out : alloc.vec.Vec Bool) (j : Usize)
    (hj : j.val ≤ n.val) (hlen : out.val.length = j.val)
    (hmax : n.val * n.val ≤ Usize.max)
    (hacc : ∀ m (hm : m < j.val),
      out.val[m]'(by omega) = parentEdge n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) kind.val m) :
    vocab.graph.parents_of_loop n read edges kind out j ⦃ res =>
      res.val.length = n.val ∧
      ∀ m (hm : m < n.val) (hm' : m < res.val.length),
        res.val[m] = parentEdge n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) kind.val m ⦄ := by
  unfold vocab.graph.parents_of_loop
  apply loop.spec_decr_nat (fun q : alloc.vec.Vec Bool × Usize => n.val - q.2.val)
    (fun q : alloc.vec.Vec Bool × Usize => q.2.val ≤ n.val ∧ q.1.val.length = q.2.val ∧
      ∀ m (hm : m < q.2.val) (hm' : m < q.1.val.length),
        q.1.val[m] = parentEdge n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) kind.val m)
  · rintro ⟨cur, k⟩ ⟨hk, hclen, hck⟩
    dsimp only at hk hclen hck
    unfold vocab.graph.parents_of_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkn : k.val < n.val := by scalar_tac
      step with kg_parent_edge_spec n read edges kind k hmax as ⟨pe, hpe⟩
      have hpush : cur.val.length < Usize.max := by scalar_tac
      step with alloc.vec.Vec.push_spec as ⟨cur', hcur'⟩
      step as ⟨k', hk'⟩
      have hkv : k'.val = k.val + 1 := by scalar_tac
      have hlen' : cur'.val.length = k'.val := by simp [hcur', hclen, hkv]
      refine ⟨by omega, hlen', ?_, by omega⟩
      intro m hm hm'
      have h1 : cur'.val[m] = (cur.val ++ [pe])[m]'(by simp [hclen]; omega) := by
        simp only [hcur']
      rw [h1]
      by_cases hmk : m < k.val
      · rw [List.getElem_append_left (by omega)]
        exact hck m hmk (by omega)
      · have hmeq : m = k.val := by omega
        subst hmeq
        rw [List.getElem_append_right (by omega)]
        simp [hclen, hpe]
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      exact ⟨by omega, fun m hm hm' => hck m (by omega) hm'⟩
  · exact ⟨hj, hlen, fun m hm _ => hacc m hm⟩

theorem kg_graph_whole_loop_spec (n : Usize) (read reached : Slice Bool) (i : Usize)
    (hi : i.val ≤ n.val)
    (hpre : ∀ j, j < i.val → (!sliceBoolFn reached j || sliceBoolFn read j) = true) :
    vocab.graph.graph_whole_loop n read reached i ⦃ b =>
      b = (List.range n.val).all (fun j => !sliceBoolFn reached j || sliceBoolFn read j) ⦄ := by
  unfold vocab.graph.graph_whole_loop
  apply loop.spec_decr_nat (fun k : Usize => n.val - k.val)
    (fun k : Usize => k.val ≤ n.val ∧
      ∀ j, j < k.val → (!sliceBoolFn reached j || sliceBoolFn read j) = true)
  · intro k ⟨hk, hpk⟩
    unfold vocab.graph.graph_whole_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkn : k.val < n.val := by scalar_tac
      split
      · rename_i hrl
        have hkr : k.val < reached.val.length := by scalar_tac
        step as ⟨rb, hrb⟩
        have hrf : sliceBoolFn reached k.val = rb := by
          unfold sliceBoolFn; rw [dif_pos hkr]; exact hrb.symm
        cases rb with
        | true =>
          simp only [↓reduceIte]
          split
          · rename_i hrd
            have hkd : ¬(k.val < read.val.length) := by scalar_tac
            have hdf : sliceBoolFn read k.val = false := by unfold sliceBoolFn; rw [dif_neg hkd]
            simp only [WP.spec_ok]
            symm
            rw [List.all_eq_false]
            exact ⟨k.val, List.mem_range.mpr hkn, by simp [hrf, hdf]⟩
          · rename_i hrd
            have hkd : k.val < read.val.length := by scalar_tac
            step as ⟨db, hdb⟩
            have hdf : sliceBoolFn read k.val = db := by
              unfold sliceBoolFn; rw [dif_pos hkd]; exact hdb.symm
            cases db with
            | true =>
              simp only [↓reduceIte]
              step as ⟨k', hk'⟩
              have hkv : k'.val = k.val + 1 := by scalar_tac
              refine ⟨by omega, ?_, by omega⟩
              intro j hj
              by_cases hjk : j < k.val
              · exact hpk j hjk
              · have : j = k.val := by omega
                subst this; simp [hdf]
            | false =>
              simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
              symm
              rw [List.all_eq_false]
              exact ⟨k.val, List.mem_range.mpr hkn, by simp [hrf, hdf]⟩
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩
          have hkv : k'.val = k.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, by omega⟩
          intro j hj
          by_cases hjk : j < k.val
          · exact hpk j hjk
          · have : j = k.val := by omega
            subst this; simp [hrf]
      · rename_i hrl
        have hkr : ¬(k.val < reached.val.length) := by scalar_tac
        have hrf : sliceBoolFn reached k.val = false := by unfold sliceBoolFn; rw [dif_neg hkr]
        step as ⟨k', hk'⟩
        have hkv : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        intro j hj
        by_cases hjk : j < k.val
        · exact hpk j hjk
        · have : j = k.val := by omega
          subst this; simp [hrf]
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      symm
      rw [List.all_eq_true]
      intro j hj
      exact hpk j (by have := List.mem_range.mp hj; omega)
  · exact ⟨hi, hpre⟩

theorem kg_graph_whole_spec (n : Usize) (read reached : Slice Bool) (kindsWhole : Bool) :
    vocab.graph.graph_whole n read reached kindsWhole ⦃ b =>
      b = graphWhole n.val (sliceBoolFn read) (sliceBoolFn reached) kindsWhole ⦄ := by
  unfold vocab.graph.graph_whole
  cases kindsWhole with
  | false => simp [WP.spec_ok, graphWhole]
  | true =>
    simp only [↓reduceIte]
    apply WP.spec_mono (kg_graph_whole_loop_spec n read reached 0#usize (by simp) (by intro j hj; simp at hj))
    intro b hb
    simp [graphWhole, hb]

theorem kg_any_listed_loop_spec (n : Usize) (reached listed : Slice Bool) (i : Usize)
    (hi : i.val ≤ n.val)
    (hpre : ∀ j, j < i.val → (sliceBoolFn reached j && sliceBoolFn listed j) = false) :
    vocab.graph.any_listed_loop n reached listed i ⦃ b =>
      b = anyListed n.val (sliceBoolFn reached) (sliceBoolFn listed) ⦄ := by
  unfold vocab.graph.any_listed_loop
  apply loop.spec_decr_nat (fun k : Usize => n.val - k.val)
    (fun k : Usize => k.val ≤ n.val ∧
      ∀ j, j < k.val → (sliceBoolFn reached j && sliceBoolFn listed j) = false)
  · intro k ⟨hk, hpk⟩
    unfold vocab.graph.any_listed_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkn : k.val < n.val := by scalar_tac
      split
      · rename_i hrl
        have hkr : k.val < reached.val.length := by scalar_tac
        step as ⟨rb, hrb⟩
        have hrf : sliceBoolFn reached k.val = rb := by
          unfold sliceBoolFn; rw [dif_pos hkr]; exact hrb.symm
        cases rb with
        | true =>
          simp only [↓reduceIte]
          split
          · rename_i hll
            have hkl : k.val < listed.val.length := by scalar_tac
            step as ⟨lb, hlb⟩
            have hlf : sliceBoolFn listed k.val = lb := by
              unfold sliceBoolFn; rw [dif_pos hkl]; exact hlb.symm
            cases lb with
            | true =>
              simp only [↓reduceIte, WP.spec_ok]
              symm
              unfold anyListed
              rw [List.any_eq_true]
              exact ⟨k.val, List.mem_range.mpr hkn, by simp [hrf, hlf]⟩
            | false =>
              simp only [Bool.false_eq_true, ↓reduceIte]
              step as ⟨k', hk'⟩
              have hkv : k'.val = k.val + 1 := by scalar_tac
              refine ⟨by omega, ?_, by omega⟩
              intro j hj
              by_cases hjk : j < k.val
              · exact hpk j hjk
              · have : j = k.val := by omega
                subst this; simp [hlf]
          · rename_i hll
            have hkl : ¬(k.val < listed.val.length) := by scalar_tac
            have hlf : sliceBoolFn listed k.val = false := by unfold sliceBoolFn; rw [dif_neg hkl]
            step as ⟨k', hk'⟩
            have hkv : k'.val = k.val + 1 := by scalar_tac
            refine ⟨by omega, ?_, by omega⟩
            intro j hj
            by_cases hjk : j < k.val
            · exact hpk j hjk
            · have : j = k.val := by omega
              subst this; simp [hlf]
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩
          have hkv : k'.val = k.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, by omega⟩
          intro j hj
          by_cases hjk : j < k.val
          · exact hpk j hjk
          · have : j = k.val := by omega
            subst this; simp [hrf]
      · rename_i hrl
        have hkr : ¬(k.val < reached.val.length) := by scalar_tac
        have hrf : sliceBoolFn reached k.val = false := by unfold sliceBoolFn; rw [dif_neg hkr]
        step as ⟨k', hk'⟩
        have hkv : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        intro j hj
        by_cases hjk : j < k.val
        · exact hpk j hjk
        · have : j = k.val := by omega
          subst this; simp [hrf]
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      symm
      unfold anyListed
      rw [Bool.eq_false_iff]
      intro hany
      rw [List.any_eq_true] at hany
      obtain ⟨j, hj, hjb⟩ := hany
      have := hpk j (by have := List.mem_range.mp hj; omega)
      simp [this] at hjb
  · exact ⟨hi, hpre⟩

/-- `vocab.graph.is_a_graph` conforms to `Calculus.KindGraph.isAGraph` (`is_is_reach`, #1814). -/
theorem kg_is_a_graph_spec (n : Usize) (read edges listed : Slice Bool)
    (kind : Usize) (kindsWhole : Bool) (hmax : n.val * n.val ≤ Usize.max) :
    vocab.graph.is_a_graph n read edges listed kind kindsWhole ⦃ f =>
      factTri f = Calculus.KindGraph.isAGraph n.val (sliceBoolFn read) (sliceEdgeFn n.val edges)
        (sliceBoolFn listed) kind.val kindsWhole ⦄ := by
  unfold vocab.graph.is_a_graph
  split
  · rename_i hge
    have hge' : kind.val ≥ n.val := by scalar_tac
    dsimp only
    split
    · rename_i hlt
      have hkl : kind.val < listed.val.length := by scalar_tac
      step as ⟨hit, hhit⟩
      have hlf : sliceBoolFn listed kind.val = hit := by
        unfold sliceBoolFn; rw [dif_pos hkl]; exact hhit.symm
      step with Core.Account.search_spec as ⟨f, hf⟩
      rw [hf, searchF_tri]
      simp [isAGraph, hge', hlf]
    · rename_i hlt
      have hkl : ¬(kind.val < listed.val.length) := by scalar_tac
      have hlf : sliceBoolFn listed kind.val = false := by unfold sliceBoolFn; rw [dif_neg hkl]
      step with Core.Account.search_spec as ⟨f, hf⟩
      rw [hf, searchF_tri]
      simp [isAGraph, hge', hlf]
  · rename_i hge
    have hlt' : ¬(kind.val ≥ n.val) := by scalar_tac
    have hkn : kind.val < n.val := Nat.lt_of_not_le hlt'
    step with kg_singleton_loop_spec n kind (alloc.vec.Vec.new Bool) 0#usize
      (by simp) (by simp [alloc.vec.Vec.new]) (by intro j hj; simp at hj) as ⟨init, hilen, hie⟩
    have hinitHi : ∀ j, n.val ≤ j → decide (j = kind.val) = false := by
      intro j hj; simp only [decide_eq_false_iff_not]; omega
    step with kg_reach_from_loop_spec n read edges (fun j => decide (j = kind.val)) hinitHi
      init 0#usize (by simp) hmax hilen
      (by intro j hj; simpa [reachRounds] using hie j hj (by omega))
      as ⟨reached, hrlen, hrf⟩
    step with kg_any_listed_loop_spec n (alloc.vec.Vec.deref reached) listed 0#usize
      (by simp) (by intro j hj; simp at hj) as ⟨found, hfound⟩
    step with kg_graph_whole_spec n read (alloc.vec.Vec.deref reached) kindsWhole as ⟨w, hw⟩
    step with Core.Account.search_spec as ⟨f, hf⟩
    rw [hf, searchF_tri, hfound, hw, hrf]
    simp [isAGraph, hlt']

theorem kg_kind_has_cycle_spec (n : Usize) (read edges : Slice Bool) (k : Usize)
    (hmax : n.val * n.val ≤ Usize.max) :
    vocab.graph.kind_has_cycle n read edges k ⦃ b =>
      b = kindHasCycle n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) k.val ⦄ := by
  unfold vocab.graph.kind_has_cycle
  split
  · rename_i hge
    have hge' : k.val ≥ n.val := by scalar_tac
    simp [WP.spec_ok, kindHasCycle, hge']
  · rename_i hge
    have hlt' : ¬(k.val ≥ n.val) := by scalar_tac
    have hkn : k.val < n.val := Nat.lt_of_not_le hlt'
    step with kg_parents_of_loop_spec n read edges k (alloc.vec.Vec.new Bool) 0#usize
      (by simp) (by simp [alloc.vec.Vec.new]) hmax (by intro m hm; simp at hm)
      as ⟨init, hilen, hie⟩
    have hinitHi : ∀ j, n.val ≤ j →
        parentEdge n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) k.val j = false := by
      intro j hj; unfold parentEdge
      have : ¬(j < n.val) := by omega
      simp [this]
    step with kg_reach_from_loop_spec n read edges
      (fun j => parentEdge n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) k.val j) hinitHi
      init 0#usize (by simp) hmax hilen
      (by intro j hj; simpa [reachRounds] using hie j hj (by omega))
      as ⟨reached, hrlen, hrf⟩
    have hkl : k < reached.len := by
      change k.val < reached.val.length; omega
    simp only [hkl, ↓reduceIte]
    step as ⟨b, hb⟩
    have hbk : sliceBoolFn (alloc.vec.Vec.deref reached) k.val = b := by
      have hd : (alloc.vec.Vec.deref reached).val = reached.val := by simp [alloc.vec.Vec.deref]
      unfold sliceBoolFn
      have hkl' : k.val < (alloc.vec.Vec.deref reached).val.length := by rw [hd]; omega
      rw [dif_pos hkl']
      have : (alloc.vec.Vec.deref reached).val[k.val]'hkl' = reached.val[k.val]'(by omega) := by
        simp [alloc.vec.Vec.deref]
      rw [this, ← hb]
    rw [← hbk, hrf]
    simp [kindHasCycle, hlt']

theorem kg_kinds_acyclic_loop_spec (n : Usize) (read edges : Slice Bool) (k : Usize)
    (hk : k.val ≤ n.val) (hmax : n.val * n.val ≤ Usize.max)
    (hpre : ∀ j, j < k.val → kindHasCycle n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) j = false) :
    vocab.graph.kinds_acyclic_loop n read edges k ⦃ b =>
      b = kindsAcyclic n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) ⦄ := by
  unfold vocab.graph.kinds_acyclic_loop
  apply loop.spec_decr_nat (fun cur : Usize => n.val - cur.val)
    (fun cur : Usize => cur.val ≤ n.val ∧
      ∀ j, j < cur.val → kindHasCycle n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) j = false)
  · intro cur ⟨hcur, hpc⟩
    unfold vocab.graph.kinds_acyclic_loop.body
    split
    · rename_i hlt
      have hcn : cur.val < n.val := by scalar_tac
      step with kg_kind_has_cycle_spec n read edges cur hmax as ⟨b, hb⟩
      cases b with
      | true =>
        simp only [↓reduceIte, WP.spec_ok]
        symm
        unfold kindsAcyclic
        rw [List.all_eq_false]
        exact ⟨cur.val, List.mem_range.mpr hcn, by simp [← hb]⟩
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨cur', hcur'⟩
        have hcv : cur'.val = cur.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        intro j hj
        by_cases hjc : j < cur.val
        · exact hpc j hjc
        · have : j = cur.val := by omega
          subst this; exact hb.symm
    · rename_i hge
      have hcn : cur.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      symm
      unfold kindsAcyclic
      rw [List.all_eq_true]
      intro j hj
      have := hpc j (by have := List.mem_range.mp hj; omega)
      simp [this]
  · exact ⟨hk, hpre⟩

/-- `vocab.graph.kinds_acyclic` conforms to `Calculus.KindGraph.kindsAcyclic` (`kinds_acyclic`, #1814). -/
theorem kg_kinds_acyclic_spec (n : Usize) (read edges : Slice Bool)
    (hmax : n.val * n.val ≤ Usize.max) :
    vocab.graph.kinds_acyclic n read edges ⦃ b =>
      b = Calculus.KindGraph.kindsAcyclic n.val (sliceBoolFn read) (sliceEdgeFn n.val edges) ⦄ :=
  kg_kinds_acyclic_loop_spec n read edges 0#usize (by simp) hmax (by intro j hj; simp at hj)

theorem kg_lo_narrows_spec (sub sup : Option I64) :
    vocab.graph.lo_narrows sub sup ⦃ b =>
      b = loNarrows (sub.map fun x => x.val) (sup.map fun x => x.val) ⦄ := by
  unfold vocab.graph.lo_narrows
  cases sup with
  | none => simp [WP.spec_ok, loNarrows]
  | some b =>
    cases sub with
    | none => simp [WP.spec_ok, loNarrows]
    | some a =>
      simp only [WP.spec_ok, Option.map_some, loNarrows]
      rfl

theorem kg_hi_narrows_spec (sub sup : Option I64) :
    vocab.graph.hi_narrows sub sup ⦃ b =>
      b = hiNarrows (sub.map fun x => x.val) (sup.map fun x => x.val) ⦄ := by
  unfold vocab.graph.hi_narrows
  cases sup with
  | none => simp [WP.spec_ok, hiNarrows]
  | some b =>
    cases sub with
    | none => simp [WP.spec_ok, hiNarrows]
    | some a =>
      simp only [WP.spec_ok, Option.map_some, hiNarrows]
      rfl

/-- `vocab.graph.shape_narrows` conforms to `Calculus.KindGraph.shapeNarrows` (#1814, #1763). -/
theorem kg_shape_narrows_spec (sub sup : vocab.Shape) (wordsSub : Bool) :
    vocab.graph.shape_narrows sub sup wordsSub ⦃ b =>
      b = Calculus.KindGraph.shapeNarrows (graphShapeOf sub) (graphShapeOf sup) wordsSub ⦄ := by
  unfold vocab.graph.shape_narrows
  cases sub <;> cases sup <;> simp [WP.spec_ok, shapeNarrows, graphShapeOf]
  rename_i lo1 hi1 lo2 hi2
  step with kg_lo_narrows_spec lo1 lo2 as ⟨blo, hblo⟩
  cases blo with
  | false => simp [WP.spec_ok, ← hblo]
  | true =>
    simp only [↓reduceIte]
    step with kg_hi_narrows_spec hi1 hi2 as ⟨bhi, hbhi⟩
    simp [← hblo, hbhi]

theorem kg_narrows_all_loop_spec (n : Usize) (matrix : Slice Bool) (cand j : Usize)
    (hcand : cand.val < n.val) (hj : j.val ≤ n.val) (hmax : n.val * n.val ≤ Usize.max)
    (hpre : ∀ k, k < j.val → sliceEdgeFn n.val matrix cand.val k = true) :
    vocab.graph.narrows_all_loop n matrix cand j ⦃ b =>
      b = narrowsAll n.val (sliceEdgeFn n.val matrix) cand.val ⦄ := by
  unfold vocab.graph.narrows_all_loop
  apply loop.spec_decr_nat (fun k : Usize => n.val - k.val)
    (fun k : Usize => k.val ≤ n.val ∧ ∀ m, m < k.val → sliceEdgeFn n.val matrix cand.val m = true)
  · intro k ⟨hk, hpk⟩
    unfold vocab.graph.narrows_all_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkn : k.val < n.val := by scalar_tac
      have hmul_le : cand.val * n.val ≤ Usize.max :=
        Nat.le_trans (Nat.mul_le_mul_right n.val (Nat.le_of_lt hcand)) hmax
      step with kg_idx_mul_spec cand n hmul_le as ⟨p, hp⟩
      have hadd_le : p.val + k.val ≤ Usize.max := by
        have : cand.val * n.val + n.val ≤ n.val * n.val := by
          rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right n.val hcand
        omega
      have hsat : (core.num.Usize.saturating_add p k).val = cand.val * n.val + k.val := by
        rw [usize_sat_add_val p k hadd_le, hp]
      simp only [lift, bind_ok]
      split
      · rename_i hge
        have hge' : matrix.val.length ≤ (core.num.Usize.saturating_add p k).val := by
          change (Slice.len matrix).val ≤ (core.num.Usize.saturating_add p k).val at hge
          simpa [Slice.len] using hge
        have hel : ¬(cand.val * n.val + k.val < matrix.val.length) := by omega
        simp only [WP.spec_ok]
        symm
        unfold narrowsAll
        rw [List.all_eq_false]
        exact ⟨k.val, List.mem_range.mpr hkn, by unfold sliceEdgeFn; rw [dif_neg hel]; decide⟩
      · rename_i hge
        have hge' : (core.num.Usize.saturating_add p k).val < matrix.val.length := by
          have : ¬((Slice.len matrix).val ≤ (core.num.Usize.saturating_add p k).val) := hge
          have hl : (Slice.len matrix).val = matrix.val.length := by simp [Slice.len]
          omega
        have hel : cand.val * n.val + k.val < matrix.val.length := by omega
        step as ⟨b, hb⟩
        have hbf : sliceEdgeFn n.val matrix cand.val k.val = b := by
          unfold sliceEdgeFn; rw [dif_pos hel]
          exact (kg_getElem_eq hsat.symm (by omega)).trans hb.symm
        cases b with
        | true =>
          simp only [↓reduceIte]
          step as ⟨k', hk'⟩
          have hkv : k'.val = k.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, by omega⟩
          intro m hm
          by_cases hmk : m < k.val
          · exact hpk m hmk
          · have : m = k.val := by omega
            subst this; exact hbf
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
          symm
          unfold narrowsAll
          rw [List.all_eq_false]
          exact ⟨k.val, List.mem_range.mpr hkn, by simp [hbf]⟩
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      symm
      unfold narrowsAll
      rw [List.all_eq_true]
      intro m hm
      exact hpk m (by have := List.mem_range.mp hm; omega)
  · exact ⟨hj, hpre⟩

theorem kg_field_meet_loop_spec (n : Usize) (matrix : Slice Bool) (i : Usize)
    (hi : i.val ≤ n.val) (hmax : n.val * n.val ≤ Usize.max)
    (hpre : ∀ k, k < i.val → narrowsAll n.val (sliceEdgeFn n.val matrix) k = false) :
    vocab.graph.field_meet_loop n matrix i ⦃ res =>
      res.map (fun x => x.val) = fieldMeet n.val (sliceEdgeFn n.val matrix) ⦄ := by
  unfold vocab.graph.field_meet_loop
  apply loop.spec_decr_nat (fun k : Usize => n.val - k.val)
    (fun k : Usize => k.val ≤ n.val ∧
      ∀ m, m < k.val → narrowsAll n.val (sliceEdgeFn n.val matrix) m = false)
  · intro k ⟨hk, hpk⟩
    unfold vocab.graph.field_meet_loop.body
    split
    · rename_i hlt
      have hkn : k.val < n.val := by scalar_tac
      step with kg_narrows_all_loop_spec n matrix k 0#usize hkn (by simp) hmax
        (by intro m hm; simp at hm) as ⟨b, hb⟩
      cases b with
      | true =>
        simp only [↓reduceIte, WP.spec_ok, Option.map_some]
        symm
        unfold fieldMeet
        have hsplit : List.range n.val = List.range k.val ++ k.val :: (List.range (n.val - k.val - 1)).map (· + (k.val + 1)) := by
          have hn1 : n.val = (k.val + 1) + (n.val - k.val - 1) := by omega
          conv_lhs => rw [hn1, List.range_add, List.range_succ]
          simp [List.append_assoc, Nat.add_comm]
        rw [hsplit, List.find?_append]
        have hnone : (List.range k.val).find? (fun j => narrowsAll n.val (sliceEdgeFn n.val matrix) j) = none := by
          rw [List.find?_eq_none]
          intro j hj
          have := hpk j (List.mem_range.mp hj)
          simp [this]
        rw [hnone]
        simp [← hb]
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩
        have hkv : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        intro m hm
        by_cases hmk : m < k.val
        · exact hpk m hmk
        · have : m = k.val := by omega
          subst this; exact hb.symm
    · rename_i hge
      have hkn : k.val = n.val := by scalar_tac
      simp only [WP.spec_ok, Option.map_none]
      symm
      unfold fieldMeet
      rw [List.find?_eq_none]
      intro j hj
      have := hpk j (by have := List.mem_range.mp hj; omega)
      simp [this]
  · exact ⟨hi, hpre⟩

/-- `vocab.graph.field_meet` conforms to `Calculus.KindGraph.fieldMeet` (`field_meet`, #1814). -/
theorem kg_field_meet_spec (n : Usize) (matrix : Slice Bool)
    (hmax : n.val * n.val ≤ Usize.max) :
    vocab.graph.field_meet n matrix ⦃ res =>
      res.map (fun x => x.val) = Calculus.KindGraph.fieldMeet n.val (sliceEdgeFn n.val matrix) ⦄ :=
  kg_field_meet_loop_spec n matrix 0#usize (by simp) hmax (by intro k hk; simp at hk)

private theorem kg_one_lifecycle_loop_eq (lives : Slice (Option U32)) (has : Bool) (prev : U32)
    (i : Usize) (hi : i.val ≤ lives.val.length)
    (target : Calculus.KindGraph.LifeCheck)
    (ht : oneLifecycleLoop (if has then some prev.val else none)
          ((lives.val.drop i.val).map fun o => o.map fun x => x.val) = target) :
    vocab.graph.one_lifecycle_loop lives has prev i ⦃ r => lifeCheckOf r = target ⦄ := by
  unfold vocab.graph.one_lifecycle_loop
  apply loop.spec_decr_nat (fun q : Bool × U32 × Usize => lives.val.length - q.2.2.val)
    (fun q : Bool × U32 × Usize => q.2.2.val ≤ lives.val.length ∧
      oneLifecycleLoop (if q.1 then some q.2.1.val else none)
        ((lives.val.drop q.2.2.val).map fun o => o.map fun x => x.val) = target)
  · rintro ⟨h, p, k⟩ ⟨hk, hkt⟩
    dsimp only at hk hkt
    unfold vocab.graph.one_lifecycle_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < lives.val.length := by scalar_tac
      step as ⟨cur, hcur⟩
      have hdrop : lives.val.drop k.val = cur :: lives.val.drop (k.val + 1) := by
        rw [List.drop_eq_getElem_cons hkl, hcur]
      rw [hdrop, List.map_cons] at hkt
      cases cur with
      | none =>
        step as ⟨k', hk'⟩
        have hkv : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        rw [hkv]; simpa [oneLifecycleLoop] using hkt
      | some id =>
        cases h with
        | true =>
          simp only [↓reduceIte, Option.map_some, oneLifecycleLoop] at hkt ⊢
          split
          · rename_i hne
            have hne' : p.val ≠ id.val := by
              have : p ≠ id := bne_iff_ne.mp hne
              intro heq; exact this (by scalar_tac)
            simp only [hne', ↓reduceIte] at hkt
            split
            · rename_i hplt
              have hplt' : p.val < id.val := by scalar_tac
              simp only [hplt', ↓reduceIte] at hkt
              simp [WP.spec_ok, lifeCheckOf, ← hkt]
            · rename_i hpge
              have hpge' : ¬(p.val < id.val) := by scalar_tac
              simp only [hpge', ↓reduceIte] at hkt
              simp [WP.spec_ok, lifeCheckOf, ← hkt]
          · rename_i heq
            have hpeq : p = id := by
              by_cases hpe : p = id
              · exact hpe
              · exact absurd (bne_iff_ne.mpr hpe) heq
            have heq' : p.val = id.val := congrArg (fun x : U32 => x.val) hpeq
            simp only [heq', ↓reduceIte] at hkt
            step as ⟨k', hk'⟩
            have hkv : k'.val = k.val + 1 := by scalar_tac
            refine ⟨by omega, ?_, by omega⟩
            rw [hkv, heq']; simpa using hkt
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, Option.map_some, oneLifecycleLoop] at hkt ⊢
          step as ⟨k', hk'⟩
          have hkv : k'.val = k.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, by omega⟩
          rw [hkv]; simpa using hkt
    · rename_i hge
      have hkl : lives.val.length ≤ k.val := by scalar_tac
      have hdrop : lives.val.drop k.val = [] := List.drop_eq_nil_of_le hkl
      rw [hdrop, List.map_nil] at hkt
      cases h <;> simp only [↓reduceIte, Bool.false_eq_true, oneLifecycleLoop] at hkt <;>
        simp [WP.spec_ok, lifeCheckOf, hkt]
  · exact ⟨hi, ht⟩

/-- `vocab.graph.one_lifecycle` conforms to `Calculus.KindGraph.oneLifecycle` (`one_lifecycle`, #1814). -/
theorem kg_one_lifecycle_spec (lives : Slice (Option U32)) :
    vocab.graph.one_lifecycle lives ⦃ r =>
      lifeCheckOf r = Calculus.KindGraph.oneLifecycle (lives.val.map fun o => o.map fun x => x.val) ⦄ := by
  have ht : oneLifecycleLoop (if false then some (0#u32).val else none)
      ((lives.val.drop (0#usize).val).map fun o => o.map fun x => x.val) =
      oneLifecycle (lives.val.map fun o => o.map fun x => x.val) := by
    have h0 : (0#usize).val = 0 := rfl
    rw [h0, List.drop_zero]
    simp only [Bool.false_eq_true, ↓reduceIte, oneLifecycle]
  exact kg_one_lifecycle_loop_eq lives false 0#u32 0#usize (by simp) _ ht

/-- `vocab.graph.extension_valid` conforms to `Calculus.KindGraph.extensionValid` (`extension_only_narrows`, #1763). -/
theorem kg_extension_valid_spec (keepsBase allNarrow changesLife : Bool) :
    vocab.graph.extension_valid keepsBase allNarrow changesLife ⦃ b =>
      b = Calculus.KindGraph.extensionValid keepsBase allNarrow changesLife ⦄ := by
  unfold vocab.graph.extension_valid
  cases keepsBase <;> cases allNarrow <;> cases changesLife <;>
    simp [WP.spec_ok, extensionValid]

/-- `vocab.graph.abstract_fit` conforms to `Calculus.KindGraph.abstractFit` (#1756). -/
theorem kg_abstract_fit_spec (isAbstract isOwnKind whole : Bool) :
    vocab.graph.abstract_fit isAbstract isOwnKind whole ⦃ f =>
      fitOf f = Calculus.KindGraph.abstractFit isAbstract isOwnKind whole ⦄ := by
  unfold vocab.graph.abstract_fit
  cases isAbstract <;> cases isOwnKind <;> cases whole <;>
    simp [WP.spec_ok, fitOf, abstractFit]

/-- `instance.ends_to` feeds `Calculus.search` / `Calculus.counted` with incoming ends (`#1756`). -/
theorem ends_to_implements (links : Slice instance.Link) (maybe : Slice Usize)
    (s rel : Usize) (t : instance.Told) :
    instance.ends_to links maybe s rel t ⦃ r =>
      (r.ends.val, r.whole) = Core.Instance.endsFTo links.val maybe.val s rel t ∧
      factTri (Core.Account.searchF r.whole (!r.ends.val.isEmpty)) =
        Calculus.search r.whole (!r.ends.val.isEmpty) ⦄ := by
  apply WP.spec_mono (Core.Instance.ends_to_spec links maybe s rel t)
  intro r hr
  exact ⟨hr, searchF_tri r.whole (!r.ends.val.isEmpty)⟩

/-- `instance.interpret_to` computes `Calculus.counted` on incoming ends (`each_to_is_counted`, #1756). -/
theorem interpret_to_implements (links : Slice instance.Link) (maybe : Slice Usize)
    (s rel : Usize) (ask : Option vocab.Ask) (t : instance.Told) :
    instance.interpret_to links maybe s rel ask t ⦃ r =>
      (r.ends.ends.val, r.ends.whole) = Core.Instance.endsFTo links.val maybe.val s rel t ∧
      factTri r.out = Calculus.search r.ends.whole (!r.ends.ends.val.isEmpty) ∧
      ∀ k, ask = some k →
        fitOf r.count = Calculus.placed .yes
          (Calculus.counted (askOf k) r.ends.whole (r.ends.ends.val.map (·.val))) ⦄ := by
  apply WP.spec_mono (Core.Instance.interpret_to_spec links maybe s rel ask t)
  rintro r ⟨he, ho, _, hsome⟩
  refine ⟨he, by rw [ho, searchF_tri], ?_⟩
  intro k hk
  have hiff : Calculus.differ (r.ends.ends.val.map (·.val)) = true ↔
      ∃ x ∈ r.ends.ends.val, ∃ y ∈ r.ends.ends.val, x ≠ y := by
    rw [Calculus.differ_iff]
    constructor
    · rintro ⟨a, ha, b, hb, hab⟩
      obtain ⟨x, hx, rfl⟩ := List.mem_map.mp ha
      obtain ⟨y, hy, rfl⟩ := List.mem_map.mp hb
      exact ⟨x, hx, y, hy, fun h => hab (by rw [h])⟩
    · rintro ⟨x, hx, y, hy, hxy⟩
      exact ⟨x.val, List.mem_map_of_mem hx, y.val, List.mem_map_of_mem hy,
        fun h => hxy (UScalar.eq_of_val_eq h)⟩
  rw [hsome k hk _ hiff]
  have hempty : (r.ends.ends.val.map (·.val)).isEmpty = r.ends.ends.val.isEmpty := by simp
  cases k <;> cases r.ends.whole <;> cases hd : Calculus.differ (r.ends.ends.val.map (·.val)) <;>
    cases hn : r.ends.ends.val.isEmpty <;>
    simp [Core.Vocab.placedOf, Core.Vocab.countedOf, Core.Account.searchF, Core.Vocab.notF,
      Core.Vocab.bothF, Calculus.placed, Calculus.counted, Calculus.atLeastOne, Calculus.atMostOne,
      Calculus.search, fitOf, Calculus.Tri.and, askOf, hempty, hn, hd]

end Writfold.Core.Conform
