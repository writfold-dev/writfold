import Extracted.WritfoldCore.Find

/-!
# `find --context`: the order of a tier's hits, and neighbour lines

Theorems over the Aeneas translation of `writfold_core::find::context_order`
(its two passes), `strong` and `neighbours` (#25, RFC
`2026-11-17-find-next`). `context_order` is the order in which one tier's
hits are offered to `show`; `context_order_spec` says it is the model
`Order` below, and the claims follow from it:

- `context_same_tier`: the order is a permutation of the tier's positions,
  so no hit is added or dropped and every record still shows under the
  first tier that found it (`show`'s own theorems, `Show.lean`).
- `context_stable`: in a name tier, the in-context positions come first
  and the others after, each side in its own order.
- `context_none_identity`: with no hit in the context, nothing moves.
- `text_tiers_untouched`: outside the name tiers, nothing moves.
- `strong_spec`: a hit carries neighbour lines when it came from `exact`,
  or is the only `normalized` hit.
- `neighbours_spec`, `neighbours_bounded`: none unless strong; else at most
  `k` lines, and the lines and the `+N more` count add up to the edges.
  They are lines, never rows: `show`'s inputs do not mention them.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Context

/-- Position `i` is kept: every position when `all`, else those whose flag
is `want`. -/
def kept (ctx : List Bool) (all want : Bool) (i : Nat) : Bool :=
  all || decide (ctx[i]? = some want)

/-- The positions from `i` on that `pick` keeps, in order. -/
def Picked (ctx : List Bool) (all want : Bool) (i : Nat) : List Nat :=
  (List.range' i (ctx.length - i)).filter (kept ctx all want)

/-- The in-context (`w = true`) or the other positions, in order. -/
def Side (ctx : List Bool) (w : Bool) : List Nat :=
  (List.range ctx.length).filter (fun i => decide (ctx[i]? = some w))

/-- The context order: in a name tier the in-context positions first,
then the others; in any other tier the positions unchanged. -/
def Order (nm : Bool) (ctx : List Bool) : List Nat :=
  if nm then Side ctx true ++ Side ctx false else List.range ctx.length

theorem picked_succ (ctx : List Bool) (all want : Bool) (i : Nat) (hi : i < ctx.length) :
    Picked ctx all want i =
      (if kept ctx all want i then [i] else []) ++ Picked ctx all want (i + 1) := by
  unfold Picked
  have h : ctx.length - i = (ctx.length - (i + 1)) + 1 := by omega
  rw [h, List.range'_succ]
  by_cases hk : kept ctx all want i <;> simp [hk]

theorem picked_end (ctx : List Bool) (all want : Bool) :
    Picked ctx all want ctx.length = [] := by
  simp [Picked]

theorem picked_zero_side (ctx : List Bool) (w : Bool) :
    Picked ctx false w 0 = Side ctx w := by
  unfold Picked Side
  rw [List.range_eq_range', Nat.sub_zero]
  congr 1

theorem picked_zero_all (ctx : List Bool) (w : Bool) :
    Picked ctx true w 0 = List.range ctx.length := by
  simp [Picked, kept, List.range_eq_range']

theorem side_length (ctx : List Bool) :
    (Side ctx true).length + (Side ctx false).length = ctx.length := by
  have hp : (Side ctx true ++ Side ctx false).Perm (List.range ctx.length) := by
    unfold Side
    have hc : ∀ i ∈ List.range ctx.length,
        decide (ctx[i]? = some false) = !decide (ctx[i]? = some true) := by
      intro i hi
      rw [List.mem_range] at hi
      rw [List.getElem?_eq_getElem hi]
      cases ctx[i] <;> simp
    rw [List.filter_congr hc]
    exact List.filter_append_perm _ _
  have := hp.length_eq
  simpa using this

theorem loop0_spec (ctx : Slice Bool) (order : alloc.vec.Vec Usize) (all : Bool)
    (i : Usize) (hi : i.val ≤ ctx.val.length)
    (hroom : order.val.length + (Picked ctx.val all true i.val).length ≤ Usize.max) :
    find.context_order_loop0 ctx order all i
      ⦃ r => r.val.map (·.val) = order.val.map (·.val) ++ Picked ctx.val all true i.val ⦄ := by
  unfold find.context_order_loop0
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec Usize × Usize => ctx.val.length - p.2.val)
    (fun p : alloc.vec.Vec Usize × Usize => p.2.val ≤ ctx.val.length ∧
      p.1.val.length + (Picked ctx.val all true p.2.val).length ≤ Usize.max ∧
      p.1.val.map (·.val) ++ Picked ctx.val all true p.2.val =
        order.val.map (·.val) ++ Picked ctx.val all true i.val)
  · rintro ⟨o, j⟩ ⟨hj, hr, he⟩
    unfold find.context_order_loop0.body
    dsimp only at hj hr he ⊢
    split
    · rename_i hlt
      have hjl : j.val < ctx.val.length := by scalar_tac
      have hs := picked_succ ctx.val all true j.val hjl
      have hkt : ∀ b : Bool, (all = true ∨ b = true) → b = ctx.val[j.val] →
          kept ctx.val all true j.val = true := by
        intro b hb he2
        subst he2
        rcases hb with ha | hw
        · simp [kept, ha]
        · simp [kept, List.getElem?_eq_getElem hjl, hw]
      have hkf : all = false → ctx.val[j.val] ≠ true → kept ctx.val all true j.val = false := by
        intro ha hw
        simp [kept, ha, List.getElem?_eq_getElem hjl, hw]
      have hroom1 : kept ctx.val all true j.val = true → o.val.length < Usize.max := by
        intro hk; rw [hs, hk] at hr; simp at hr; omega
      split
      · rename_i ha
        have hk := hkt ctx.val[j.val] (Or.inl ha) rfl
        have := hroom1 hk
        step as ⟨ o2, ho2 ⟩
        rw [hs] at hr he
        simp only [hk, ↓reduceIte] at hr he
        step as ⟨ j', hj' ⟩
        have hj1 : j'.val = j.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · rw [hj1, ho2]; simp at hr ⊢; omega
        · rw [hj1, ho2, ← he]; simp
      · rename_i ha
        step as ⟨ b, hb ⟩
        split
        · rename_i hw
          have hk := hkt b (Or.inr hw) hb
          have := hroom1 hk
          step as ⟨ o2, ho2 ⟩
          rw [hs] at hr he
          simp only [hk, ↓reduceIte] at hr he
          step as ⟨ j', hj' ⟩
          have hj1 : j'.val = j.val + 1 := by scalar_tac
          refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
          · rw [hj1, ho2]; simp at hr ⊢; omega
          · rw [hj1, ho2, ← he]; simp
        · rename_i hw
          have hk := hkf (by simpa using ha) (by rw [← hb]; exact hw)
          rw [hs] at hr he
          simp only [hk, Bool.false_eq_true, ↓reduceIte, List.nil_append] at hr he
          step as ⟨ j', hj' ⟩
          have hj1 : j'.val = j.val + 1 := by scalar_tac
          refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
          · rw [hj1]; simpa using hr
          · rw [hj1, ← he]
    · rename_i hge
      simp only [WP.spec_ok]
      have : j.val = ctx.val.length := by scalar_tac
      rw [this, picked_end] at he
      simpa using he
  · exact ⟨hi, hroom, rfl⟩

theorem loop1_spec (ctx : Slice Bool) (order : alloc.vec.Vec Usize) (all : Bool)
    (i : Usize) (hi : i.val ≤ ctx.val.length)
    (hroom : order.val.length + (Picked ctx.val all false i.val).length ≤ Usize.max) :
    find.context_order_loop1 ctx order all i
      ⦃ r => r.val.map (·.val) = order.val.map (·.val) ++ Picked ctx.val all false i.val ⦄ := by
  unfold find.context_order_loop1
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec Usize × Usize => ctx.val.length - p.2.val)
    (fun p : alloc.vec.Vec Usize × Usize => p.2.val ≤ ctx.val.length ∧
      p.1.val.length + (Picked ctx.val all false p.2.val).length ≤ Usize.max ∧
      p.1.val.map (·.val) ++ Picked ctx.val all false p.2.val =
        order.val.map (·.val) ++ Picked ctx.val all false i.val)
  · rintro ⟨o, j⟩ ⟨hj, hr, he⟩
    unfold find.context_order_loop1.body
    dsimp only at hj hr he ⊢
    split
    · rename_i hlt
      have hjl : j.val < ctx.val.length := by scalar_tac
      have hs := picked_succ ctx.val all false j.val hjl
      have hkt : ∀ b : Bool, (all = true ∨ b = false) → b = ctx.val[j.val] →
          kept ctx.val all false j.val = true := by
        intro b hb he2
        subst he2
        rcases hb with ha | hw
        · simp [kept, ha]
        · simp [kept, List.getElem?_eq_getElem hjl, hw]
      have hkf : all = false → ctx.val[j.val] ≠ false → kept ctx.val all false j.val = false := by
        intro ha hw
        simp [kept, ha, List.getElem?_eq_getElem hjl, hw]
      have hroom1 : kept ctx.val all false j.val = true → o.val.length < Usize.max := by
        intro hk; rw [hs, hk] at hr; simp at hr; omega
      split
      · rename_i ha
        have hk := hkt ctx.val[j.val] (Or.inl ha) rfl
        have := hroom1 hk
        step as ⟨ o2, ho2 ⟩
        rw [hs] at hr he
        simp only [hk, ↓reduceIte] at hr he
        step as ⟨ j', hj' ⟩
        have hj1 : j'.val = j.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · rw [hj1, ho2]; simp at hr ⊢; omega
        · rw [hj1, ho2, ← he]; simp
      · rename_i ha
        step as ⟨ b, hb ⟩
        split
        · rename_i hw
          have hk := hkt b (Or.inr hw) hb
          have := hroom1 hk
          step as ⟨ o2, ho2 ⟩
          rw [hs] at hr he
          simp only [hk, ↓reduceIte] at hr he
          step as ⟨ j', hj' ⟩
          have hj1 : j'.val = j.val + 1 := by scalar_tac
          refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
          · rw [hj1, ho2]; simp at hr ⊢; omega
          · rw [hj1, ho2, ← he]; simp
        · rename_i hw
          have hk := hkf (by simpa using ha) (by rw [← hb]; exact hw)
          rw [hs] at hr he
          simp only [hk, Bool.false_eq_true, ↓reduceIte, List.nil_append] at hr he
          step as ⟨ j', hj' ⟩
          have hj1 : j'.val = j.val + 1 := by scalar_tac
          refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
          · rw [hj1]; simpa using hr
          · rw [hj1, ← he]
    · rename_i hge
      simp only [WP.spec_ok]
      have : j.val = ctx.val.length := by scalar_tac
      rw [this, picked_end] at he
      simpa using he
  · exact ⟨hi, hroom, rfl⟩

/-- `context_order` is the model `Order`. -/
theorem context_order_spec (nm : Bool) (ctx : Slice Bool) :
    find.context_order nm ctx ⦃ r => r.val.map (·.val) = Order nm ctx.val ⦄ := by
  unfold find.context_order
  have hmax : ctx.val.length ≤ Usize.max := by scalar_tac
  have hs := side_length ctx.val
  cases nm
  · simp only [Bool.false_eq_true, not_false_eq_true, decide_true, ↓reduceIte]
    step with (loop0_spec ctx (alloc.vec.Vec.new Usize) true 0#usize (by simp)
      (by simp [picked_zero_all])) as ⟨ r, hr ⟩
    rw [hr]
    simp [Order, picked_zero_all]
  · simp only [not_true_eq_false, decide_false, ↓reduceIte]
    step with (loop0_spec ctx (alloc.vec.Vec.new Usize) false 0#usize (by simp)
      (by simp [picked_zero_side]; omega)) as ⟨ first, hfirst ⟩
    have hl : first.val.length = (Side ctx.val true).length := by
      have := congrArg List.length hfirst; simpa [picked_zero_side] using this
    step with (loop1_spec ctx first false 0#usize (by simp)
      (by simp [picked_zero_side]; omega)) as ⟨ r, hr ⟩
    rw [hr, hfirst]
    simp [Order, picked_zero_side]

/-- The order is a permutation of the tier's positions. -/
theorem context_same_tier (nm : Bool) (ctx : Slice Bool) :
    find.context_order nm ctx ⦃ r => (r.val.map (·.val)).Perm (List.range ctx.val.length) ⦄ := by
  apply WP.spec_mono (context_order_spec nm ctx)
  intro r hr
  rw [hr]
  unfold Order
  split
  · unfold Side
    have hc : ∀ i ∈ List.range ctx.val.length,
        decide (ctx.val[i]? = some false) = !decide (ctx.val[i]? = some true) := by
      intro i hi
      rw [List.mem_range] at hi
      rw [List.getElem?_eq_getElem hi]
      cases ctx.val[i] <;> simp
    rw [List.filter_congr hc]
    exact List.filter_append_perm _ _
  · exact List.Perm.refl _

/-- In a name tier the in-context positions come first and the others
after, each side in increasing order. -/
theorem context_stable (ctx : Slice Bool) :
    find.context_order true ctx ⦃ r => ∃ a b, r.val.map (·.val) = a ++ b ∧
      a.Pairwise (· < ·) ∧ b.Pairwise (· < ·) ∧
      (∀ i ∈ a, ctx.val[i]? = some true) ∧ (∀ i ∈ b, ctx.val[i]? = some false) ⦄ := by
  apply WP.spec_mono (context_order_spec true ctx)
  intro r hr
  refine ⟨Side ctx.val true, Side ctx.val false, by rw [hr]; simp [Order], ?_, ?_, ?_, ?_⟩
  · exact (List.pairwise_lt_range).filter _
  · exact (List.pairwise_lt_range).filter _
  · intro i hi; simpa [Side] using (List.mem_filter.mp hi).2
  · intro i hi; simpa [Side] using (List.mem_filter.mp hi).2

/-- With no hit in the context, nothing moves. -/
theorem context_none_identity (nm : Bool) (ctx : Slice Bool) (hnone : ∀ b ∈ ctx.val, b = false) :
    find.context_order nm ctx ⦃ r => r.val.map (·.val) = List.range ctx.val.length ⦄ := by
  apply WP.spec_mono (context_order_spec nm ctx)
  intro r hr
  rw [hr]
  unfold Order
  split
  · have ht : Side ctx.val true = [] := by
      unfold Side
      rw [List.filter_eq_nil_iff]
      intro i hi
      rw [List.mem_range] at hi
      rw [List.getElem?_eq_getElem hi, hnone _ (List.getElem_mem hi)]
      simp
    have hf : Side ctx.val false = List.range ctx.val.length := by
      unfold Side
      rw [List.filter_eq_self]
      intro i hi
      rw [List.mem_range] at hi
      rw [List.getElem?_eq_getElem hi, hnone _ (List.getElem_mem hi)]
      simp
    rw [ht, hf]; rfl
  · rfl

/-- Outside the name tiers, nothing moves. -/
theorem text_tiers_untouched (ctx : Slice Bool) :
    find.context_order false ctx ⦃ r => r.val.map (·.val) = List.range ctx.val.length ⦄ := by
  apply WP.spec_mono (context_order_spec false ctx)
  intro r hr
  rw [hr]; simp [Order]

/-- A hit is strong when it came from `exact`, or is the only `normalized` hit. -/
theorem strong_spec (exact normalized : Bool) (n : Usize) :
    find.strong exact normalized n ⦃ b => b = true ↔ exact = true ∨ (normalized = true ∧ n.val = 1) ⦄ := by
  unfold find.strong
  split
  · rename_i h; simp [h]
  · rename_i h
    split
    · rename_i h2
      simp only [WP.spec_ok, decide_eq_true_eq, h, h2, true_and]
      constructor
      · intro e; simp [e]
      · intro e; exact UScalar.eq_of_val_eq (by simpa using e)
    · rename_i h2; simp [h, h2]

/-- None unless strong; else `min edges k` lines and the rest counted. -/
theorem neighbours_spec (strong : Bool) (edges k : Usize) :
    find.neighbours strong edges k ⦃ l =>
      l.shown.val = (if strong then min edges.val k.val else 0) ∧
      l.more.val = (if strong then edges.val - k.val else 0) ⦄ := by
  unfold find.neighbours
  split
  · rename_i hs
    split
    · rename_i hle
      simp only [WP.spec_ok]
      have : edges.val ≤ k.val := by scalar_tac
      constructor
      · omega
      · scalar_tac
    · rename_i hgt
      step as ⟨ m, hm ⟩
      have : k.val < edges.val := by scalar_tac
      constructor
      · omega
      · simpa using hm
  · rename_i hs
    simp

/-- At most `k` lines; for a strong hit the lines and the `+N more` count
add up to its edges, and a hit that is not strong has neither. -/
theorem neighbours_bounded (strong : Bool) (edges k : Usize) :
    find.neighbours strong edges k ⦃ l => l.shown.val ≤ k.val ∧
      (strong = true → l.shown.val + l.more.val = edges.val) ∧
      (strong = false → l.shown.val = 0 ∧ l.more.val = 0) ⦄ := by
  apply WP.spec_mono (neighbours_spec strong edges k)
  rintro l ⟨h1, h2⟩
  cases strong
  · simp at h1 h2; simp [h1, h2]
  · simp at h1 h2
    refine ⟨by omega, fun _ => by omega, by simp⟩

end Writfold.Core.Context
