import Extracted.WritfoldCore.Miss
import Extracted.WritfoldCore.Miss.Types
import Extracted.WritfoldCore.Types

/-!
# A reported lookup miss as an alias proposal (#22, law R)

Theorems over the Aeneas translation of `writfold_core::miss`
(RFC `docs/rfcs/2026-11-21-reviewed-lookup-misses.md`). The caller reports
a phrase and the record it meant; the phrase is looked up again and
`propose` decides whether the pair is a miss an alias would fix; `accept`
decides whether an accepted proposal writes its alias.

- `found_spec`: `found` is membership in the first `FIRST` hits.
- `proposal_only_after_miss`: an offer implies the target was not among
  the first five actual hits.
- `no_proposal_when_phrase_names_another`: no offer for a phrase that
  already resolves exactly, to one record or several.
- `offer_iff`: an offer exactly for an eligible target missing from the
  first five hits of a phrase that resolves to nothing.
- `apply_iff`: an accepted proposal writes only for an unclaimed phrase,
  still offered by `propose`, on the target unchanged since it was proposed.
- `retry_iff`: it is already applied exactly when the phrase names the
  target alone through this alias; any other owner refuses.

The two theorems about the first five unfold `miss.FIRST` themselves, so a
kernel that looks at fewer (or more) rows breaks them, not only a lemma.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Miss

theorem found_loop_spec (hs : Slice U32) (t : U32) (i : Usize) (hi : i.val ≤ hs.val.length)
    (hno : ∀ j (hj : j < hs.val.length), j < i.val → hs.val[j] ≠ t) :
    miss.found_loop hs t i ⦃ b => b = true ↔ t ∈ hs.val.take miss.FIRST.val ⦄ := by
  unfold miss.found_loop
  apply loop.spec_decr_nat (fun i : Usize => hs.val.length - i.val)
    (fun i : Usize => i.val ≤ hs.val.length ∧
      ∀ j (hj : j < hs.val.length), j < i.val → hs.val[j] ≠ t)
  · intro i ⟨hi, hno⟩
    unfold miss.found_loop.body
    dsimp only
    split
    · rename_i hlt
      split
      · rename_i h5
        step as ⟨ x, hx ⟩
        split
        · rename_i heq
          simp only [WP.spec_ok, true_iff]
          rw [List.mem_iff_getElem]
          refine ⟨i.val, ?_, ?_⟩
          · simp only [List.length_take]; scalar_tac
          · rw [List.getElem_take, ← heq, hx]
        · rename_i hne
          step as ⟨ i3, hi3 ⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hji
          by_cases hje : j = i.val
          · subst hje; rw [← hx]; exact hne
          · exact hno j hj (by scalar_tac)
      · rename_i h5
        simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
        intro hm
        obtain ⟨j, hj, he⟩ := List.getElem_of_mem hm
        simp only [List.length_take] at hj
        rw [List.getElem_take] at he
        exact hno j (by omega) (by scalar_tac) he
    · rename_i hge
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
      intro hm
      obtain ⟨j, hj, he⟩ := List.getElem_of_mem hm
      simp only [List.length_take] at hj
      rw [List.getElem_take] at he
      exact hno j (by omega) (by scalar_tac) he
  · exact ⟨hi, hno⟩

theorem found_spec (hs : Slice U32) (t : U32) :
    miss.found hs t ⦃ b => b = true ↔ t ∈ hs.val.take miss.FIRST.val ⦄ := by
  unfold miss.found
  exact found_loop_spec hs t 0#usize (by simp) (fun j _ hj => by simp at hj)

theorem proposal_only_after_miss (hs : Slice U32) (t : U32) (e : Bool) (x : Usize) :
    miss.propose hs t e x ⦃ o => o = miss.Offer.Offer → t ∉ hs.val.take 5 ⦄ := by
  have h5 : miss.FIRST.val = 5 := by unfold miss.FIRST; rfl
  unfold miss.propose
  split
  · simp
  · step with found_spec as ⟨ b, hb ⟩
    rw [h5] at hb
    split
    · simp
    · rename_i hnb
      have hm : t ∉ hs.val.take 5 := fun hm => hnb (hb.mpr hm)
      (try split) <;> simp [hm]

theorem no_proposal_when_phrase_names_another (hs : Slice U32) (t : U32) (e : Bool) (x : Usize)
    (hx : 0 < x.val) :
    miss.propose hs t e x ⦃ o => o ≠ miss.Offer.Offer ⦄ := by
  unfold miss.propose
  split
  · simp
  · rename_i h
    exfalso
    exact h (by scalar_tac)

theorem offer_iff (hs : Slice U32) (t : U32) (e : Bool) (x : Usize) :
    miss.propose hs t e x ⦃ o =>
      o = miss.Offer.Offer ↔ (e = true ∧ x.val = 0 ∧ t ∉ hs.val.take 5) ⦄ := by
  have h5 : miss.FIRST.val = 5 := by unfold miss.FIRST; rfl
  unfold miss.propose
  split
  · rename_i h
    have : x.val ≠ 0 := by scalar_tac
    simp [this]
  · rename_i h
    have hz : x.val = 0 := by scalar_tac
    step with found_spec as ⟨ b, hb ⟩
    rw [h5] at hb
    split
    · rename_i hbt
      have hm : t ∈ hs.val.take 5 := hb.mp hbt
      simp [hm]
    · rename_i hnb
      have hm : t ∉ hs.val.take 5 := fun hm => hnb (hb.mpr hm)
      split
      · rename_i he; simp [he, hz, hm]
      · rename_i he; simp [he]

theorem apply_iff (w : miss.Owner) (n p : Bool) :
    miss.accept w n p ⦃ a =>
      a = miss.Accept.Apply ↔ (w = miss.Owner.Nobody ∧ n = true ∧ p = true) ⦄ := by
  unfold miss.accept
  cases w <;> cases n <;> cases p <;> simp

theorem retry_iff (w : miss.Owner) (n p : Bool) :
    miss.accept w n p ⦃ a => a = miss.Accept.AlreadyApplied ↔ w = miss.Owner.This ⦄ := by
  unfold miss.accept
  cases w <;> cases n <;> cases p <;> simp

end Writfold.Core.Miss
