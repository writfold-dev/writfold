import Extracted.WritfoldCore.Order
import Extracted.WritfoldCore.Gate.Heads
import Writfold.Gate

/-!
# Causal-head order and gate state (#1818)

Specs for the Aeneas translations of `writfold_core::order::{alone, old_saw,
saw_edge, is_head, heads, deciding}` and `writfold_core::gate::heads::{outcome_rank,
aged_head, state_heads}`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Union

/-- How many entries in `xs` equal `target`. -/
def countEq (xs : List U64) (target : U64) : Nat :=
  (xs.filter (fun x => decide (x = target))).length

private theorem countEq_take_succ (xs : List U64) (target : U64) (i : Nat) (hi : i < xs.length) :
    countEq (xs.take (i + 1)) target =
      countEq (xs.take i) target + (if xs[i] = target then 1 else 0) := by
  simp only [countEq, List.take_succ_eq_append_getElem hi, List.filter_append, List.length_append]
  by_cases h : xs[i] = target <;> simp [h]

private theorem countEq_take_le (xs : List U64) (target : U64) (i : Nat) :
    countEq (xs.take i) target ≤ countEq xs target := by
  have h : xs = xs.take i ++ xs.drop i := (List.take_append_drop i xs).symm
  conv_rhs => rw [h]
  simp only [countEq, List.filter_append, List.length_append]
  omega

private theorem countEq_eq_one_of_mem {xs : List U64} {q : Nat} (hq : q < xs.length) :
    countEq xs xs[q] = 1 ↔ ∀ p (hp : p < xs.length), xs[p] = xs[q] → p = q := by
  constructor
  · intro h1 p hp hpeq
    by_contra hne
    have hsplit : ∀ (ys : List U64) (t : U64) (a b : Nat) (ha : a < ys.length) (hb : b < ys.length),
        a < b → ys[a] = t → ys[b] = t → 2 ≤ countEq ys t := by
      intro ys t
      induction ys with
      | nil => intro a _ ha; simp at ha
      | cons y ys ih =>
        intro a b ha hb hab hya hyb
        cases a with
        | zero =>
          cases b with
          | zero => omega
          | succ b' =>
            have h1' : y = t := hya
            have hmem : t ∈ ys.filter (fun x => decide (x = t)) := by
              rw [List.mem_filter]
              exact ⟨by rw [← hyb]; exact List.getElem_mem _, by simp⟩
            have hpos : 1 ≤ (ys.filter (fun x => decide (x = t))).length :=
              List.length_pos_of_mem hmem
            simp only [countEq, List.filter_cons, h1', decide_true, ite_true, List.length_cons]
            omega
        | succ a' =>
          cases b with
          | zero => omega
          | succ b' =>
            have hrec := ih a' b' (by simpa using ha) (by simpa using hb) (by omega) hya hyb
            simp only [countEq, List.filter_cons] at hrec ⊢
            split <;> simp <;> omega
    by_cases hlt : p < q
    · have := hsplit xs xs[q] p q hp hq hlt hpeq rfl; omega
    · have hgt : q < p := by omega
      have := hsplit xs xs[q] q p hq hp hgt rfl hpeq; omega
  · intro hall
    have haux : ∀ (ys : List U64) (t : U64),
        (∀ p (hp : p < ys.length), ys[p] ≠ t) → countEq ys t = 0 := by
      intro ys t hno
      simp only [countEq, List.length_eq_zero_iff, List.filter_eq_nil_iff, decide_eq_true_eq]
      intro y hy
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hy
      exact hno j hj
    let t := xs[q]
    have hpre : countEq (xs.take q) t = 0 := by
      apply haux
      intro p hp heq
      have hp' : p < q := by rw [List.length_take] at hp; omega
      have hge : xs[p]'(by omega) = xs[q] := by simpa [t, List.getElem_take] using heq
      exact absurd (hall p (by omega) hge) (by omega)
    have hpost : countEq (xs.drop (q + 1)) t = 0 := by
      apply haux
      intro p hp heq
      rw [List.length_drop] at hp
      have hge : xs[q + 1 + p]'(by omega) = xs[q] := by simpa [t, List.getElem_drop] using heq
      exact absurd (hall (q + 1 + p) (by omega) hge) (by omega)
    have hdecomp : xs = xs.take q ++ [t] ++ xs.drop (q + 1) := by
      have h1 := List.take_append_drop (q + 1) xs
      rw [List.take_succ_eq_append_getElem hq] at h1
      exact h1.symm
    have heq : countEq xs t = countEq (xs.take q ++ [t] ++ xs.drop (q + 1)) t := by
      rw [← hdecomp]
    rw [heq]
    simp only [countEq, List.filter_append, List.length_append, List.filter_cons,
      decide_true, ite_true, List.filter_nil, List.length_cons, List.length_nil] at hpre hpost ⊢
    omega

theorem alone_loop_spec (seqs : Slice U64) (target : U64) (count i : Usize)
    (hi : i.val ≤ seqs.val.length) (hc1 : count.val ≤ 1)
    (hc : count.val = countEq (seqs.val.take i.val) target) :
    order.alone_loop seqs target count i ⦃ b => b = true ↔ countEq seqs.val target = 1 ⦄ := by
  unfold order.alone_loop
  apply loop.spec_decr_nat
    (fun p : Usize × Usize => seqs.val.length - p.2.val)
    (fun p : Usize × Usize => p.2.val ≤ seqs.val.length ∧ p.1.val ≤ 1 ∧
      p.1.val = countEq (seqs.val.take p.2.val) target)
  · rintro ⟨c, idx⟩ ⟨hidx, hc1, hc⟩
    unfold order.alone_loop.body
    dsimp only at hidx hc1 hc ⊢
    split
    · rename_i hlt
      have hlt' : idx.val < seqs.val.length := by scalar_tac
      step as ⟨x, hx⟩
      have hstep := countEq_take_succ seqs.val target idx.val hlt'
      split
      · rename_i heq
        have hxe : seqs.val[idx.val] = target := by rw [← hx]; exact heq
        step as ⟨c1, hc1v⟩
        have hc1eq : c1.val = countEq (seqs.val.take (idx.val + 1)) target := by
          have hif : (if seqs.val[idx.val] = target then 1 else 0) = 1 := by simp [hxe]
          rw [hstep, hif, ← hc]; scalar_tac
        split
        · rename_i hgt
          simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
          have hle := countEq_take_le seqs.val target (idx.val + 1)
          have : c1.val ≥ 2 := by scalar_tac
          omega
        · rename_i hle1
          step as ⟨idx1, hidx1⟩
          refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
          rw [hidx1]; exact hc1eq
      · rename_i hne
        have hxe : seqs.val[idx.val] ≠ target := by rw [← hx]; exact hne
        step as ⟨idx1, hidx1⟩
        refine ⟨by scalar_tac, hc1, ?_, by scalar_tac⟩
        have : (if seqs.val[idx.val] = target then 1 else 0) = 0 := by simp [hxe]
        rw [hidx1, hstep, this, Nat.add_zero]; exact hc
    · rename_i hge
      have hlen : idx.val = seqs.val.length := by scalar_tac
      rw [hlen, List.take_length] at hc
      simp only [WP.spec_ok, decide_eq_true_eq]
      constructor
      · intro h; rw [← hc, h]; rfl
      · intro h; apply UScalar.eq_of_val_eq; simpa [hc] using h
  · exact ⟨hi, hc1, hc⟩

theorem alone_spec (seqs : Slice U64) (target : U64) :
    order.alone seqs target ⦃ b => b = true ↔ countEq seqs.val target = 1 ⦄ := by
  unfold order.alone
  exact alone_loop_spec seqs target 0#usize 0#usize (by simp) (by simp) (by simp [countEq])

/-- Pure spec of `old_saw` on index lists. -/
def OldSawSpec (seqs : List U64) (any_unread : Bool) (r q : Nat) : Prop :=
  any_unread = false ∧ ∃ (hr : r < seqs.length) (hq : q < seqs.length),
    seqs[q].val > 0 ∧ seqs[q].val + 1 = seqs[r].val ∧
    ∀ p (hp : p < seqs.length), seqs[p] = seqs[q] → p = q

theorem old_saw_spec (seqs : Slice U64) (any_unread : Bool) (r q : Usize) :
    order.old_saw seqs any_unread r q ⦃ b => b = true ↔ OldSawSpec seqs.val any_unread r.val q.val ⦄ := by
  unfold order.old_saw OldSawSpec
  cases any_unread
  · simp only [Bool.false_eq_true, ↓reduceIte, true_and]
    split
    · rename_i hrge
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
      rintro ⟨hr, _⟩; scalar_tac
    · rename_i hrlt
      have hr : r.val < seqs.val.length := by scalar_tac
      split
      · rename_i hqge
        simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
        rintro ⟨_, hq, _⟩; scalar_tac
      · rename_i hqlt
        have hq : q.val < seqs.val.length := by scalar_tac
        step as ⟨sq, hsq⟩
        step as ⟨sr, hsr⟩
        split
        · rename_i hpos
          have hpos' : seqs.val[q.val].val > 0 := by rw [← hsq]; scalar_tac
          split
          · rename_i hlt
            have hlt' : seqs.val[q.val].val < seqs.val[r.val].val := by rw [← hsq, ← hsr]; scalar_tac
            step as ⟨diff, hdiff⟩
            split
            · rename_i hd1
              have hsucc : seqs.val[q.val].val + 1 = seqs.val[r.val].val := by
                have : diff.val = 1 := by rw [hd1]; rfl
                rw [← hsq, ← hsr]; scalar_tac
              apply WP.spec_mono (alone_spec seqs sq)
              intro b hb
              rw [hb, hsq, countEq_eq_one_of_mem hq]
              constructor
              · intro hall; exact ⟨hr, hq, hpos', hsucc, hall⟩
              · rintro ⟨_, _, _, _, hall⟩; exact hall
            · rename_i hdne
              simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
              rintro ⟨_, _, _, hsucc, _⟩
              apply hdne; apply UScalar.eq_of_val_eq
              rw [← hsq, ← hsr] at hsucc; scalar_tac
          · rename_i hge
            simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
            rintro ⟨_, _, _, hsucc, _⟩
            rw [← hsq, ← hsr] at hsucc; scalar_tac
        · rename_i hnp
          simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
          rintro ⟨_, _, hpos', _, _⟩
          rw [← hsq] at hpos'; scalar_tac
  · simp [WP.spec_ok]

theorem saw_edge_loop_spec (edges : Slice order.Seen) (r q i : Usize)
    (hi : i.val ≤ edges.val.length)
    (hpre : ∀ j (hj : j < i.val) (hj' : j < edges.val.length),
      ¬ (edges.val[j].by = r ∧ edges.val[j].saw = q)) :
    order.saw_edge_loop edges r q i ⦃ b =>
      b = true ↔ ∃ e ∈ edges.val, e.by = r ∧ e.saw = q ⦄ := by
  unfold order.saw_edge_loop
  apply loop.spec_decr_nat
    (fun idx : Usize => edges.val.length - idx.val)
    (fun idx : Usize => idx.val ≤ edges.val.length ∧
      ∀ j (hj : j < idx.val) (hj' : j < edges.val.length),
        ¬ (edges.val[j].by = r ∧ edges.val[j].saw = q))
  · intro idx ⟨hidx, hpre⟩
    unfold order.saw_edge_loop.body
    dsimp only at hidx hpre ⊢
    split
    · rename_i hlt
      have hlt' : idx.val < edges.val.length := by scalar_tac
      step as ⟨s, hs⟩
      split
      · rename_i hby
        split
        · rename_i hsaw
          simp only [WP.spec_ok, true_iff]
          exact ⟨s, by rw [hs]; exact List.getElem_mem _, hby, hsaw⟩
        · rename_i hnsaw
          step as ⟨idx1, hidx1⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj' ⟨h1, h2⟩
          by_cases hji : j < idx.val
          · exact hpre j hji hj' ⟨h1, h2⟩
          · have : j = idx.val := by scalar_tac
            subst this; rw [hs] at hnsaw; exact hnsaw h2
      · rename_i hnby
        step as ⟨idx1, hidx1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj' ⟨h1, h2⟩
        by_cases hji : j < idx.val
        · exact hpre j hji hj' ⟨h1, h2⟩
        · have : j = idx.val := by scalar_tac
          subst this; rw [hs] at hnby; exact hnby h1
    · rename_i hge
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
      rintro ⟨e, he, h1, h2⟩
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem he
      exact hpre j (by scalar_tac) hj ⟨h1, h2⟩
  · exact ⟨hi, hpre⟩

theorem saw_edge_spec (edges : Slice order.Seen) (r q : Usize) :
    order.saw_edge edges r q ⦃ b =>
      b = true ↔ r ≠ q ∧ ∃ e ∈ edges.val, e.by = r ∧ e.saw = q ⦄ := by
  unfold order.saw_edge
  split
  · rename_i heq
    simp [WP.spec_ok, heq]
  · rename_i hne
    apply WP.spec_mono (saw_edge_loop_spec edges r q 0#usize (by simp) (fun j hj => by simp at hj))
    intro b hb
    simp [hb, hne]

/-- The effective sight relation between indices `r` and `q`. -/
def SeenRel (seqs : List U64) (has_saw : List Bool) (edges : List order.Seen)
    (any_unread : Bool) (r q : Nat) : Prop :=
  r ≠ q ∧
    if has_saw.getD r false then ∃ e ∈ edges, e.by.val = r ∧ e.saw.val = q
    else OldSawSpec seqs any_unread r q

theorem is_head_loop_spec (seqs : Slice U64) (has_saw : Slice Bool) (edges : Slice order.Seen)
    (any_unread : Bool) (q r : Usize) (hq : q.val < seqs.val.length) (hr : r.val ≤ seqs.val.length)
    (hpre : ∀ j, j < r.val → ¬ SeenRel seqs.val has_saw.val edges.val any_unread j q.val) :
    order.is_head_loop seqs has_saw edges any_unread q r ⦃ b =>
      b = true ↔ ∀ j, j < seqs.val.length → ¬ SeenRel seqs.val has_saw.val edges.val any_unread j q.val ⦄ := by
  unfold order.is_head_loop
  apply loop.spec_decr_nat
    (fun idx : Usize => seqs.val.length - idx.val)
    (fun idx : Usize => idx.val ≤ seqs.val.length ∧
      ∀ j, j < idx.val → ¬ SeenRel seqs.val has_saw.val edges.val any_unread j q.val)
  · intro idx ⟨hidx, hpre⟩
    unfold order.is_head_loop.body
    dsimp only at hidx hpre ⊢
    split
    · rename_i hlt
      have hlt' : idx.val < seqs.val.length := by scalar_tac
      split
      · rename_i hne
        have hne' : idx.val ≠ q.val := by
          intro h
          have : idx = q := UScalar.eq_of_val_eq h
          simp [this] at hne
        have hexpl : (if idx < Slice.len has_saw then Slice.index_usize has_saw idx else ok false)
            ⦃ e => e = has_saw.val.getD idx.val false ⦄ := by
          split
          · rename_i hhl
            have hhl' : idx.val < has_saw.val.length := by scalar_tac
            step as ⟨b, hb⟩
            simp [hb, List.getD_eq_getElem?_getD, List.getElem?_eq_getElem hhl']
          · rename_i hhge
            have hhge' : has_saw.val.length ≤ idx.val := by scalar_tac
            simp [WP.spec_ok, List.getD_eq_getElem?_getD, List.getElem?_eq_none hhge']
        step with hexpl as ⟨explicit, hex⟩
        have hseen : (if explicit then order.saw_edge edges idx q
            else order.old_saw seqs any_unread idx q)
            ⦃ s => s = true ↔ SeenRel seqs.val has_saw.val edges.val any_unread idx.val q.val ⦄ := by
          cases explicit with
          | true =>
            simp only [↓reduceIte]
            apply WP.spec_mono (saw_edge_spec edges idx q)
            intro s hs
            rw [hs]
            unfold SeenRel
            rw [← hex]
            simp only [↓reduceIte]
            constructor
            · rintro ⟨_, e, he, h1, h2⟩
              exact ⟨hne', e, he, by rw [h1], by rw [h2]⟩
            · rintro ⟨_, e, he, h1, h2⟩
              exact ⟨fun h => hne' (by rw [h]), e, he, UScalar.eq_of_val_eq h1, UScalar.eq_of_val_eq h2⟩
          | false =>
            simp only [Bool.false_eq_true, ↓reduceIte]
            apply WP.spec_mono (old_saw_spec seqs any_unread idx q)
            intro s hs
            rw [hs]
            unfold SeenRel
            rw [← hex]
            simp only [Bool.false_eq_true, ↓reduceIte]
            exact ⟨fun h => ⟨hne', h⟩, fun h => h.2⟩
        step with hseen as ⟨s, hs⟩
        split
        · rename_i hst
          simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_forall, not_not]
          exact ⟨idx.val, hlt', hs.mp hst⟩
        · rename_i hsf
          have hns : ¬ SeenRel seqs.val has_saw.val edges.val any_unread idx.val q.val :=
            fun h => hsf (hs.mpr h)
          step as ⟨idx1, hidx1⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj
          by_cases hji : j < idx.val
          · exact hpre j hji
          · have : j = idx.val := by scalar_tac
            subst this; exact hns
      · rename_i heq
        have heq' : idx.val = q.val := by
          simp only [bne_iff_ne, ne_eq, not_not] at heq
          rw [heq]
        step as ⟨idx1, hidx1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj
        by_cases hji : j < idx.val
        · exact hpre j hji
        · have : j = idx.val := by scalar_tac
          subst this; intro h; exact h.1 heq'
    · rename_i hge
      have hlen : idx.val = seqs.val.length := by scalar_tac
      simp only [WP.spec_ok, true_iff]
      intro j hj; exact hpre j (by omega)
  · exact ⟨hr, hpre⟩

theorem is_head_spec (seqs : Slice U64) (has_saw : Slice Bool) (edges : Slice order.Seen)
    (any_unread : Bool) (q : Usize) :
    order.is_head seqs has_saw edges any_unread q ⦃ b =>
      b = true ↔ q.val < seqs.val.length ∧
        ∀ r, r < seqs.val.length → ¬ SeenRel seqs.val has_saw.val edges.val any_unread r q.val ⦄ := by
  unfold order.is_head
  dsimp only
  split
  · rename_i hge
    simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
    rintro ⟨hq, _⟩; scalar_tac
  · rename_i hlt
    have hq : q.val < seqs.val.length := by scalar_tac
    apply WP.spec_mono (is_head_loop_spec seqs has_saw edges any_unread q 0#usize hq (by simp)
      (fun j hj => by simp at hj))
    intro b hb
    simp [hb, hq]

theorem heads_loop_spec (seqs : Slice U64) (has_saw : Slice Bool) (edges : Slice order.Seen)
    (any_unread : Bool) (out : alloc.vec.Vec Bool) (q : Usize)
    (hq : q.val ≤ seqs.val.length) (hlen : out.val.length = q.val)
    (hpre : ∀ j (hj : j < q.val), out.val.getD j false = true ↔
      ∀ r, r < seqs.val.length → ¬ SeenRel seqs.val has_saw.val edges.val any_unread r j) :
    order.heads_loop seqs has_saw edges any_unread out q ⦃ v =>
      v.val.length = seqs.val.length ∧
      ∀ j (hj : j < seqs.val.length), v.val.getD j false = true ↔
        ∀ r, r < seqs.val.length → ¬ SeenRel seqs.val has_saw.val edges.val any_unread r j ⦄ := by
  unfold order.heads_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec Bool × Usize => seqs.val.length - p.2.val)
    (fun p : alloc.vec.Vec Bool × Usize =>
      p.2.val ≤ seqs.val.length ∧ p.1.val.length = p.2.val ∧
      ∀ j (hj : j < p.2.val), p.1.val.getD j false = true ↔
        ∀ r, r < seqs.val.length → ¬ SeenRel seqs.val has_saw.val edges.val any_unread r j)
  · rintro ⟨acc, idx⟩ ⟨hidx, halen, hpre⟩
    unfold order.heads_loop.body
    dsimp only at hidx halen hpre ⊢
    split
    · rename_i hlt
      have hlt' : idx.val < seqs.val.length := by scalar_tac
      step with is_head_spec as ⟨b, hb⟩
      step as ⟨acc1, hacc1⟩
      step as ⟨idx1, hidx1⟩
      refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
      · simp [hacc1, halen, hidx1]
      · intro j hj
        by_cases hji : j < idx.val
        · have heq : acc1.val.getD j false = acc.val.getD j false := by
            simp only [hacc1, List.getD_eq_getElem?_getD,
              List.getElem?_append_left (by omega : j < acc.val.length)]
          rw [heq]; exact hpre j hji
        · have hjEq : j = idx.val := by scalar_tac
          subst hjEq
          have heq : acc1.val.getD idx.val false = b := by
            simp [hacc1, List.getD_eq_getElem?_getD,
              List.getElem?_append_right (by omega : acc.val.length ≤ idx.val), halen]
          rw [heq]; simpa [hlt'] using hb
    · rename_i hge
      have hlen' : idx.val = seqs.val.length := by scalar_tac
      simp only [WP.spec_ok]
      refine ⟨by omega, ?_⟩
      intro j hj; exact hpre j (by omega)
  · exact ⟨hq, hlen, hpre⟩

theorem heads_spec (seqs : Slice U64) (has_saw : Slice Bool) (edges : Slice order.Seen)
    (any_unread : Bool) :
    order.heads seqs has_saw edges any_unread ⦃ v =>
      v.val.length = seqs.val.length ∧
      ∀ j (hj : j < seqs.val.length), v.val.getD j false = true ↔
        ∀ r, r < seqs.val.length → ¬ SeenRel seqs.val has_saw.val edges.val any_unread r j ⦄ := by
  unfold order.heads
  exact heads_loop_spec seqs has_saw edges any_unread (alloc.vec.Vec.new Bool) 0#usize
    (by simp) (by simp) (fun j hj => by exfalso; scalar_tac)

/-- Rank at index `j` as a `Nat`, 0 past the end. -/
def rankNat (ranks : List U8) (j : Nat) : Nat :=
  (ranks[j]?.map (·.val)).getD 0

/-- What `deciding` answers over the first `n` items. -/
def DecidingSpec (heads stands : List Bool) (ranks : List U8) (n : Nat) : Option Usize → Prop
  | none => ∀ j, j < n → heads.getD j false = true → stands.getD j false = false
  | some b =>
    b.val < n ∧ heads.getD b.val false = true ∧ stands.getD b.val false = true ∧
    ∀ j, j < n → heads.getD j false = true → stands.getD j false = true →
      rankNat ranks j ≤ rankNat ranks b.val

theorem deciding_loop_spec (heads stands : Slice Bool) (ranks : Slice U8)
    (best : Option Usize) (best_rank : U8) (i : Usize)
    (hi : i.val ≤ min heads.val.length (min stands.val.length ranks.val.length))
    (hb : DecidingSpec heads.val stands.val ranks.val i.val best)
    (hbr : ∀ b, best = some b → best_rank.val = rankNat ranks.val b.val) :
    order.deciding_loop heads stands ranks best best_rank i ⦃ r =>
      DecidingSpec heads.val stands.val ranks.val
        (min heads.val.length (min stands.val.length ranks.val.length)) r ⦄ := by
  unfold order.deciding_loop
  let limit := min heads.val.length (min stands.val.length ranks.val.length)
  apply loop.spec_decr_nat
    (fun p : Option Usize × U8 × Usize => limit - p.2.2.val)
    (fun p : Option Usize × U8 × Usize =>
      p.2.2.val ≤ limit ∧
      DecidingSpec heads.val stands.val ranks.val p.2.2.val p.1 ∧
      ∀ b, p.1 = some b → p.2.1.val = rankNat ranks.val b.val)
  · rintro ⟨best, br, idx⟩ ⟨hidx, hb, hbr⟩
    unfold order.deciding_loop.body
    dsimp only at hidx hb hbr ⊢
    split
    · rename_i hl1
      split
      · rename_i hl2
        split
        · rename_i hl3
          have h1 : idx.val < heads.val.length := by scalar_tac
          have h2 : idx.val < stands.val.length := by scalar_tac
          have h3 : idx.val < ranks.val.length := by scalar_tac
          have hlim : idx.val < limit := by simp only [limit]; omega
          step as ⟨bh, hbh⟩
          have hgh : heads.val.getD idx.val false = bh := by
            simp [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem h1, hbh]
          have hstep :
              (if bh then do
                  let b1 ← Slice.index_usize stands idx
                  if b1 then
                    let r ← Slice.index_usize ranks idx
                    let (i4, i5) ← match best with
                      | none => ok (idx, r)
                      | some i6 => if r >= br then ok (idx, r) else ok (i6, br)
                    ok (some i4, i5)
                  else ok (best, br)
                else ok (best, br))
              ⦃ p => DecidingSpec heads.val stands.val ranks.val (idx.val + 1) p.1 ∧
                     ∀ b, p.1 = some b → p.2.val = rankNat ranks.val b.val ⦄ := by
            cases bh with
            | false =>
              simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
              refine ⟨?_, hbr⟩
              cases best with
              | none =>
                intro j hj hh
                by_cases hji : j < idx.val
                · exact hb j hji hh
                · have : j = idx.val := by omega
                  subst this; rw [hgh] at hh; exact (Bool.false_ne_true hh).elim
              | some b =>
                obtain ⟨hbl, hbh', hbs', hmax⟩ := hb
                refine ⟨by omega, hbh', hbs', ?_⟩
                intro j hj hh hs
                by_cases hji : j < idx.val
                · exact hmax j hji hh hs
                · have : j = idx.val := by omega
                  subst this; rw [hgh] at hh; exact (Bool.false_ne_true hh).elim
            | true =>
              simp only [↓reduceIte]
              step as ⟨bs, hbs⟩
              have hgs : stands.val.getD idx.val false = bs := by
                simp [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem h2, hbs]
              cases bs with
              | false =>
                simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
                refine ⟨?_, hbr⟩
                cases best with
                | none =>
                  intro j hj hh
                  by_cases hji : j < idx.val
                  · exact hb j hji hh
                  · have : j = idx.val := by omega
                    subst this; exact hgs
                | some b =>
                  obtain ⟨hbl, hbh', hbs', hmax⟩ := hb
                  refine ⟨by omega, hbh', hbs', ?_⟩
                  intro j hj hh hs
                  by_cases hji : j < idx.val
                  · exact hmax j hji hh hs
                  · have : j = idx.val := by omega
                    subst this; rw [hgs] at hs; exact (Bool.false_ne_true hs).elim
              | true =>
                simp only [↓reduceIte]
                step as ⟨rk, hrk⟩
                have hgr : rankNat ranks.val idx.val = rk.val := by
                  simp [rankNat, List.getElem?_eq_getElem h3, hrk]
                cases best with
                | none =>
                  simp only [Std.bind_ok]
                  change ok (some idx, rk) ⦃ _ ⦄
                  rw [WP.spec_ok]
                  refine ⟨⟨by omega, hgh, hgs, ?_⟩, ?_⟩
                  · intro j hj hh hs
                    by_cases hji : j < idx.val
                    · have := hb j hji hh; rw [this] at hs; cases hs
                    · have : j = idx.val := by omega
                      subst this; exact Nat.le_refl _
                  · intro b hbe; injection hbe with hbe; subst hbe; exact hgr.symm
                | some b =>
                  obtain ⟨hbl, hbh', hbs', hmax⟩ := hb
                  have hbrb : br.val = rankNat ranks.val b.val := hbr b rfl
                  dsimp only
                  by_cases hge : rk ≥ br
                  · simp only [hge, ↓reduceIte, Std.bind_ok]
                    change ok (some idx, rk) ⦃ _ ⦄
                    rw [WP.spec_ok]
                    refine ⟨⟨by omega, hgh, hgs, ?_⟩, ?_⟩
                    · intro j hj hh hs
                      by_cases hji : j < idx.val
                      · have hjle := hmax j hji hh hs
                        rw [hgr, ← hbrb] at *; scalar_tac
                      · have : j = idx.val := by omega
                        subst this; exact Nat.le_refl _
                    · intro b' hbe; injection hbe with hbe; subst hbe; exact hgr.symm
                  · simp only [hge, ↓reduceIte, Std.bind_ok]
                    change ok (some b, br) ⦃ _ ⦄
                    rw [WP.spec_ok]
                    refine ⟨⟨by omega, hbh', hbs', ?_⟩, ?_⟩
                    · intro j hj hh hs
                      by_cases hji : j < idx.val
                      · exact hmax j hji hh hs
                      · have : j = idx.val := by omega
                        subst this; rw [hgr, ← hbrb]; scalar_tac
                    · intro b' hbe; injection hbe with hbe; subst hbe; exact hbrb
          step with hstep as ⟨p1, p2, hp1, hp2⟩
          step as ⟨idx1, hidx1⟩
          refine ⟨by scalar_tac, ?_, hp2, by scalar_tac⟩
          rw [hidx1]; exact hp1
        · rename_i hge3
          have heq : idx.val = min heads.val.length (min stands.val.length ranks.val.length) := by
            simp only [limit] at hidx; scalar_tac
          simp only [WP.spec_ok]; rw [← heq]; exact hb
      · rename_i hge2
        have heq : idx.val = min heads.val.length (min stands.val.length ranks.val.length) := by
          simp only [limit] at hidx; scalar_tac
        simp only [WP.spec_ok]; rw [← heq]; exact hb
    · rename_i hge1
      have heq : idx.val = min heads.val.length (min stands.val.length ranks.val.length) := by
        simp only [limit] at hidx; scalar_tac
      simp only [WP.spec_ok]; rw [← heq]; exact hb
  · exact ⟨hi, hb, hbr⟩

theorem deciding_spec (heads stands : Slice Bool) (ranks : Slice U8) :
    order.deciding heads stands ranks ⦃ r =>
      DecidingSpec heads.val stands.val ranks.val
        (min heads.val.length (min stands.val.length ranks.val.length)) r ⦄ := by
  unfold order.deciding
  exact deciding_loop_spec heads stands ranks none 0#u8 0#usize
    (by simp) (fun j hj => by exfalso; scalar_tac) (fun _ h => by cases h)

/-! ## `gate::heads`: `outcome_rank`, `aged_head`, `state_heads` -/

def outcomeRankOf : gate.Outcome → Nat
  | .Pass => 0
  | .Unknown => 1
  | .Fail => 2

theorem outcome_rank_spec (o : gate.Outcome) :
    gate.heads.outcome_rank o ⦃ r => r.val = outcomeRankOf o ⦄ := by
  unfold gate.heads.outcome_rank outcomeRankOf
  cases o <;> simp

def AgedSpec (rs : List gate.Evidence) (hs sb : List Bool) (n : Nat) : Option Usize → Prop
  | none => ∀ j (hj : j < n), hs.getD j false = true → sb.getD j false = true →
      ∀ (hjr : j < rs.length), Gate.isCurrent rs[j] = true
  | some a => ∃ (ha : a.val < n) (har : a.val < rs.length),
      hs.getD a.val false = true ∧ sb.getD a.val false = true ∧ Gate.isCurrent rs[a.val] = false

theorem aged_head_loop_spec (rs : Slice gate.Evidence) (hs sb : Slice Bool) (i : Usize)
    (hi : i.val ≤ min rs.val.length (min hs.val.length sb.val.length))
    (hpre : ∀ j, j < i.val → hs.val.getD j false = true → sb.val.getD j false = true →
      ∀ (hjr : j < rs.val.length), Gate.isCurrent rs.val[j] = true) :
    gate.heads.aged_head_loop rs hs sb i ⦃ r =>
      AgedSpec rs.val hs.val sb.val (min rs.val.length (min hs.val.length sb.val.length)) r ⦄ := by
  unfold gate.heads.aged_head_loop
  let limit := min rs.val.length (min hs.val.length sb.val.length)
  apply loop.spec_decr_nat
    (fun idx : Usize => limit - idx.val)
    (fun idx : Usize => idx.val ≤ limit ∧
      ∀ j, j < idx.val → hs.val.getD j false = true → sb.val.getD j false = true →
        ∀ (hjr : j < rs.val.length), Gate.isCurrent rs.val[j] = true)
  · intro idx ⟨hidx, hpre⟩
    unfold gate.heads.aged_head_loop.body
    dsimp only at hidx hpre ⊢
    split
    · rename_i hl1
      split
      · rename_i hl2
        split
        · rename_i hl3
          have h1 : idx.val < rs.val.length := by scalar_tac
          have h2 : idx.val < hs.val.length := by scalar_tac
          have h3 : idx.val < sb.val.length := by scalar_tac
          have hlim : idx.val < limit := by simp only [limit]; omega
          step as ⟨bh, hbh⟩
          have hgh : hs.val.getD idx.val false = bh := by
            simp [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem h2, hbh]
          cases bh with
          | false =>
            simp only [Bool.false_eq_true, ↓reduceIte]
            step as ⟨idx1, hidx1⟩
            refine ⟨by scalar_tac, ?_, by scalar_tac⟩
            intro j hj hh hb hjr
            by_cases hji : j < idx.val
            · exact hpre j hji hh hb hjr
            · have : j = idx.val := by scalar_tac
              subst this; rw [hgh] at hh; cases hh
          | true =>
            simp only [↓reduceIte]
            step as ⟨bs, hbs⟩
            have hgs : sb.val.getD idx.val false = bs := by
              simp [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem h3, hbs]
            cases bs with
            | false =>
              simp only [Bool.false_eq_true, ↓reduceIte]
              step as ⟨idx1, hidx1⟩
              refine ⟨by scalar_tac, ?_, by scalar_tac⟩
              intro j hj hh hb hjr
              by_cases hji : j < idx.val
              · exact hpre j hji hh hb hjr
              · have : j = idx.val := by scalar_tac
                subst this; rw [hgs] at hb; cases hb
            | true =>
              simp only [↓reduceIte]
              step as ⟨e, he⟩
              step with Gate.current_spec as ⟨cur, hcur⟩
              cases cur with
              | true =>
                simp only [↓reduceIte]
                step as ⟨idx1, hidx1⟩
                refine ⟨by scalar_tac, ?_, by scalar_tac⟩
                intro j hj hh hb hjr
                by_cases hji : j < idx.val
                · exact hpre j hji hh hb hjr
                · have : j = idx.val := by scalar_tac
                  subst this; rw [← he]; exact hcur.symm
              | false =>
                simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, AgedSpec]
                exact ⟨hlim, h1, hgh, hgs, by rw [← he]; exact hcur.symm⟩
        · rename_i hge3
          have heq : idx.val = min rs.val.length (min hs.val.length sb.val.length) := by
            simp only [limit] at hidx; scalar_tac
          simp only [WP.spec_ok, AgedSpec]; rw [← heq]; exact hpre
      · rename_i hge2
        have heq : idx.val = min rs.val.length (min hs.val.length sb.val.length) := by
          simp only [limit] at hidx; scalar_tac
        simp only [WP.spec_ok, AgedSpec]; rw [← heq]; exact hpre
    · rename_i hge1
      have heq : idx.val = min rs.val.length (min hs.val.length sb.val.length) := by
        simp only [limit] at hidx; scalar_tac
      simp only [WP.spec_ok, AgedSpec]; rw [← heq]; exact hpre
  · exact ⟨hi, hpre⟩

theorem aged_head_spec (rs : Slice gate.Evidence) (hs sb : Slice Bool) :
    gate.heads.aged_head rs hs sb ⦃ r =>
      AgedSpec rs.val hs.val sb.val (min rs.val.length (min hs.val.length sb.val.length)) r ⦄ := by
  unfold gate.heads.aged_head
  exact aged_head_loop_spec rs hs sb 0#usize (by simp) (fun j hj => by exfalso; scalar_tac)

theorem state_heads_loop_spec (rs : Slice gate.Evidence) (stands : alloc.vec.Vec Bool)
    (ranks : alloc.vec.Vec U8) (i : Usize)
    (hi : i.val ≤ rs.val.length)
    (hs : stands.val = (rs.val.take i.val).map Gate.isCurrent)
    (hrlen : ranks.val.length = i.val)
    (hrk : ∀ j (hj : j < i.val) (hjr : j < rs.val.length),
      (ranks.val.getD j 0#u8).val = outcomeRankOf rs.val[j].outcome) :
    gate.heads.state_heads_loop rs stands ranks i ⦃ p =>
      p.1.val = rs.val.map Gate.isCurrent ∧
      p.2.val.length = rs.val.length ∧
      ∀ j (hj : j < rs.val.length), (p.2.val.getD j 0#u8).val = outcomeRankOf rs.val[j].outcome ⦄ := by
  unfold gate.heads.state_heads_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec Bool × alloc.vec.Vec U8 × Usize => rs.val.length - p.2.2.val)
    (fun p : alloc.vec.Vec Bool × alloc.vec.Vec U8 × Usize =>
      p.2.2.val ≤ rs.val.length ∧
      p.1.val = (rs.val.take p.2.2.val).map Gate.isCurrent ∧
      p.2.1.val.length = p.2.2.val ∧
      ∀ j (hj : j < p.2.2.val) (hjr : j < rs.val.length),
        (p.2.1.val.getD j 0#u8).val = outcomeRankOf rs.val[j].outcome)
  · rintro ⟨st, rk, idx⟩ ⟨hidx, hst, hrlen, hrk⟩
    unfold gate.heads.state_heads_loop.body
    dsimp only at hidx hst hrlen hrk ⊢
    split
    · rename_i hlt
      have hlt' : idx.val < rs.val.length := by scalar_tac
      have hstlen : st.val.length = idx.val := by simp [hst]; omega
      step as ⟨e, he⟩
      step with Gate.current_spec as ⟨cur, hcur⟩
      step as ⟨st1, hst1⟩
      step with outcome_rank_spec as ⟨r, hrv⟩
      step as ⟨rk1, hrk1⟩
      step as ⟨idx1, hidx1⟩
      refine ⟨by scalar_tac, ?_, ?_, ?_, by scalar_tac⟩
      · rw [hst1, hst, hidx1, List.take_succ_eq_append_getElem hlt', List.map_append,
          List.map_singleton, ← he, hcur]
      · simp [hrk1, hrlen, hidx1]
      · intro j hj hjr
        by_cases hji : j < idx.val
        · have heq : rk1.val.getD j 0#u8 = rk.val.getD j 0#u8 := by
            simp only [hrk1, List.getD_eq_getElem?_getD,
              List.getElem?_append_left (by omega : j < rk.val.length)]
          rw [heq]; exact hrk j hji hjr
        · have hjEq : j = idx.val := by scalar_tac
          subst hjEq
          have heq : rk1.val.getD idx.val 0#u8 = r := by
            simp [hrk1, List.getD_eq_getElem?_getD,
              List.getElem?_append_right (by omega : rk.val.length ≤ idx.val), hrlen]
          rw [heq, hrv, ← he]
    · rename_i hge
      have hlen : idx.val = rs.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [hlen, List.take_length] at hst
      refine ⟨hst, by omega, ?_⟩
      intro j hj; exact hrk j (by omega) hj
  · exact ⟨hi, hs, hrlen, hrk⟩

/-- Full specification of `state_heads` (#1818):
- Satisfied iff no unread receipt, at least one current head, every current
  head passed, and no head on the present bytes aged.
- Failed iff some current head failed.
- Never panics for any input. -/
theorem state_heads_spec (rs : Slice gate.Evidence) (hs sb : Slice Bool) (any_unread : Bool) :
    gate.heads.state_heads rs hs sb any_unread ⦃ res =>
      let lim := min hs.val.length rs.val.length
      (res.1 = .Satisfied →
        any_unread = false ∧
        (∃ i, ∃ hi : i < lim, hs.val.getD i false = true ∧ Gate.isCurrent (rs.val[i]'(by omega)) = true) ∧
        (∀ j (hj : j < lim), hs.val.getD j false = true → Gate.isCurrent (rs.val[j]'(by omega)) = true →
          (rs.val[j]'(by omega)).outcome = .Pass) ∧
        (∀ j (hj : j < min rs.val.length (min hs.val.length sb.val.length)),
          hs.val.getD j false = true → sb.val.getD j false = true →
          Gate.isCurrent (rs.val[j]'(by omega)) = true)) ∧
      ((∃ j, ∃ hj : j < lim, hs.val.getD j false = true ∧
          Gate.isCurrent (rs.val[j]'(by omega)) = true ∧ (rs.val[j]'(by omega)).outcome = .Fail) →
        res.1 = .Failed) ⦄ := by
  unfold gate.heads.state_heads
  have hloop := state_heads_loop_spec rs (alloc.vec.Vec.new Bool) (alloc.vec.Vec.new U8) 0#usize
    (by simp) (by simp) (by simp) (fun j hj => by exfalso; scalar_tac)
  step with hloop as ⟨st, rk, hst, hrlen, hrk⟩
  have hmin : min hs.val.length (min (alloc.vec.Vec.deref st).val.length (alloc.vec.Vec.deref rk).val.length) =
      min hs.val.length rs.val.length := by
    simp [alloc.vec.Vec.deref, hst, hrlen]
  step with deciding_spec as ⟨dec, hdec⟩
  rw [hmin] at hdec
  cases dec with
  | none =>
    simp only [DecidingSpec] at hdec
    step with Gate.newest_bound_spec as ⟨nb, hnb⟩
    cases nb with
    | none =>
      simp only [WP.spec_ok]
      refine ⟨(by intro h; cases h), ?_⟩
      intro j hj hh hc _
      have hno := hdec j hj hh
      have hjr : j < rs.val.length := by omega
      simp [alloc.vec.Vec.deref, hst, List.getD_eq_getElem?_getD,
        List.getElem?_eq_getElem hjr, hc] at hno
    | some _ =>
      simp only [WP.spec_ok]
      refine ⟨(by intro h; cases h), ?_⟩
      intro j hj hh hc _
      have hno := hdec j hj hh
      have hjr : j < rs.val.length := by omega
      simp [alloc.vec.Vec.deref, hst, List.getD_eq_getElem?_getD,
        List.getElem?_eq_getElem hjr, hc] at hno
  | some atIdx =>
    obtain ⟨hat, hhAt, hsAt, hmax⟩ := hdec
    have hatR : atIdx.val < rs.val.length := by omega
    have hcurAt : Gate.isCurrent rs.val[atIdx.val] = true := by
      simpa [alloc.vec.Vec.deref, hst, List.getD_eq_getElem?_getD,
        List.getElem?_eq_getElem hatR] using hsAt
    step as ⟨e, he⟩
    have hrankMax : ∀ j (hj : j < min hs.val.length rs.val.length),
        hs.val.getD j false = true → Gate.isCurrent (rs.val[j]'(by omega)) = true →
        outcomeRankOf (rs.val[j]'(by omega)).outcome ≤ outcomeRankOf e.outcome := by
      intro j hj hh hc
      have hjr : j < rs.val.length := by omega
      have hjs : (alloc.vec.Vec.deref st).val.getD j false = true := by
        simp [alloc.vec.Vec.deref, hst, List.getD_eq_getElem?_getD,
          List.getElem?_eq_getElem hjr, hc]
      have hle := hmax j hj hh hjs
      have hrj : rankNat (alloc.vec.Vec.deref rk).val j = outcomeRankOf rs.val[j].outcome := by
        have h1 := hrk j hjr
        simp only [List.getD_eq_getElem?_getD,
          List.getElem?_eq_getElem (by omega : j < rk.val.length), Option.getD_some] at h1
        simp [rankNat, alloc.vec.Vec.deref, List.getElem?_eq_getElem (by omega : j < rk.val.length), h1]
      have hra : rankNat (alloc.vec.Vec.deref rk).val atIdx.val = outcomeRankOf e.outcome := by
        have h1 := hrk atIdx.val hatR
        rw [he]
        simp only [List.getD_eq_getElem?_getD,
          List.getElem?_eq_getElem (by omega : atIdx.val < rk.val.length), Option.getD_some] at h1
        simp [rankNat, alloc.vec.Vec.deref, List.getElem?_eq_getElem (by omega : atIdx.val < rk.val.length), h1]
      omega
    cases hout : e.outcome with
    | Pass =>
      step with aged_head_spec as ⟨ag, hag⟩
      cases ag with
      | none =>
        simp only [AgedSpec] at hag
        cases any_unread with
        | true =>
          simp only [↓reduceIte, WP.spec_ok]
          refine ⟨(by intro h; cases h), ?_⟩
          intro j hj hh hc hf
          have hle := hrankMax j hj hh hc
          simp [hout, hf, outcomeRankOf] at hle
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
          refine ⟨?_, ?_⟩
          · intro _
            refine ⟨trivial, ⟨atIdx.val, hat, hhAt, hcurAt⟩, ?_, ?_⟩
            · intro j hj hh hc
              have hle := hrankMax j hj hh hc
              rw [hout] at hle
              cases ho : (rs.val[j]'(by omega)).outcome <;> simp [ho, outcomeRankOf] at hle ⊢
            · intro j hj hh hb
              exact hag j hj hh hb (by omega)
          · intro j hj hh hc hf
            have hle := hrankMax j hj hh hc
            simp [hout, hf, outcomeRankOf] at hle
      | some _ =>
        simp only [WP.spec_ok]
        refine ⟨(by intro h; cases h), ?_⟩
        intro j hj hh hc hf
        have hle := hrankMax j hj hh hc
        simp [hout, hf, outcomeRankOf] at hle
    | Fail =>
      simp only [WP.spec_ok]
      exact ⟨(by intro h; cases h), fun _ _ _ _ _ => trivial⟩
    | Unknown =>
      simp only [WP.spec_ok]
      refine ⟨(by intro h; cases h), ?_⟩
      intro j hj hh hc hf
      have hle := hrankMax j hj hh hc
      simp [hout, hf, outcomeRankOf] at hle

end Writfold.Core.Union
