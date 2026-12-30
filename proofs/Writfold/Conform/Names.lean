import Calculus.Names
import Extracted.WritfoldCore.Native.Names

/-!
# Agent address slugs and unique suffix assignment (#1844)

`native::names::{is_slug, has_suffix, next_suffix}` implement `Calculus.Names`.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

private theorem is_slug_loop0_implements (bytes : Slice U8) (k : Usize)
    (hk : k.val ≤ bytes.val.length) :
    native.names.is_slug_loop0 bytes k ⦃ res =>
      res = ((bytes.val.drop k.val).map (·.val)).all Calculus.Names.isSlugRest ⦄ := by
  unfold native.names.is_slug_loop0
  apply loop.spec_decr_nat
    (fun i : Usize => bytes.val.length - i.val)
    (fun i : Usize => i.val ≤ bytes.val.length ∧
      ((bytes.val.drop k.val).map (·.val)).all Calculus.Names.isSlugRest =
      ((bytes.val.drop i.val).map (·.val)).all Calculus.Names.isSlugRest)
  · intro i ⟨hi, hinv⟩
    unfold native.names.is_slug_loop0.body
    dsimp only
    split
    · rename_i hlt
      have hilt : i.val < bytes.val.length := by scalar_tac
      have hdrop : bytes.val.drop i.val = bytes.val[i.val] :: bytes.val.drop (i.val + 1) :=
        List.drop_eq_getElem_cons hilt
      step as ⟨b, hb⟩
      have hbranch :
          (if 97#u8 ≤ b then
            if b ≤ 122#u8 then (do let i2 ← i + 1#usize; ok (ControlFlow.cont i2))
            else if 48#u8 ≤ b then
              if b ≤ 57#u8 then (do let i2 ← i + 1#usize; ok (ControlFlow.cont i2))
              else if b != 45#u8 then ok (ControlFlow.done false)
              else (do let i2 ← i + 1#usize; ok (ControlFlow.cont i2))
            else if b != 45#u8 then ok (ControlFlow.done false)
            else (do let i2 ← i + 1#usize; ok (ControlFlow.cont i2))
          else if 48#u8 ≤ b then
            if b ≤ 57#u8 then (do let i2 ← i + 1#usize; ok (ControlFlow.cont i2))
            else if b != 45#u8 then ok (ControlFlow.done false)
            else (do let i2 ← i + 1#usize; ok (ControlFlow.cont i2))
          else if b != 45#u8 then ok (ControlFlow.done false)
          else (do let i2 ← i + 1#usize; ok (ControlFlow.cont i2))) =
          (if Calculus.Names.isSlugRest b.val then
            (do let i2 ← i + 1#usize; ok (ControlFlow.cont i2))
          else ok (ControlFlow.done false)) := by
        by_cases h1 : 97#u8 ≤ b
        · have ha : 97 ≤ b.val := by scalar_tac
          by_cases h2 : b ≤ 122#u8
          · have hb2 : b.val ≤ 122 := by scalar_tac
            have hok : Calculus.Names.isSlugRest b.val = true := by
              simp [Calculus.Names.isSlugRest, Calculus.Names.isSlugStart, ha, hb2]
            simp [h1, h2, hok]
          · have hb2 : ¬ b.val ≤ 122 := by scalar_tac
            have h57 : ¬ b ≤ 57#u8 := by scalar_tac
            have h57' : ¬ b.val ≤ 57 := by omega
            have h45 : b.val ≠ 45 := by omega
            have hne45 : (b != 45#u8) = true := by
              simp only [bne_iff_ne, ne_eq]; intro e; exact h45 (by simp [e])
            have hbad : Calculus.Names.isSlugRest b.val = false := by
              simp [Calculus.Names.isSlugRest, Calculus.Names.isSlugStart, hb2, h57', h45]
            by_cases h3 : 48#u8 ≤ b <;> simp [h1, h2, h3, h57, hne45, hbad]
        · have ha : ¬ 97 ≤ b.val := by scalar_tac
          by_cases h3 : 48#u8 ≤ b
          · have hc : 48 ≤ b.val := by scalar_tac
            by_cases h4 : b ≤ 57#u8
            · have hd : b.val ≤ 57 := by scalar_tac
              have hok : Calculus.Names.isSlugRest b.val = true := by
                simp [Calculus.Names.isSlugRest, Calculus.Names.isSlugStart, hc, hd]
              simp [h1, h3, h4, hok]
            · have hd : ¬ b.val ≤ 57 := by scalar_tac
              have h45 : b.val ≠ 45 := by omega
              have hne45 : (b != 45#u8) = true := by
                simp only [bne_iff_ne, ne_eq]; intro e; exact h45 (by simp [e])
              have hbad : Calculus.Names.isSlugRest b.val = false := by
                simp [Calculus.Names.isSlugRest, Calculus.Names.isSlugStart, ha, hd, h45]
              simp [h1, h3, h4, hne45, hbad]
          · have hc : ¬ 48 ≤ b.val := by scalar_tac
            by_cases h45 : b.val = 45
            · have heq45 : b = 45#u8 := UScalar.eq_of_val_eq (by simpa using h45)
              have hne45 : (b != 45#u8) = false := by simp [heq45]
              have hok : Calculus.Names.isSlugRest b.val = true := by
                simp [Calculus.Names.isSlugRest, h45]
              simp [h1, h3, hne45, hok]
            · have hne45 : (b != 45#u8) = true := by
                simp only [bne_iff_ne, ne_eq]; intro e; exact h45 (by simp [e])
              have hbad : Calculus.Names.isSlugRest b.val = false := by
                simp [Calculus.Names.isSlugRest, Calculus.Names.isSlugStart, ha, hc, h45]
              simp [h1, h3, hne45, hbad]
      rw [hbranch]
      cases hrest : Calculus.Names.isSlugRest b.val with
      | true =>
        simp only [ite_true]
        step as ⟨i', hi'⟩
        have hiv : i'.val = i.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        rw [hinv, hdrop, List.map_cons, List.all_cons, ← hb, hrest, Bool.true_and, hiv]
      | false =>
        simp only [Bool.false_eq_true, ite_false, WP.spec_ok]
        rw [hinv, hdrop, List.map_cons, List.all_cons, ← hb, hrest, Bool.false_and]
    · rename_i hge
      have hieq : i.val = bytes.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [hinv, List.drop_eq_nil_of_le (by omega)]
      rfl
  · exact ⟨hk, rfl⟩

private theorem is_slug_loop1_eq : native.names.is_slug_loop1 = native.names.is_slug_loop0 := rfl
private theorem is_slug_loop2_eq : native.names.is_slug_loop2 = native.names.is_slug_loop0 := rfl

theorem is_slug_implements (bytes : Slice U8) :
    native.names.is_slug bytes ⦃ res =>
      res = Calculus.Names.isSlug (bytes.val.map (·.val)) ⦄ := by
  unfold native.names.is_slug
  step with core.slice.Slice.is_empty_spec as ⟨empty, hempty⟩
  cases empty with
  | true =>
    simp only [ite_true, WP.spec_ok]
    have hnil : bytes.val = [] := by
      have h0 : bytes.val.length = 0 := by simpa [Slice.length] using hempty.symm
      exact List.length_eq_zero_iff.mp h0
    simp [hnil, Calculus.Names.isSlug]
  | false =>
    simp only [Bool.false_eq_true, ite_false]
    have hne : bytes.val ≠ [] := by
      intro h
      have h0 : bytes.val.length = 0 := by simp [h]
      have : false = true := by simp [Slice.length, h0] at hempty
      cases this
    cases hlist : bytes.val with
    | nil => exact absurd hlist hne
    | cons first rest =>
      have hlen_pos : 0 < bytes.val.length := by simp [hlist]
      split
      · rename_i hgt
        simp only [WP.spec_ok]
        have hgt' : Calculus.Names.maxSlug < bytes.val.length := by
          unfold native.names.MAX_SLUG at hgt
          unfold Calculus.Names.maxSlug
          scalar_tac
        have hnot : ¬ (rest.length + 1 ≤ Calculus.Names.maxSlug) := by
          simp [hlist] at hgt'; omega
        simp [Calculus.Names.isSlug, hnot]
      · rename_i hle
        have hle' : bytes.val.length ≤ Calculus.Names.maxSlug := by
          unfold native.names.MAX_SLUG at hle
          unfold Calculus.Names.maxSlug
          scalar_tac
        have hle_cons : rest.length + 1 ≤ Calculus.Names.maxSlug := by
          simp [hlist] at hle'; omega
        step as ⟨b0, hb0⟩
        have hb0_eq : b0 = first := by
          have : bytes.val[0]'hlen_pos = first := by simp [hlist]
          exact hb0.trans this
        have hdrop1 : bytes.val.drop 1 = rest := by simp [hlist]
        have hloop_goal (hfok : Calculus.Names.isSlugStart b0.val = true) :
            native.names.is_slug_loop0 bytes 1#usize ⦃ res =>
              res = Calculus.Names.isSlug (first.val :: rest.map (·.val)) ⦄ := by
          step with is_slug_loop0_implements bytes 1#usize (by scalar_tac) as ⟨res, hres⟩
          rw [hres]
          simp [Calculus.Names.isSlug, hle_cons, ← hb0_eq, hfok, hdrop1]
        by_cases h1 : 97#u8 ≤ b0
        · have ha : 97 ≤ b0.val := by scalar_tac
          simp only [h1, ite_true]
          by_cases h2 : b0 ≤ 122#u8
          · have hb2 : b0.val ≤ 122 := by scalar_tac
            simp only [h2, ite_true]
            exact hloop_goal (by simp [Calculus.Names.isSlugStart, ha, hb2])
          · have hb2 : ¬ b0.val ≤ 122 := by scalar_tac
            have h57 : ¬ b0 ≤ 57#u8 := by scalar_tac
            have h57' : ¬ b0.val ≤ 57 := by omega
            simp only [h2, ite_false]
            by_cases h3 : 48#u8 ≤ b0
            · simp only [h3, ite_true, h57, ite_false, WP.spec_ok]
              simp [Calculus.Names.isSlug, Calculus.Names.isSlugStart, ← hb0_eq, hb2, h57']
            · simp only [h3, ite_false, WP.spec_ok]
              simp [Calculus.Names.isSlug, Calculus.Names.isSlugStart, ← hb0_eq, hb2, h57']
        · have ha : ¬ 97 ≤ b0.val := by scalar_tac
          simp only [h1, ite_false]
          by_cases h3 : 48#u8 ≤ b0
          · have hc : 48 ≤ b0.val := by scalar_tac
            simp only [h3, ite_true]
            by_cases h4 : b0 ≤ 57#u8
            · have hd : b0.val ≤ 57 := by scalar_tac
              simp only [h4, ite_true, is_slug_loop2_eq]
              exact hloop_goal (by simp [Calculus.Names.isSlugStart, hc, hd])
            · have hd : ¬ b0.val ≤ 57 := by scalar_tac
              simp only [h4, ite_false, WP.spec_ok]
              simp [Calculus.Names.isSlug, Calculus.Names.isSlugStart, ← hb0_eq, ha, hd]
          · have hc : ¬ 48 ≤ b0.val := by scalar_tac
            simp only [h3, ite_false, WP.spec_ok]
            simp [Calculus.Names.isSlug, Calculus.Names.isSlugStart, ← hb0_eq, ha, hc]

theorem has_suffix_implements (taken : Slice U32) (cand : U32) :
    native.names.has_suffix taken cand ⦃ res =>
      res = Calculus.Names.hasSuffix (taken.val.map (·.val)) cand.val ⦄ := by
  unfold native.names.has_suffix native.names.has_suffix_loop
  apply loop.spec_decr_nat
    (fun i : Usize => taken.val.length - i.val)
    (fun i : Usize => i.val ≤ taken.val.length ∧
      Calculus.Names.hasSuffix (taken.val.map (·.val)) cand.val =
      Calculus.Names.hasSuffix ((taken.val.drop i.val).map (·.val)) cand.val)
  · intro i ⟨hi, hinv⟩
    unfold native.names.has_suffix_loop.body
    dsimp only
    split
    · rename_i hlt
      have hilt : i.val < taken.val.length := by scalar_tac
      have hdrop : taken.val.drop i.val = taken.val[i.val] :: taken.val.drop (i.val + 1) :=
        List.drop_eq_getElem_cons hilt
      step as ⟨x, hx⟩
      split
      · rename_i heq
        simp only [WP.spec_ok]
        have hxv : x.val = cand.val := by simp [heq]
        rw [hinv, hdrop, List.map_cons]
        simp [Calculus.Names.hasSuffix, ← hx, hxv]
      · rename_i hne
        have hxv : x.val ≠ cand.val := fun e => hne (UScalar.eq_of_val_eq e)
        step as ⟨i', hi'⟩
        have hiv : i'.val = i.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        rw [hinv, hdrop, List.map_cons, hiv]
        simp [Calculus.Names.hasSuffix, ← hx, hxv]
    · rename_i hge
      have hieq : i.val = taken.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [hinv, List.drop_eq_nil_of_le (by omega)]
      simp [Calculus.Names.hasSuffix]
  · exact ⟨Nat.zero_le _, by simp⟩

private theorem u32_sat_add_one_val (c : U32) (h : c.val + 1 ≤ U32.max) :
    (core.num.U32.saturating_add c 1#u32).val = c.val + 1 := by
  have h1 : (1#u32 : U32).val = 1 := rfl
  simp only [core.num.U32.saturating_add, UScalar.saturating_add, UScalar.val]
  simp only [UScalar.val] at h h1
  rw [h1, BitVec.toNat_ofNat]
  rw [Nat.min_eq_right (by simpa [U32.max] using h)]
  apply Nat.mod_eq_of_lt
  have : c.val + 1 < 2 ^ UScalarTy.U32.numBits := by scalar_tac
  simpa only [UScalar.val] using this

theorem next_suffix_implements (taken : Slice U32)
    (hbound : taken.val.length + 1 ≤ U32.max) :
    native.names.next_suffix taken ⦃ res =>
      res.val = Calculus.Names.nextSuffix (taken.val.map (·.val)) ⦄ := by
  unfold native.names.next_suffix native.names.next_suffix_loop
  apply loop.spec_decr_nat
    (fun q : U32 × Usize => taken.val.length - q.2.val)
    (fun q : U32 × Usize =>
      q.2.val ≤ taken.val.length ∧
      q.1.val + (taken.val.length - q.2.val) ≤ U32.max ∧
      Calculus.Names.nextSuffixFrom (taken.val.map (·.val)) q.1.val (taken.val.length - q.2.val) =
      Calculus.Names.nextSuffix (taken.val.map (·.val)))
  · rintro ⟨cand, step_i⟩ ⟨hstep, hcap, hinv⟩
    dsimp only at hstep hcap hinv
    unfold native.names.next_suffix_loop.body
    dsimp only
    split
    · rename_i hlt
      have hslt : step_i.val < taken.val.length := by scalar_tac
      have hrem : taken.val.length - step_i.val = (taken.val.length - (step_i.val + 1)) + 1 := by
        omega
      step with has_suffix_implements taken cand as ⟨found, hfound⟩
      cases found with
      | true =>
        simp only [ite_true, lift, bind_ok]
        step as ⟨step', hstep'⟩
        have hsv : step'.val = step_i.val + 1 := by scalar_tac
        have hcand1 : (core.num.U32.saturating_add cand 1#u32).val = cand.val + 1 :=
          u32_sat_add_one_val cand (by omega)
        refine ⟨by omega, by omega, ?_, by omega⟩
        rw [← hinv, hrem]
        simp [Calculus.Names.nextSuffixFrom, ← hfound, hcand1, hsv]
      | false =>
        simp only [Bool.false_eq_true, ite_false, WP.spec_ok]
        rw [← hinv, hrem]
        simp [Calculus.Names.nextSuffixFrom, ← hfound]
    · rename_i hge
      have hseq : step_i.val = taken.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [← hinv, hseq, Nat.sub_self]
      rfl
  · refine ⟨Nat.zero_le _, by scalar_tac, ?_⟩
    have h1 : (1#u32 : U32).val = 1 := rfl
    have h0 : (0#usize : Usize).val = 0 := rfl
    simp [h1, h0, Calculus.Names.nextSuffix]

end Writfold.Core.Conform
