import Extracted.WritfoldCore.Invariant
import Extracted.WritfoldCore.Types

/-!
# Lifecycle invariants: the search kernels (#297)

Theorems over the translation of `writfold_core::invariant`: the reached
set of a lifecycle's written changes, in rounds. This file states each
loop over lists of bits and indexes; `Conform/Invariant.lean` links the
whole to `Calculus.Invariant`.

- `at_spec`: a state out of range is never reached.
- `entered_spec`: a change leads to `t` from a reached state exactly when
  some listed change does.
- `grow_spec`: one round reaches a state other than the blocked one when
  it was reached or some change leads to it from a reached state.
- `seed_spec`: the start alone, unless it is blocked or out of range.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Invariant

/-- `seen[i]`, false out of range. -/
def atB (l : List Bool) (i : Nat) : Bool := l.getD i false

theorem at_spec (seen : Slice Bool) (i : Usize) :
    invariant.at seen i ⦃ b => b = atB seen.val i.val ⦄ := by
  unfold invariant.at
  dsimp only
  split
  · rename_i h
    have hl : i.val < seen.val.length := by scalar_tac
    step as ⟨ x, hx ⟩
    simp [atB, hx, List.getD_eq_getElem?_getD, hl]
  · rename_i h
    have hl : ¬ i.val < seen.val.length := by scalar_tac
    simp [atB, List.getD_eq_getElem?_getD, hl]

/-- Change `j` leads to `t` from a state that was reached. -/
def Hit (f t : Slice Usize) (seen : Slice Bool) (x : Nat) (j : Nat) : Prop :=
  ∃ a b, f.val[j]? = some a ∧ t.val[j]? = some b ∧ b.val = x ∧ atB seen.val a.val = true

theorem entered_loop_spec (f t : Slice Usize) (seen : Slice Bool) (x : Usize) (e0 e : Usize)
    (he : e0.val ≤ e.val) (hmiss : ∀ j, e0.val ≤ j → j < e.val → ¬ Hit f t seen x.val j) :
    invariant.entered_loop f t seen x e ⦃ r =>
      r = true ↔ ∃ j, e0.val ≤ j ∧ Hit f t seen x.val j ⦄ := by
  unfold invariant.entered_loop
  apply loop.spec_decr_nat (fun e : Usize => f.val.length - e.val)
    (fun e : Usize => e0.val ≤ e.val ∧ ∀ j, e0.val ≤ j → j < e.val → ¬ Hit f t seen x.val j)
  · intro e ⟨he, hmiss⟩
    unfold invariant.entered_loop.body
    dsimp only
    split
    · rename_i hlt
      split
      · rename_i hlt2
        have h1 : e.val < f.val.length := by scalar_tac
        have h2 : e.val < t.val.length := by scalar_tac
        step as ⟨ a, ha ⟩
        step as ⟨ b, hb ⟩
        split
        · rename_i hbt
          step with at_spec as ⟨ s, hs ⟩
          split
          · rename_i hst
            simp only [WP.spec_ok, true_iff]
            refine ⟨e.val, he, a, b, ?_, ?_, ?_, ?_⟩
            · simp [h1, ha]
            · simp [h2, hb]
            · rw [hbt]
            · rw [← hs]; simpa using hst
          · rename_i hst
            step as ⟨ e1, he1 ⟩
            refine ⟨by scalar_tac, ?_, by scalar_tac⟩
            intro j hj1 hj2
            by_cases hje : j < e.val
            · exact hmiss j hj1 hje
            · have : j = e.val := by scalar_tac
              subst this
              rintro ⟨a', b', ha', hb', hbx, hat⟩
              have : a' = a := by simp [h1] at ha'; rw [ha]; exact ha'.symm
              subst this
              apply hst
              rw [← hs] at hat
              simpa using hat
        · rename_i hbt
          step as ⟨ e1, he1 ⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj1 hj2
          by_cases hje : j < e.val
          · exact hmiss j hj1 hje
          · have : j = e.val := by scalar_tac
            subst this
            rintro ⟨a', b', ha', hb', hbx, hat⟩
            have : b' = b := by simp [h2] at hb'; rw [hb]; exact hb'.symm
            subst this
            exact hbt (UScalar.eq_of_val_eq hbx)
      · rename_i hlt2
        simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_exists, not_and]
        intro j hj hh
        by_cases hje : j < e.val
        · exact hmiss j hj hje hh
        · obtain ⟨a, b, ha, hb, _⟩ := hh
          have : j < t.val.length := by
            refine Classical.byContradiction fun hc => ?_
            have hn := List.getElem?_eq_none (l := t.val) (i := j) (by omega)
            rw [hn] at hb; simp at hb
          scalar_tac
    · rename_i hlt
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_exists, not_and]
      intro j hj hh
      by_cases hje : j < e.val
      · exact hmiss j hj hje hh
      · obtain ⟨a, b, ha, hb, _⟩ := hh
        have : j < f.val.length := by
          refine Classical.byContradiction fun hc => ?_
          have hn := List.getElem?_eq_none (l := f.val) (i := j) (by omega)
          rw [hn] at ha; simp at ha
        scalar_tac
  · exact ⟨he, hmiss⟩

/-- The kernel's `entered`: a change leads to `x` from a reached state
exactly when one of the listed changes does. -/
theorem entered_spec (f t : Slice Usize) (seen : Slice Bool) (x : Usize) :
    invariant.entered f t seen x ⦃ r => r = true ↔ ∃ j, Hit f t seen x.val j ⦄ := by
  unfold invariant.entered
  apply WP.spec_mono (entered_loop_spec f t seen x 0#usize 0#usize (by simp) (by simp))
  intro r hr
  rw [hr]
  simp

/-- A state is in the next round: not blocked, and reached or entered. -/
def Grows (f t : Slice Usize) (seen : Slice Bool) (blocked : Usize) (k : Nat) : Prop :=
  k ≠ blocked.val ∧ (atB seen.val k = true ∨ ∃ j, Hit f t seen k j)

/-- Pushing the bit of position `i` keeps the bits below it and sets its own. -/
theorem push_inv (out out1 : List Bool) (now : Bool) (i : Nat) (F : Nat → Prop)
    (hlen : out.length = i) (hout : ∀ k, k < i → (atB out k = true ↔ F k))
    (hn : now = true ↔ F i) (hv : out1 = out ++ [now]) :
    out1.length = i + 1 ∧ ∀ k, k < i + 1 → (atB out1 k = true ↔ F k) := by
  subst hv
  refine ⟨by simp [hlen], ?_⟩
  intro k hk
  by_cases hki : k < i
  · have : atB (out ++ [now]) k = atB out k := by
      simp [atB, List.getD_eq_getElem?_getD,
        List.getElem?_append_left (by omega : k < out.length)]
    rw [this]; exact hout k hki
  · have : k = i := by omega
    subst this
    have : atB (out ++ [now]) k = now := by simp [atB, List.getD_eq_getElem?_getD, hlen]
    rw [this]; exact hn

/-- A finished list of `n` bits holds exactly the positions below `n` that
`F` holds of. -/
theorem push_done (out : List Bool) (n i : Nat) (F : Nat → Prop) (hi : i = n)
    (hlen : out.length = i) (hout : ∀ k, k < i → (atB out k = true ↔ F k)) :
    out.length = n ∧ ∀ k, atB out k = true ↔ (k < n ∧ F k) := by
  subst hi
  refine ⟨hlen, fun k => ⟨fun hk => ?_, fun ⟨hk, hg⟩ => (hout k hk).mpr hg⟩⟩
  have hkl : k < i := by
    refine Classical.byContradiction fun hc => ?_
    have hn := List.getElem?_eq_none (l := out) (i := k) (by omega)
    simp [atB, List.getD_eq_getElem?_getD, hn] at hk
  exact ⟨hkl, (hout k hkl).mp hk⟩

theorem grow_loop_spec (f t : Slice Usize) (seen : Slice Bool) (blocked : Usize)
    (out : alloc.vec.Vec Bool) (i : Usize) (hi : i.val ≤ seen.val.length)
    (hlen : out.val.length = i.val)
    (hout : ∀ k, k < i.val → (atB out.val k = true ↔ Grows f t seen blocked k)) :
    invariant.grow_loop f t seen blocked out i ⦃ r =>
      r.val.length = seen.val.length ∧
        ∀ k, atB r.val k = true ↔ (k < seen.val.length ∧ Grows f t seen blocked k) ⦄ := by
  unfold invariant.grow_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec Bool × Usize => seen.val.length - p.2.val)
    (fun p : alloc.vec.Vec Bool × Usize => p.2.val ≤ seen.val.length ∧ p.1.val.length = p.2.val ∧
      ∀ k, k < p.2.val → (atB p.1.val k = true ↔ Grows f t seen blocked k))
  · rintro ⟨out, i⟩ ⟨hi, hlen, hout⟩
    unfold invariant.grow_loop.body
    dsimp only at hi hlen hout ⊢
    split
    · rename_i hlt
      have hil : i.val < seen.val.length := by scalar_tac
      step as ⟨ was, hw ⟩
      have hnow : (if i = blocked then ok false
          else if was then ok true else invariant.entered f t seen i) ⦃ now =>
            now = true ↔ Grows f t seen blocked i.val ⦄ := by
        split
        · rename_i hb
          simp only [WP.spec_ok, Bool.false_eq_true, false_iff, Grows]
          intro h; exact h.1 (by rw [hb])
        · rename_i hb
          split
          · rename_i hwas
            simp only [WP.spec_ok, true_iff, Grows]
            refine ⟨fun h => hb (UScalar.eq_of_val_eq h), Or.inl ?_⟩
            have hs : seen.val[i.val] = true := by rw [← hw]; exact hwas
            simp [atB, List.getD_eq_getElem?_getD, hil, hs]
          · rename_i hwas
            apply WP.spec_mono (entered_spec f t seen i)
            intro r hr
            rw [hr, Grows]
            have hat : atB seen.val i.val = false := by
              have hs : seen.val[i.val] = false := by rw [← hw]; simpa using hwas
              simp [atB, List.getD_eq_getElem?_getD, hil, hs]
            constructor
            · intro h; exact ⟨fun h' => hb (UScalar.eq_of_val_eq h'), Or.inr h⟩
            · rintro ⟨_, h | h⟩
              · rw [hat] at h; simp at h
              · exact h
      apply WP.spec_bind hnow
      intro now hn
      have hlen' : out.val.length < Usize.max := by scalar_tac
      apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hlen')
      intro out1 hout1
      apply WP.spec_bind (Usize.add_spec (by scalar_tac))
      intro i' hi'
      simp only [WP.spec_ok]
      have hi1 : i'.val = i.val + 1 := by scalar_tac
      have hv : out1.val = out.val ++ [now] := by rw [hout1]
      obtain ⟨h1, h2⟩ := push_inv out.val out1.val now i.val _ hlen hout hn hv
      exact ⟨by scalar_tac, by omega, by simpa [hi1] using h2, by scalar_tac⟩
    · rename_i hge
      simp only [WP.spec_ok]
      exact push_done out.val seen.val.length i.val _ (by scalar_tac) hlen hout
  · exact ⟨hi, hlen, hout⟩

theorem grow_spec (f t : Slice Usize) (seen : Slice Bool) (blocked : Usize) :
    invariant.grow f t seen blocked ⦃ r =>
      r.val.length = seen.val.length ∧
        ∀ k, atB r.val k = true ↔ (k < seen.val.length ∧ Grows f t seen blocked k) ⦄ := by
  unfold invariant.grow
  apply grow_loop_spec
  · simp
  · simp
  · intro k hk; simp at hk

theorem seed_loop_spec (n x blocked : Usize) (out : alloc.vec.Vec Bool) (i : Usize)
    (hi : i.val ≤ n.val) (hlen : out.val.length = i.val)
    (hout : ∀ k, k < i.val → (atB out.val k = true ↔ k = x.val ∧ k ≠ blocked.val)) :
    invariant.seed_loop n x blocked out i ⦃ r =>
      r.val.length = n.val ∧ ∀ k, atB r.val k = true ↔ (k < n.val ∧ k = x.val ∧ k ≠ blocked.val) ⦄ := by
  unfold invariant.seed_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec Bool × Usize => n.val - p.2.val)
    (fun p : alloc.vec.Vec Bool × Usize => p.2.val ≤ n.val ∧ p.1.val.length = p.2.val ∧
      ∀ k, k < p.2.val → (atB p.1.val k = true ↔ k = x.val ∧ k ≠ blocked.val))
  · rintro ⟨out, i⟩ ⟨hi, hlen, hout⟩
    unfold invariant.seed_loop.body
    dsimp only at hi hlen hout ⊢
    split
    · rename_i hlt
      have hlen' : out.val.length < Usize.max := by scalar_tac
      split
      · rename_i hx
        have hxv : i.val = x.val := by rw [hx]
        have hn : (i != blocked) = true ↔ i.val = x.val ∧ i.val ≠ blocked.val := by
          rw [bne_iff_ne]
          constructor
          · intro h; exact ⟨hxv, fun h' => h (UScalar.eq_of_val_eq h')⟩
          · rintro ⟨_, h⟩ h'; exact h (by rw [h'])
        apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hlen')
        intro out1 hout1
        apply WP.spec_bind (Usize.add_spec (by scalar_tac))
        intro i' hi'
        simp only [WP.spec_ok]
        have hi1 : i'.val = i.val + 1 := by scalar_tac
        have hv : out1.val = out.val ++ [(i != blocked)] := by rw [hout1]
        obtain ⟨h1, h2⟩ := push_inv out.val out1.val (i != blocked) i.val _ hlen hout hn hv
        refine ⟨⟨by scalar_tac, by omega, by simpa [hi1] using h2⟩, by scalar_tac⟩
      · rename_i hx
        have hxv : i.val ≠ x.val := fun h => hx (UScalar.eq_of_val_eq h)
        have hn : (false : Bool) = true ↔ i.val = x.val ∧ i.val ≠ blocked.val := by
          simp [hxv]
        apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hlen')
        intro out1 hout1
        apply WP.spec_bind (Usize.add_spec (by scalar_tac))
        intro i' hi'
        simp only [WP.spec_ok]
        have hi1 : i'.val = i.val + 1 := by scalar_tac
        have hv : out1.val = out.val ++ [false] := by rw [hout1]
        obtain ⟨h1, h2⟩ := push_inv out.val out1.val false i.val _ hlen hout hn hv
        refine ⟨⟨by scalar_tac, by omega, by simpa [hi1] using h2⟩, by scalar_tac⟩
    · rename_i hge
      simp only [WP.spec_ok]
      exact push_done out.val n.val i.val _ (by scalar_tac) hlen hout
  · exact ⟨hi, hlen, hout⟩

theorem seed_spec (n x blocked : Usize) :
    invariant.seed n x blocked ⦃ r =>
      r.val.length = n.val ∧ ∀ k, atB r.val k = true ↔ (k < n.val ∧ k = x.val ∧ k ≠ blocked.val) ⦄ := by
  unfold invariant.seed
  apply seed_loop_spec
  · simp
  · simp
  · intro k hk; simp at hk

theorem can_finish_loop_spec (finals : Slice Bool) (n : Usize) (seen : alloc.vec.Vec Bool)
    (t0 t : Usize) (ht : t.val ≤ n.val) (ht0 : t0.val ≤ t.val)
    (hmiss : ∀ k, t0.val ≤ k → k < t.val → ¬ (atB seen.val k = true ∧ atB finals.val k = true)) :
    invariant.can_finish_loop finals n seen t ⦃ r =>
      r = true ↔ ∃ k, t0.val ≤ k ∧ k < n.val ∧ atB seen.val k = true ∧ atB finals.val k = true ⦄ := by
  unfold invariant.can_finish_loop
  apply loop.spec_decr_nat (fun t : Usize => n.val - t.val)
    (fun t : Usize => t.val ≤ n.val ∧ t0.val ≤ t.val ∧
      ∀ k, t0.val ≤ k → k < t.val → ¬ (atB seen.val k = true ∧ atB finals.val k = true))
  · intro t ⟨ht, ht0, hmiss⟩
    unfold invariant.can_finish_loop.body
    dsimp only
    split
    · rename_i hlt
      have hsv : (alloc.vec.Vec.deref seen).val = seen.val := by
        simp [alloc.vec.Vec.deref, Slice.from_val]
      step with at_spec as ⟨ s, hs ⟩
      rw [hsv] at hs
      split
      · rename_i hseen
        step with at_spec as ⟨ b1, hb1 ⟩
        split
        · rename_i hfin
          simp only [WP.spec_ok, true_iff]
          exact ⟨t.val, ht0, by scalar_tac, by rw [← hs]; simpa using hseen,
            by rw [← hb1]; simpa using hfin⟩
        · rename_i hfin
          step as ⟨ t1, ht1 ⟩
          refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
          intro k hk1 hk2 ⟨h1, h2⟩
          by_cases hkt : k < t.val
          · exact hmiss k hk1 hkt ⟨h1, h2⟩
          · have : k = t.val := by scalar_tac
            subst this
            rw [← hb1] at h2
            exact hfin (by simpa using h2)
      · rename_i hseen
        step as ⟨ t1, ht1 ⟩
        refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
        intro k hk1 hk2 ⟨h1, h2⟩
        by_cases hkt : k < t.val
        · exact hmiss k hk1 hkt ⟨h1, h2⟩
        · have : k = t.val := by scalar_tac
          subst this
          rw [← hs] at h1
          exact hseen (by simpa using h1)
    · rename_i hge
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_exists]
      intro k ⟨hk1, hk2, h1, h2⟩
      exact hmiss k hk1 (by scalar_tac) ⟨h1, h2⟩
  · exact ⟨ht, ht0, hmiss⟩

theorem can_finish_scan_spec (finals : Slice Bool) (n : Usize) (seen : alloc.vec.Vec Bool) :
    invariant.can_finish_loop finals n seen 0#usize ⦃ r =>
      r = true ↔ ∃ k, k < n.val ∧ atB seen.val k = true ∧ atB finals.val k = true ⦄ := by
  apply WP.spec_mono (can_finish_loop_spec finals n seen 0#usize 0#usize (by simp) (by simp)
    (fun k _ hk => by simp at hk))
  intro r hr
  rw [hr]
  simp

/-! ## Never fails (tauten's total shape) -/

theorem reach_loop_total (f t : Slice Usize) (n blocked : Usize) (seen : alloc.vec.Vec Bool)
    (round : Usize) :
    invariant.reach_loop f t n blocked seen round ⦃ _ => True ⦄ := by
  unfold invariant.reach_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec Bool × Usize => n.val - p.2.val)
    (fun _ => True)
  · rintro ⟨seen, round⟩ _
    unfold invariant.reach_loop.body
    dsimp only
    split
    · rename_i hlt
      step with grow_spec as ⟨ s1, hs1 ⟩
      step as ⟨ r1, hr1 ⟩
      scalar_tac
    · simp
  · trivial

/-- `reach` never fails, for any input. -/
theorem reach_total (f t : Slice Usize) (n x blocked : Usize) :
    invariant.reach f t n x blocked ⦃ _ => True ⦄ := by
  unfold invariant.reach
  step with seed_spec as ⟨ s0, hs0 ⟩
  exact reach_loop_total f t n blocked s0 0#usize

/-- `no_path` never fails, for any input. -/
theorem no_path_total (f t : Slice Usize) (n a b : Usize) :
    invariant.no_path f t n a b ⦃ _ => True ⦄ := by
  unfold invariant.no_path
  step with reach_total as ⟨ seen ⟩
  step with at_spec as ⟨ r, hr ⟩

/-- `passes_via` never fails, for any input. -/
theorem passes_via_total (f t : Slice Usize) (n a b z : Usize) :
    invariant.passes_via f t n a b z ⦃ _ => True ⦄ := by
  unfold invariant.passes_via
  step with reach_total as ⟨ seen ⟩
  step with at_spec as ⟨ r, hr ⟩

theorem can_finish_loop_total (finals : Slice Bool) (n : Usize) (seen : alloc.vec.Vec Bool)
    (t : Usize) :
    invariant.can_finish_loop finals n seen t ⦃ _ => True ⦄ := by
  unfold invariant.can_finish_loop
  apply loop.spec_decr_nat (fun t : Usize => n.val - t.val) (fun _ => True)
  · intro t _
    unfold invariant.can_finish_loop.body
    dsimp only
    split
    · rename_i hlt
      step with at_spec as ⟨ s, hs ⟩
      split
      · step with at_spec as ⟨ b1, hb1 ⟩
        split
        · simp
        · step as ⟨ t1, ht1 ⟩
          scalar_tac
      · step as ⟨ t1, ht1 ⟩
        scalar_tac
    · simp
  · trivial

/-- `can_finish` never fails, for any input. -/
theorem can_finish_total (f t : Slice Usize) (finals : Slice Bool) (n a : Usize) :
    invariant.can_finish f t finals n a ⦃ _ => True ⦄ := by
  unfold invariant.can_finish
  step with reach_total as ⟨ seen ⟩
  exact can_finish_loop_total finals n seen 0#usize

end Writfold.Core.Invariant
