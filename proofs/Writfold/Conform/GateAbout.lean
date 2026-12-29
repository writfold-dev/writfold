import Calculus.GateAbout
import Extracted.WritfoldCore.Gate.RunAbout
import Writfold.Bytes
import Writfold.Gate

/-!
# What a gate run is about (#1214)

Links `writfold_core::gate::run_about::{same, bound, has_file, fresh,
has_digest, withdrawn, answer}` to `Calculus.GateAbout`.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def aboutFileOf (fd : gate.run_about.FileDigest) : Calculus.GateAbout.FileDigest U8 :=
  ⟨fd.name.val, fd.digest.val⟩

def aboutSubjectOf (s : gate.run_about.Subject) : Calculus.GateAbout.Subject :=
  ⟨s.met, s.withdrawn⟩

def aboutAnswerOf : gate.run_about.Answer → Calculus.GateAbout.Answer
  | .Met => .met
  | .Unmet i => .unmet i.val
  | .NoneYet => .noneYet
  | .AllWithdrawn => .allWithdrawn

theorem gate_about_same_implements (rec_ want : Slice U8) :
    gate.run_about.same rec_ want ⦃ b =>
      b = Calculus.GateAbout.same rec_.val want.val ⦄ := by
  unfold gate.run_about.same
  step as ⟨b1, hb1⟩
  cases b1 with
  | true =>
    have hr : rec_.val = [] := List.eq_nil_of_length_eq_zero (by scalar_tac)
    simp [WP.spec_ok, Calculus.GateAbout.same, hr]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    have hr : rec_.val ≠ [] := by
      intro h; have hlen : rec_.val.length = 0 := by rw [h]; rfl
      scalar_tac
    step as ⟨b2, hb2⟩
    cases b2 with
    | true =>
      have hw : want.val = [] := List.eq_nil_of_length_eq_zero (by scalar_tac)
      simp [WP.spec_ok, Calculus.GateAbout.same, hw]
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      have hw : want.val ≠ [] := by
        intro h; have hlen : want.val.length = 0 := by rw [h]; rfl
        scalar_tac
      step with Core.same_spec as ⟨eq, heq⟩
      simp only [WP.spec_ok, Calculus.GateAbout.same]
      have hre : rec_.val.isEmpty = false := by
        cases h : rec_.val with
        | nil => exact absurd h hr
        | cons _ _ => rfl
      have hwe : want.val.isEmpty = false := by
        cases h : want.val with
        | nil => exact absurd h hw
        | cons _ _ => rfl
      simp [hre, hwe]
      cases eq <;> simp_all

theorem gate_about_bound_implements (sr ss dec : Bool) (rec_ want : Slice U8) (intact : Bool) :
    gate.run_about.bound sr ss dec rec_ want intact ⦃ b =>
      b = Calculus.GateAbout.aboutBound sr ss dec rec_.val want.val intact ⦄ := by
  unfold gate.run_about.bound
  step with Core.Gate.bound_spec as ⟨gb, hgb⟩
  cases gb with
  | false =>
    have hgb' : (sr && ss && intact) = false := by
      cases sr <;> cases ss <;> cases intact <;> simp at hgb ⊢
    simp [WP.spec_ok, Calculus.GateAbout.aboutBound, hgb']
  | true =>
    have hgb' : (sr && ss && intact) = true := by
      cases sr <;> cases ss <;> cases intact <;> simp at hgb ⊢
    cases dec with
    | true =>
      simp only [↓reduceIte]
      apply WP.spec_mono (gate_about_same_implements rec_ want)
      intro b hb
      simp [hb, Calculus.GateAbout.aboutBound, hgb']
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      step as ⟨emp, hemp⟩
      simp only [WP.spec_ok, Calculus.GateAbout.aboutBound, hgb', Bool.true_and,
        Bool.false_eq_true, ↓reduceIte]
      cases emp with
      | true =>
        have : rec_.val = [] := List.eq_nil_of_length_eq_zero (by scalar_tac)
        simp [this]
      | false =>
        have hne : rec_.val ≠ [] := by
          intro h; have hlen : rec_.val.length = 0 := by rw [h]; rfl
          scalar_tac
        cases h : rec_.val with
        | nil => exact absurd h hne
        | cons _ _ => rfl

theorem gate_about_has_file_loop_spec (rec_ : Slice gate.run_about.FileDigest)
    (nm : U32) (dig : Slice U8) (i : Usize) (hi : i.val ≤ rec_.val.length)
    (hpre : ∀ j (hj : j < i.val) (hj' : j < rec_.val.length),
      !(decide (rec_.val[j].name.val = nm.val) && decide (rec_.val[j].digest.val = dig.val)) = true) :
    gate.run_about.has_file_loop rec_ nm dig i ⦃ b =>
      b = (rec_.val.map aboutFileOf).any
        (fun r => decide (r.name = nm.val) && decide (r.digest = dig.val)) ⦄ := by
  unfold gate.run_about.has_file_loop
  apply loop.spec_decr_nat (fun i : Usize => rec_.val.length - i.val)
    (fun i : Usize => i.val ≤ rec_.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < rec_.val.length),
        !(decide (rec_.val[j].name.val = nm.val) && decide (rec_.val[j].digest.val = dig.val)) = true)
  · intro k ⟨hk, hpk⟩
    unfold gate.run_about.has_file_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < rec_.val.length := by scalar_tac
      step as ⟨fd, hfd⟩
      split
      · rename_i hnm
        step with Core.same_spec as ⟨eq, heq⟩
        cases eq with
        | true =>
          simp only [↓reduceIte, WP.spec_ok]
          have hd : fd.digest.val = dig.val := by
            simpa [alloc.vec.Vec.deref, Slice.from_val] using heq.mp rfl
          have hmem : aboutFileOf fd ∈ rec_.val.map aboutFileOf :=
            List.mem_map.mpr ⟨fd, by rw [hfd]; exact List.getElem_mem hkl, rfl⟩
          exact (List.any_eq_true.mpr ⟨aboutFileOf fd, hmem, by
            simp [aboutFileOf, hnm, hd]⟩).symm
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          have hd : fd.digest.val ≠ dig.val := by
            intro h; have := heq.mpr (by simpa [alloc.vec.Vec.deref, Slice.from_val] using h); simp at this
          step as ⟨k', hk'⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'
          by_cases hjk : j < k.val
          · exact hpk j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hfd]; simp [hd]
      · rename_i hnm
        have hnm' : fd.name.val ≠ nm.val := by intro h; apply hnm; scalar_tac
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hfd]; simp [hnm']
    · rename_i hge
      simp only [WP.spec_ok]
      have hlen : k.val = rec_.val.length := by scalar_tac
      cases ha : (rec_.val.map aboutFileOf).any
          (fun r => decide (r.name = nm.val) && decide (r.digest = dig.val))
      · rfl
      · rw [List.any_eq_true] at ha
        obtain ⟨r, hr, hmatch⟩ := ha
        obtain ⟨fd, hfd, rfl⟩ := List.mem_map.mp hr
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hfd
        have hbad := hpk j (by omega) hj
        simp only [aboutFileOf, Bool.and_eq_true] at hmatch
        have h1 := of_decide_eq_true hmatch.1
        have h2 := of_decide_eq_true hmatch.2
        simp [h1, h2] at hbad
  · exact ⟨hi, hpre⟩

theorem gate_about_has_file_implements (rec_ : Slice gate.run_about.FileDigest)
    (nm : U32) (dig : Slice U8) :
    gate.run_about.has_file rec_ nm dig ⦃ b =>
      b = Calculus.GateAbout.hasFile (rec_.val.map aboutFileOf) nm.val dig.val ⦄ := by
  unfold gate.run_about.has_file
  step as ⟨emp, hemp⟩
  cases emp with
  | true =>
    have : dig.val = [] := List.eq_nil_of_length_eq_zero (by scalar_tac)
    simp [WP.spec_ok, Calculus.GateAbout.hasFile, this]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    have hne : dig.val ≠ [] := by
      intro h; have hlen : dig.val.length = 0 := by rw [h]; rfl
      scalar_tac
    have hne' : dig.val.isEmpty = false := by
      cases h : dig.val with
      | nil => exact absurd h hne
      | cons _ _ => rfl
    apply WP.spec_mono (gate_about_has_file_loop_spec rec_ nm dig 0#usize (by simp)
      (by intro j hj; simp at hj))
    intro b hb
    simp [hb, Calculus.GateAbout.hasFile, hne']

theorem gate_about_fresh_loop_spec (rec_ asked : Slice gate.run_about.FileDigest)
    (i : Usize) (hi : i.val ≤ asked.val.length)
    (hpre : ∀ j (hj : j < i.val) (hj' : j < asked.val.length),
      Calculus.GateAbout.hasFile (rec_.val.map aboutFileOf)
        asked.val[j].name.val asked.val[j].digest.val = true) :
    gate.run_about.fresh_loop rec_ asked i ⦃ b =>
      b = Calculus.GateAbout.fresh (rec_.val.map aboutFileOf) (asked.val.map aboutFileOf) ⦄ := by
  unfold gate.run_about.fresh_loop
  apply loop.spec_decr_nat (fun i : Usize => asked.val.length - i.val)
    (fun i : Usize => i.val ≤ asked.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < asked.val.length),
        Calculus.GateAbout.hasFile (rec_.val.map aboutFileOf)
          asked.val[j].name.val asked.val[j].digest.val = true)
  · intro k ⟨hk, hpk⟩
    unfold gate.run_about.fresh_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < asked.val.length := by scalar_tac
      step as ⟨fd, hfd⟩
      step with gate_about_has_file_implements as ⟨b, hb⟩
      have hb' : b = Calculus.GateAbout.hasFile (rec_.val.map aboutFileOf) fd.name.val fd.digest.val := by
        simpa [alloc.vec.Vec.deref, Slice.from_val] using hb
      cases b with
      | true =>
        simp only [↓reduceIte]
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hfd]; exact hb'.symm
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, Calculus.GateAbout.fresh]
        cases ha : (asked.val.map aboutFileOf).all
            (fun g => Calculus.GateAbout.hasFile (rec_.val.map aboutFileOf) g.name g.digest)
        · rfl
        · rw [List.all_eq_true] at ha
          have hmem : aboutFileOf fd ∈ asked.val.map aboutFileOf :=
            List.mem_map.mpr ⟨fd, by rw [hfd]; exact List.getElem_mem hkl, rfl⟩
          have h1 := ha _ hmem
          simp only [aboutFileOf] at h1
          rw [← hb'] at h1; cases h1
    · rename_i hge
      simp only [WP.spec_ok, Calculus.GateAbout.fresh]
      have hlen : k.val = asked.val.length := by scalar_tac
      symm
      rw [List.all_eq_true]
      intro g hg
      obtain ⟨fd, hfd, rfl⟩ := List.mem_map.mp hg
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hfd
      exact hpk j (by omega) hj
  · exact ⟨hi, hpre⟩

theorem gate_about_fresh_implements (rec_ asked : Slice gate.run_about.FileDigest) :
    gate.run_about.fresh rec_ asked ⦃ b =>
      b = Calculus.GateAbout.fresh (rec_.val.map aboutFileOf) (asked.val.map aboutFileOf) ⦄ :=
  gate_about_fresh_loop_spec rec_ asked 0#usize (by simp) (by intro j hj; simp at hj)

theorem gate_about_has_digest_loop_spec (seen : Slice (alloc.vec.Vec U8)) (dig : Slice U8)
    (i : Usize) (hi : i.val ≤ seen.val.length)
    (hpre : ∀ j (hj : j < i.val) (hj' : j < seen.val.length), seen.val[j].val ≠ dig.val) :
    gate.run_about.has_digest_loop seen dig i ⦃ b =>
      b = Calculus.GateAbout.hasDigest (seen.val.map (·.val)) dig.val ⦄ := by
  unfold gate.run_about.has_digest_loop
  apply loop.spec_decr_nat (fun i : Usize => seen.val.length - i.val)
    (fun i : Usize => i.val ≤ seen.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < seen.val.length), seen.val[j].val ≠ dig.val)
  · intro k ⟨hk, hpk⟩
    unfold gate.run_about.has_digest_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < seen.val.length := by scalar_tac
      step as ⟨v, hv⟩
      step with Core.same_spec as ⟨eq, heq⟩
      cases eq with
      | true =>
        simp only [↓reduceIte, WP.spec_ok, Calculus.GateAbout.hasDigest]
        have hd : v.val = dig.val := by
          simpa [alloc.vec.Vec.deref, Slice.from_val] using heq.mp rfl
        exact (List.any_eq_true.mpr ⟨v.val,
          List.mem_map.mpr ⟨v, by rw [hv]; exact List.getElem_mem hkl, rfl⟩,
          by simp [hd]⟩).symm
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        have hd : v.val ≠ dig.val := by
          intro h; have := heq.mpr (by simpa [alloc.vec.Vec.deref, Slice.from_val] using h); simp at this
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hv]; exact hd
    · rename_i hge
      simp only [WP.spec_ok, Calculus.GateAbout.hasDigest]
      have hlen : k.val = seen.val.length := by scalar_tac
      cases ha : (seen.val.map (·.val)).any (fun s => decide (s = dig.val))
      · rfl
      · rw [List.any_eq_true] at ha
        obtain ⟨s, hs, heq⟩ := ha
        obtain ⟨v, hv, rfl⟩ := List.mem_map.mp hs
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hv
        exact absurd (of_decide_eq_true heq) (hpk j (by omega) hj)
  · exact ⟨hi, hpre⟩

theorem gate_about_has_digest_implements (seen : Slice (alloc.vec.Vec U8)) (dig : Slice U8) :
    gate.run_about.has_digest seen dig ⦃ b =>
      b = Calculus.GateAbout.hasDigest (seen.val.map (·.val)) dig.val ⦄ :=
  gate_about_has_digest_loop_spec seen dig 0#usize (by simp) (by intro j hj; simp at hj)

theorem gate_about_withdrawn_loop_spec (seen receipts : Slice (alloc.vec.Vec U8))
    (i : Usize) (hi : i.val ≤ receipts.val.length)
    (hpre : ∀ j (hj : j < i.val) (hj' : j < receipts.val.length),
      Calculus.GateAbout.hasDigest (seen.val.map (·.val)) receipts.val[j].val = true) :
    gate.run_about.withdrawn_loop seen receipts i ⦃ b =>
      b = (receipts.val.map (·.val)).all
        (fun r => Calculus.GateAbout.hasDigest (seen.val.map (·.val)) r) ⦄ := by
  unfold gate.run_about.withdrawn_loop
  apply loop.spec_decr_nat (fun i : Usize => receipts.val.length - i.val)
    (fun i : Usize => i.val ≤ receipts.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < receipts.val.length),
        Calculus.GateAbout.hasDigest (seen.val.map (·.val)) receipts.val[j].val = true)
  · intro k ⟨hk, hpk⟩
    unfold gate.run_about.withdrawn_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < receipts.val.length := by scalar_tac
      step as ⟨v, hv⟩
      step with gate_about_has_digest_implements as ⟨b, hb⟩
      have hb' : b = Calculus.GateAbout.hasDigest (seen.val.map (·.val)) v.val := by
        simpa [alloc.vec.Vec.deref, Slice.from_val] using hb
      cases b with
      | true =>
        simp only [↓reduceIte]
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hv]; exact hb'.symm
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
        cases ha : (receipts.val.map (·.val)).all
            (fun r => Calculus.GateAbout.hasDigest (seen.val.map (·.val)) r)
        · rfl
        · rw [List.all_eq_true] at ha
          have h1 := ha v.val (List.mem_map.mpr ⟨v, by rw [hv]; exact List.getElem_mem hkl, rfl⟩)
          rw [← hb'] at h1; cases h1
    · rename_i hge
      simp only [WP.spec_ok]
      have hlen : k.val = receipts.val.length := by scalar_tac
      symm
      rw [List.all_eq_true]
      intro r hr
      obtain ⟨v, hv, rfl⟩ := List.mem_map.mp hr
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hv
      exact hpk j (by omega) hj
  · exact ⟨hi, hpre⟩

theorem gate_about_withdrawn_implements (sr ss : Bool) (rec_ want : Slice U8) (intact : Bool)
    (seen receipts : Slice (alloc.vec.Vec U8)) :
    gate.run_about.withdrawn sr ss rec_ want intact seen receipts ⦃ b =>
      b = Calculus.GateAbout.withdrawn sr ss rec_.val want.val intact
        (seen.val.map (·.val)) (receipts.val.map (·.val)) ⦄ := by
  unfold gate.run_about.withdrawn
  step with gate_about_bound_implements as ⟨b, hb⟩
  cases b with
  | false =>
    simp [WP.spec_ok, Calculus.GateAbout.withdrawn, ← hb]
  | true =>
    apply WP.spec_mono (gate_about_withdrawn_loop_spec seen receipts 0#usize (by simp)
      (by intro j hj; simp at hj))
    intro r hr
    simp [hr, Calculus.GateAbout.withdrawn, ← hb]

theorem gate_about_answer_loop_spec (subs : Slice gate.run_about.Subject)
    (anyAct : Bool) (i : Usize) (hi : i.val ≤ subs.val.length) (hne : subs.val ≠ [])
    (hpost : ∀ j (hj1 : i.val ≤ j) (hj2 : j < subs.val.length),
      subs.val[j].withdrawn = true ∨ subs.val[j].met = true)
    (hany : anyAct = true ↔ ∃ j, ∃ hj1 : i.val ≤ j, ∃ hj2 : j < subs.val.length,
      subs.val[j].withdrawn = false) :
    gate.run_about.answer_loop subs anyAct i ⦃ a =>
      aboutAnswerOf a = Calculus.GateAbout.answer none (subs.val.map aboutSubjectOf) ⦄ := by
  unfold gate.run_about.answer_loop
  apply loop.spec_decr_nat (fun x : Bool × Usize => x.2.val)
    (fun x : Bool × Usize => x.2.val ≤ subs.val.length ∧
      (∀ j (hj1 : x.2.val ≤ j) (hj2 : j < subs.val.length),
        subs.val[j].withdrawn = true ∨ subs.val[j].met = true) ∧
      (x.1 = true ↔ ∃ j, ∃ hj1 : x.2.val ≤ j, ∃ hj2 : j < subs.val.length,
        subs.val[j].withdrawn = false))
  · rintro ⟨act, k⟩ ⟨hk, hp, ha⟩
    dsimp only at hk hp ha
    unfold gate.run_about.answer_loop.body
    dsimp only
    split
    · rename_i hgt
      step as ⟨k', hk'⟩
      have hk1 : k'.val = k.val - 1 := by scalar_tac
      have hklt : k'.val < subs.val.length := by omega
      step as ⟨s, hs⟩
      rcases s with ⟨m, w⟩
      cases w with
      | true =>
        simp only [↓reduceIte, WP.spec_ok]
        refine ⟨by omega, ?_, ?_, by omega⟩
        · intro j hj1 hj2
          by_cases hjk : k.val ≤ j
          · exact hp j hjk hj2
          · have : j = k'.val := by omega
            subst this; rw [← hs]; exact Or.inl rfl
        · rw [ha]
          constructor
          · rintro ⟨j, hj1, hj2, hnw⟩; exact ⟨j, by omega, hj2, hnw⟩
          · rintro ⟨j, hj1, hj2, hnw⟩
            by_cases hjk : k.val ≤ j
            · exact ⟨j, hjk, hj2, hnw⟩
            · have : j = k'.val := by omega
              subst this; rw [← hs] at hnw; simp at hnw
      | false =>
        cases m with
        | true =>
          simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
          refine ⟨by omega, ?_, ?_, by omega⟩
          · intro j hj1 hj2
            by_cases hjk : k.val ≤ j
            · exact hp j hjk hj2
            · have : j = k'.val := by omega
              subst this; rw [← hs]; exact Or.inr rfl
          · simp only [true_iff]
            exact ⟨k'.val, Nat.le_refl _, hklt, by rw [← hs]⟩
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, aboutAnswerOf]
          symm
          apply (Calculus.GateAbout.unmet_is_named (subs.val.map aboutSubjectOf) k'.val).mpr
          refine ⟨by simp [hklt], by simp [← hs, aboutSubjectOf], by simp [← hs, aboutSubjectOf], ?_⟩
          intro j hj1 hj2
          have hj2' : j < subs.val.length := by simpa using hj2
          simp only [List.getElem_map, aboutSubjectOf]
          exact hp j (by omega) hj2'
    · rename_i hle
      have hk0 : k.val = 0 := by scalar_tac
      cases act with
      | true =>
        simp only [↓reduceIte, WP.spec_ok, aboutAnswerOf]
        obtain ⟨j, _, hj2, hnw⟩ := ha.mp rfl
        symm
        apply (Calculus.GateAbout.unnamed_met_needs_every_subject (subs.val.map aboutSubjectOf)).mpr
        refine ⟨⟨aboutSubjectOf subs.val[j],
            List.mem_map.mpr ⟨subs.val[j], List.getElem_mem hj2, rfl⟩,
            by simp [aboutSubjectOf, hnw]⟩, ?_⟩
        intro s hs hsnw
        obtain ⟨r, hr, rfl⟩ := List.mem_map.mp hs
        obtain ⟨j', hj', rfl⟩ := List.getElem_of_mem hr
        cases hp j' (by omega) hj' with
        | inl hw => simp [aboutSubjectOf, hw] at hsnw
        | inr hm => simp [aboutSubjectOf, hm]
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, aboutAnswerOf]
        symm
        have hallw : ∀ s ∈ subs.val.map aboutSubjectOf, s.withdrawn = true := by
          intro s hs
          obtain ⟨r, hr, rfl⟩ := List.mem_map.mp hs
          obtain ⟨j', hj', rfl⟩ := List.getElem_of_mem hr
          cases hw : subs.val[j'].withdrawn with
          | true => simp [aboutSubjectOf, hw]
          | false =>
            have hbad := ha.mpr ⟨j', by omega, hj', hw⟩
            cases hbad
        have hne' : subs.val.map aboutSubjectOf ≠ [] := by
          intro h; apply hne; exact List.eq_nil_of_map_eq_nil h
        exact (Calculus.GateAbout.nothing_asked_says_why _ hallw).2 hne'
  · exact ⟨hi, hpost, hany⟩

theorem gate_about_answer_implements (named : Option Usize)
    (subs : Slice gate.run_about.Subject) :
    gate.run_about.answer named subs ⦃ a =>
      aboutAnswerOf a = Calculus.GateAbout.answer (named.map (·.val))
        (subs.val.map aboutSubjectOf) ⦄ := by
  unfold gate.run_about.answer
  cases named with
  | none =>
    step as ⟨emp, hemp⟩
    cases emp with
    | true =>
      have hnil : subs.val = [] := List.eq_nil_of_length_eq_zero (by scalar_tac)
      simp [WP.spec_ok, aboutAnswerOf, Calculus.GateAbout.answer, hnil]
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      have hne : subs.val ≠ [] := by
        intro h; have hlen : subs.val.length = 0 := by rw [h]; rfl
        scalar_tac
      exact gate_about_answer_loop_spec subs false (Slice.len subs) (by scalar_tac) hne
        (by intro j hj1 hj2; scalar_tac)
        (by simp; intro j hj1 hj2; scalar_tac)
  | some i =>
    dsimp only
    split
    · rename_i hge
      have hge' : (subs.val.map aboutSubjectOf).length ≤ i.val := by simp; scalar_tac
      simp [WP.spec_ok, aboutAnswerOf, Calculus.GateAbout.answer, List.getElem?_eq_none hge']
    · rename_i hlt
      have hlt' : i.val < subs.val.length := by scalar_tac
      have hltm : i.val < (subs.val.map aboutSubjectOf).length := by simp [hlt']
      step as ⟨s, hs⟩
      cases hm : s.met <;>
        simp [WP.spec_ok, aboutAnswerOf, Calculus.GateAbout.answer,
          List.getElem?_eq_getElem hltm, ← hs, aboutSubjectOf, hm]

end Writfold.Core.Conform
