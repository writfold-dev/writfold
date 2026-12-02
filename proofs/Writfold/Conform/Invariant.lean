import Writfold.Invariant
import Writfold.Conform.Life
import Calculus.Invariant

/-!
# Lifecycle invariants: the kernels linked (#297)

`no_path_implements`: `invariant::no_path` is `Calculus.Invariant.noPath`
over the lifecycle whose written changes are the listed pairs, so "holds"
is "no `Along` path" (`noPath_iff`). `passes_via_implements`: `passes_via`
is `Calculus.Invariant.passesVia`, so "holds" is "every path visits the
state" (`passesVia_iff`). `can_finish_implements`: `can_finish` is
`Calculus.Invariant.canFinish`, so "holds" is "a final state is reached"
(`canFinish_iff`). Each is derived from the spec theorems of
`Writfold/Invariant.lean`: the rounds of the kernel are the rounds of the
calculus (`reach_spec`).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

open Core.Invariant (atB Hit Grows)
open Calculus.Invariant (iter grow seed)

/-- The listed changes, as pairs of numbers. -/
def pairsOf (f t : List Usize) : List (Nat × Nat) := (f.map (·.val)).zip (t.map (·.val))

/-- The states a kernel round reaches are the calculus's round. -/
theorem hit_iff (f t : Slice Usize) (seen : Slice Bool) (k : Nat) :
    (∃ j, Hit f t seen k j) ↔
      ∃ p ∈ pairsOf f.val t.val, p.2 = k ∧ atB seen.val p.1 = true := by
  constructor
  · rintro ⟨j, a, b, ha, hb, hbk, hat⟩
    refine ⟨(a.val, b.val), ?_, hbk, hat⟩
    rw [List.mem_iff_getElem?]
    refine ⟨j, ?_⟩
    simp [pairsOf, List.getElem?_zip_eq_some, List.getElem?_map, ha, hb]
  · rintro ⟨⟨a, b⟩, hp, hbk, hat⟩
    rw [List.mem_iff_getElem?] at hp
    obtain ⟨j, hj⟩ := hp
    simp only [pairsOf, List.getElem?_zip_eq_some, List.getElem?_map, Option.map_eq_some_iff] at hj
    obtain ⟨⟨a', ha', rfl⟩, ⟨b', hb', rfl⟩⟩ := hj
    exact ⟨j, a', b', ha', hb', hbk, hat⟩

theorem grow_iff (f t : Slice Usize) (seen : Slice Bool) (blocked : Usize) (k : Nat) :
    grow (pairsOf f.val t.val) (fun s => decide (s ≠ blocked.val)) (atB seen.val) k = true ↔
      Grows f t seen blocked k := by
  unfold Grows
  simp only [grow, Bool.and_eq_true, decide_eq_true_eq, Bool.or_eq_true, List.any_eq_true]
  rw [hit_iff f t seen k]

/-- A state reached is below any bound its start and its changes' ends are. -/
theorem iter_lt (es : List (Nat × Nat)) (ok : Nat → Bool) (x n : Nat) (hx : x < n)
    (hto : ∀ p ∈ es, p.2 < n) (k t : Nat) (h : iter es ok x k t = true) : t < n := by
  induction k generalizing t with
  | zero => simp [iter, seed] at h; omega
  | succ k ih =>
    simp only [iter, grow, Bool.and_eq_true, Bool.or_eq_true, List.any_eq_true,
      decide_eq_true_eq] at h
    obtain ⟨_, h | ⟨e, he, hed, _⟩⟩ := h
    · exact ih t h
    · rw [← hed]; exact hto e he

theorem reach_loop_spec (f t : Slice Usize) (n blocked : Usize) (x : Nat)
    (hx : x < n.val) (hto : ∀ p ∈ pairsOf f.val t.val, p.2 < n.val)
    (seen : alloc.vec.Vec Bool) (round : Usize) (hr : round.val ≤ n.val)
    (hlen : seen.val.length = n.val)
    (hs : ∀ k, atB seen.val k =
      iter (pairsOf f.val t.val) (fun s => decide (s ≠ blocked.val)) x round.val k) :
    invariant.reach_loop f t n blocked seen round ⦃ r =>
      r.val.length = n.val ∧ ∀ k, atB r.val k =
        iter (pairsOf f.val t.val) (fun s => decide (s ≠ blocked.val)) x n.val k ⦄ := by
  unfold invariant.reach_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec Bool × Usize => n.val - p.2.val)
    (fun p : alloc.vec.Vec Bool × Usize => p.2.val ≤ n.val ∧ p.1.val.length = n.val ∧
      ∀ k, atB p.1.val k =
        iter (pairsOf f.val t.val) (fun s => decide (s ≠ blocked.val)) x p.2.val k)
  · rintro ⟨seen, round⟩ ⟨hr, hlen, hs⟩
    unfold invariant.reach_loop.body
    dsimp only at hr hlen hs ⊢
    split
    · rename_i hlt
      have hf : atB seen.val =
          iter (pairsOf f.val t.val) (fun s => decide (s ≠ blocked.val)) x round.val :=
        funext hs
      have hsv : (alloc.vec.Vec.deref seen).val = seen.val := by simp [alloc.vec.Vec.deref, Slice.from_val]
      apply WP.spec_bind (Core.Invariant.grow_spec f t (alloc.vec.Vec.deref seen) blocked)
      rintro seen1 ⟨hl1, hg1⟩
      apply WP.spec_bind (Usize.add_spec (by scalar_tac))
      intro r1 hr1
      simp only [WP.spec_ok]
      have hr1v : r1.val = round.val + 1 := by scalar_tac
      refine ⟨⟨by scalar_tac, by rw [hl1]; simpa [hsv] using hlen, ?_⟩, by scalar_tac⟩
      intro k
      rw [hr1v, Bool.eq_iff_iff]
      have hnext : iter (pairsOf f.val t.val) (fun s => decide (s ≠ blocked.val)) x
          (round.val + 1) k = grow (pairsOf f.val t.val) (fun s => decide (s ≠ blocked.val))
            (atB (alloc.vec.Vec.deref seen).val) k := by
        rw [hsv, hf]; rfl
      rw [hnext, grow_iff f t (alloc.vec.Vec.deref seen) blocked k, hg1 k]
      constructor
      · rintro ⟨_, hg⟩; exact hg
      · intro hg
        refine ⟨?_, hg⟩
        have : iter (pairsOf f.val t.val) (fun s => decide (s ≠ blocked.val)) x (round.val + 1) k
            = true := by rw [hnext]; exact (grow_iff f t (alloc.vec.Vec.deref seen) blocked k).mpr hg
        have := iter_lt _ _ x n.val hx hto _ _ this
        have hdl : (alloc.vec.Vec.deref seen).val.length = n.val := by rw [hsv]; exact hlen
        omega
    · rename_i hge
      simp only [WP.spec_ok]
      have : round.val = n.val := by scalar_tac
      exact ⟨hlen, fun k => by rw [hs k, this]⟩
  · exact ⟨hr, hlen, hs⟩

theorem reach_spec (f t : Slice Usize) (n x blocked : Usize) (hx : x.val < n.val)
    (hto : ∀ p ∈ pairsOf f.val t.val, p.2 < n.val) :
    invariant.reach f t n x blocked ⦃ r =>
      r.val.length = n.val ∧ ∀ k, atB r.val k =
        iter (pairsOf f.val t.val) (fun s => decide (s ≠ blocked.val)) x.val n.val k ⦄ := by
  unfold invariant.reach
  step with Core.Invariant.seed_spec as ⟨ s0, hl0, hs0 ⟩
  apply reach_loop_spec f t n blocked x.val hx hto s0 0#usize (by simp) hl0
  intro k
  have h0 : (0#usize).val = 0 := by rfl
  rw [Bool.eq_iff_iff, hs0 k, h0]
  simp only [iter, seed, Bool.and_eq_true, decide_eq_true_eq]
  constructor
  · rintro ⟨_, h1, h2⟩; exact ⟨h1, h2⟩
  · rintro ⟨h1, h2⟩; exact ⟨by omega, h1, h2⟩

/-! ## The lifecycle of the listed changes -/

/-- Rounds over the same changes, however they are listed, are the same. -/
theorem iter_congr_es {es es' : List (Nat × Nat)} (h : ∀ p, p ∈ es ↔ p ∈ es')
    (ok : Nat → Bool) (x : Nat) : ∀ k t, iter es ok x k t = iter es' ok x k t := by
  intro k
  induction k with
  | zero => intro t; rfl
  | succ k ih =>
    have hk : iter es ok x k = iter es' ok x k := funext ih
    intro t
    simp only [iter, grow, hk]
    congr 2
    rw [Bool.eq_iff_iff]
    simp only [List.any_eq_true]
    constructor
    · rintro ⟨e, he, hh⟩; exact ⟨e, (h e).mp he, hh⟩
    · rintro ⟨e, he, hh⟩; exact ⟨e, (h e).mpr he, hh⟩

/-- Where two rules agree on every state below the bound, rounds that stay
below it are the same. -/
theorem iter_congr_ok (es : List (Nat × Nat)) (ok ok' : Nat → Bool) (x n : Nat) (hx : x < n)
    (hto : ∀ p ∈ es, p.2 < n) (h : ∀ t, t < n → ok t = ok' t) :
    ∀ k t, iter es ok x k t = iter es ok' x k t := by
  intro k
  induction k with
  | zero =>
    intro t
    by_cases htx : t = x
    · subst htx; simp [iter, seed, h t hx]
    · simp [iter, seed, htx]
  | succ k ih =>
    have hk : iter es ok x k = iter es ok' x k := funext ih
    intro t
    by_cases ht : t < n
    · simp only [iter, grow, hk, h t ht]
    · have a : iter es ok x (k + 1) t = false := by
        cases hb : iter es ok x (k + 1) t
        · rfl
        · exact absurd (iter_lt es ok x n hx hto _ _ hb) ht
      have b : iter es ok' x (k + 1) t = false := by
        cases hb : iter es ok' x (k + 1) t
        · rfl
        · exact absurd (iter_lt es ok' x n hx hto _ _ hb) ht
      rw [a, b]

/-- The lifecycle whose written changes are the listed pairs, nothing
leaving a state `fin` calls final. -/
def lifeOf (es : List (Nat × Nat)) (fin : Nat → Bool) : Calculus.Life Nat where
  way s t := if fin s = true then .none else if (s, t) ∈ es then .clean else .none
  final := fin
  final_absorbs := by intro s t h; simp [h]

/-- The calculus's edges of that lifecycle are the listed pairs, when each
is between two states and none leaves a final one. -/
theorem edges_lifeOf (es : List (Nat × Nat)) (fin : Nat → Bool) (n : Nat)
    (hes : ∀ p ∈ es, p.1 < n ∧ p.2 < n) (hfin : ∀ p ∈ es, fin p.1 = false) (p : Nat × Nat) :
    p ∈ Calculus.Invariant.edges (lifeOf es fin) (List.range n) ↔ p ∈ es := by
  obtain ⟨s, t⟩ := p
  rw [Calculus.Invariant.mem_edges]
  constructor
  · rintro ⟨_, _, hw⟩
    by_cases hf : fin s = true
    · simp [lifeOf, hf] at hw
    · by_cases hm : (s, t) ∈ es
      · exact hm
      · simp [lifeOf, hf, hm] at hw
  · intro hm
    have h1 := hes _ hm
    have h2 := hfin _ hm
    refine ⟨List.mem_range.mpr h1.1, List.mem_range.mpr h1.2, ?_⟩
    simp [lifeOf, h2, hm]

/-- A search over the listed changes is the calculus's search of their
lifecycle, whichever state it is not to visit. -/
theorem reach_is_reaches (es : List (Nat × Nat)) (fin : Nat → Bool) (n : Nat)
    (hes : ∀ p ∈ es, p.1 < n ∧ p.2 < n) (hfin : ∀ p ∈ es, fin p.1 = false) (ok : Nat → Bool)
    (x b : Nat) :
    iter es ok x n b = Calculus.Invariant.reaches
      (Calculus.Invariant.edges (lifeOf es fin) (List.range n)) (List.range n) ok x b := by
  unfold Calculus.Invariant.reaches
  rw [List.length_range]
  exact iter_congr_es (fun p => (edges_lifeOf es fin n hes hfin p).symm) ok x n b

theorem no_path_implements (f t : Slice Usize) (n a b : Usize) (ha : a.val < n.val)
    (hes : ∀ p ∈ pairsOf f.val t.val, p.1 < n.val ∧ p.2 < n.val) :
    invariant.no_path f t n a b ⦃ r =>
      r = Calculus.Invariant.noPath (lifeOf (pairsOf f.val t.val) (fun _ => false))
        (List.range n.val) a.val b.val ⦄ := by
  unfold invariant.no_path
  step with reach_spec f t n a n ha (fun p hp => (hes p hp).2) as ⟨ seen, hl, hs ⟩
  step with Core.Invariant.at_spec as ⟨ r, hr ⟩
  have hsv : (alloc.vec.Vec.deref seen).val = seen.val := by
    simp [alloc.vec.Vec.deref, Slice.from_val]
  rw [hsv] at hr
  unfold Calculus.Invariant.noPath
  rw [← reach_is_reaches _ (fun _ => false) n.val hes (fun _ _ => rfl) (fun _ => true) a.val b.val,
    ← iter_congr_ok (pairsOf f.val t.val) (fun s => decide (s ≠ n.val)) (fun _ => true) a.val n.val
      ha (fun p hp => (hes p hp).2) (fun t ht => by simp [Nat.ne_of_lt ht]) n.val b.val,
    ← hs b.val, ← hr]
  cases r <;> simp

theorem passes_via_implements (f t : Slice Usize) (n a b z : Usize) (ha : a.val < n.val)
    (hes : ∀ p ∈ pairsOf f.val t.val, p.1 < n.val ∧ p.2 < n.val) :
    invariant.passes_via f t n a b z ⦃ r =>
      r = Calculus.Invariant.passesVia (lifeOf (pairsOf f.val t.val) (fun _ => false))
        (List.range n.val) a.val b.val z.val ⦄ := by
  unfold invariant.passes_via
  step with reach_spec f t n a z ha (fun p hp => (hes p hp).2) as ⟨ seen, hl, hs ⟩
  step with Core.Invariant.at_spec as ⟨ r, hr ⟩
  have hsv : (alloc.vec.Vec.deref seen).val = seen.val := by
    simp [alloc.vec.Vec.deref, Slice.from_val]
  rw [hsv] at hr
  unfold Calculus.Invariant.passesVia
  rw [← reach_is_reaches _ (fun _ => false) n.val hes (fun _ _ => rfl) _ a.val b.val,
    ← hs b.val, ← hr]
  cases r <;> simp

theorem can_finish_implements (f t : Slice Usize) (finals : Slice Bool) (n a : Usize)
    (ha : a.val < n.val) (hes : ∀ p ∈ pairsOf f.val t.val, p.1 < n.val ∧ p.2 < n.val)
    (hfin : ∀ p ∈ pairsOf f.val t.val, atB finals.val p.1 = false) :
    invariant.can_finish f t finals n a ⦃ r =>
      r = Calculus.Invariant.canFinish (lifeOf (pairsOf f.val t.val) (atB finals.val))
        (List.range n.val) a.val ⦄ := by
  unfold invariant.can_finish
  step with reach_spec f t n a n ha (fun p hp => (hes p hp).2) as ⟨ seen, hl, hs ⟩
  apply WP.spec_mono (Core.Invariant.can_finish_scan_spec finals n seen)
  intro r hr
  rw [Bool.eq_iff_iff, hr]
  unfold Calculus.Invariant.canFinish
  simp only [List.any_eq_true, Bool.and_eq_true, List.mem_range]
  constructor
  · rintro ⟨k, hk, h1, h2⟩
    refine ⟨k, hk, ?_, h2⟩
    rw [← reach_is_reaches _ (atB finals.val) n.val hes hfin _ a.val k,
      ← (iter_congr_ok (pairsOf f.val t.val) (fun s => decide (s ≠ n.val)) (fun _ => true) a.val
        n.val ha (fun p hp => (hes p hp).2) (fun t ht => by simp [Nat.ne_of_lt ht]) n.val k)]
    rw [← hs k]; exact h1
  · rintro ⟨k, hk, h1, h2⟩
    refine ⟨k, hk, ?_, h2⟩
    rw [← reach_is_reaches _ (atB finals.val) n.val hes hfin _ a.val k,
      ← (iter_congr_ok (pairsOf f.val t.val) (fun s => decide (s ≠ n.val)) (fun _ => true) a.val
        n.val ha (fun p hp => (hes p hp).2) (fun t ht => by simp [Nat.ne_of_lt ht]) n.val k)] at h1
    rw [hs k]; exact h1

end Writfold.Core.Conform
