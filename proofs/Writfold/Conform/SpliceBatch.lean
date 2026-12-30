import Calculus.Splice
import Extracted.WritfoldCore.Native.Splice.Batch
import Writfold.Conform.Splice

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def madeOf : native.splice.batch.Made → Calculus.Splice.Made U8
  | .Created v => .created v.val
  | .Exists => .exists_

/-- A create is the calculus's: never over a file, and exactly `after`. -/
theorem create_implements (present : Bool) (after : Slice U8) :
    native.splice.batch.create present after ⦃ r =>
      madeOf r = Calculus.Splice.create present after.val ⦄ := by
  unfold native.splice.batch.create
  cases present
  · simp only [Bool.false_eq_true, ite_false]
    step with splice_copy_spec as ⟨v, hv⟩
    simp only [madeOf, Calculus.Splice.create, Bool.false_eq_true, ite_false, hv]
    simp
  · simp [WP.spec_ok, madeOf, Calculus.Splice.create]

def steppedOf : native.splice.batch.Stepped → Calculus.Splice.Stepped U8
  | .Done t => .done t.val
  | .Balked b => .balked (balkOf b)

theorem splice_deref_val (v : alloc.vec.Vec U8) : (alloc.vec.Vec.deref v).val = v.val := by
  simp [alloc.vec.Vec.deref]

theorem splice_sat_sub_val (a b : Usize) :
    (core.num.Usize.saturating_sub a b).val = a.val - b.val := by
  simp only [core.num.Usize.saturating_sub, UScalar.saturating_sub, UScalar.val]
  simp only [Nat.zero_max]
  rw [BitVec.toNat_ofNat]
  apply Nat.mod_eq_of_lt
  have : a.val < 2 ^ UScalarTy.Usize.numBits := by scalar_tac
  simp only [UScalar.val] at this
  omega

theorem splice_sat_add_val (a b : Usize) (h : a.val + b.val ≤ Usize.max) :
    (core.num.Usize.saturating_add a b).val = a.val + b.val := by
  simp only [core.num.Usize.saturating_add, UScalar.saturating_add, UScalar.val]
  rw [BitVec.toNat_ofNat]
  rw [Nat.min_eq_right (by simp only [UScalar.val] at h; scalar_tac)]
  apply Nat.mod_eq_of_lt
  have : a.val + b.val < 2 ^ UScalarTy.Usize.numBits := by scalar_tac
  simpa only [UScalar.val] using this

theorem batch_step_spec (text : Slice U8) (edit : native.splice.batch.Replace) :
    native.splice.batch.step text edit ⦃ r =>
      steppedOf r = Calculus.Splice.stepOne Usize.max text.val
        edit.before.val edit.after.val ⦄ := by
  unfold native.splice.batch.step Calculus.Splice.stepOne
  step as ⟨b, hb⟩
  have hbl : (b = true) ↔ edit.before.val = [] := by
    rw [← List.length_eq_zero_iff]
    simpa [alloc.vec.Vec.length] using (Iff.of_eq hb)
  split
  · rename_i hbt
    have : edit.before.val = [] := hbl.mp hbt
    simp [WP.spec_ok, steppedOf, balkOf, this]
  · rename_i hbf
    have hbne : edit.before.val ≠ [] := fun h => hbf (hbl.mpr h)
    simp only [hbne, ite_false]
    have htl : text.val.length ≤ Usize.max := by scalar_tac
    simp only [lift]
    have hm := splice_sat_sub_val core.num.Usize.MAX (Slice.len text)
    generalize core.num.Usize.saturating_sub core.num.Usize.MAX (Slice.len text) = m at hm ⊢
    simp only [bind_ok]
    have hmax : core.num.Usize.MAX.val = Usize.max := UScalar.ofNatCore_val_eq _
    have hlen0 : edit.after.len.val = edit.after.val.length := alloc.vec.Vec.len_val _
    by_cases hgt : edit.after.len > m
    · have : edit.after.val.length > Usize.max - text.val.length := by scalar_tac
      simp [WP.spec_ok, steppedOf, balkOf, hgt, this]
    · have hfit : ¬ edit.after.val.length > Usize.max - text.val.length := by scalar_tac
      rw [if_neg hgt]
      simp only [hfit, ite_false]
      step with splice_locate_spec as ⟨f, hf⟩
      rw [splice_deref_val] at hf
      cases f with
      | Absent => simp [foundOf] at hf; simp [WP.spec_ok, steppedOf, balkOf, hf]
      | Many =>
        obtain ⟨a, b, rest, hab⟩ := hf
        simp [WP.spec_ok, steppedOf, balkOf, hab]
      | One at0 =>
        simp only [foundOf] at hf
        have hm' : at0.val ∈ Calculus.Splice.hits text.val edit.before.val := by rw [hf]; simp
        have ⟨⟨hfits, _⟩, _⟩ := Calculus.Splice.mem_hits.mp hm'
        have hblen : edit.before.len.val = edit.before.val.length := alloc.vec.Vec.len_val _
        have hal : (alloc.vec.Vec.deref edit.after).val.length = edit.after.val.length := by
          rw [splice_deref_val]
        have hlen : edit.after.len.val = edit.after.val.length := alloc.vec.Vec.len_val _
        step with splice_copy_spec as ⟨head, hhead⟩
        have hl1 : head.val.length = at0.val := by rw [hhead]; simp; scalar_tac
        step with splice_copy_spec as ⟨mid, hmid⟩
        rw [splice_deref_val] at hmid
        have hl2 : mid.val.length = at0.val + edit.after.val.length := by
          rw [hmid]; simp; scalar_tac
        have he := splice_sat_add_val at0 edit.before.len
          (by simp only [alloc.vec.Vec.len] at hblen ⊢; scalar_tac)
        generalize core.num.Usize.saturating_add at0 edit.before.len = e at he ⊢
        have hel : e.val = at0.val + edit.before.val.length := by
          simp only [alloc.vec.Vec.len] at he; scalar_tac
        have hcap_nt : mid.val.length + (text.val.length - e.val) ≤ Usize.max := by scalar_tac
        apply WP.spec_bind (splice_copy_spec mid text e (Slice.len text) hcap_nt)
        intro nt hnt
        have hslen : text.len.val = text.val.length := by simp [Slice.len]
        have hT : nt.val = text.val.take at0.val ++ edit.after.val ++
            text.val.drop (at0.val + edit.before.val.length) := by
          rw [hnt, hmid, hhead, ← hel]
          have h3 : text.len.val - e.val = (text.val.drop e.val).length := by
            simp only [List.length_drop]; scalar_tac
          rw [h3, List.take_length]
          simp [hlen, alloc.vec.Vec.new]
        simp [WP.spec_ok, steppedOf, hf, hT]

def replacePairsOf (es : List native.splice.batch.Replace) : List (List U8 × List U8) :=
  es.map (fun e => (e.before.val, e.after.val))

def editedOf : native.splice.batch.Edited → Calculus.Splice.Batch U8
  | .Applied t => .applied t.val
  | .Refused b n => .refused (balkOf b) n.val

/-- The loop is the calculus's `run` from where it stands. -/
theorem apply_all_loop_spec (edits : Slice native.splice.batch.Replace)
    (bytes : alloc.vec.Vec U8) (n : Usize) (T : Calculus.Splice.Batch U8)
    (hn : n.val ≤ edits.val.length)
    (hT : Calculus.Splice.run Usize.max ((replacePairsOf edits.val).drop n.val) n.val bytes.val
      = T) :
    native.splice.batch.apply_all_loop edits bytes n ⦃ r => editedOf r = T ⦄ := by
  unfold native.splice.batch.apply_all_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec U8 × Usize => edits.val.length - p.2.val)
    (fun p : alloc.vec.Vec U8 × Usize => p.2.val ≤ edits.val.length ∧
      Calculus.Splice.run Usize.max ((replacePairsOf edits.val).drop p.2.val) p.2.val p.1.val
        = T)
  · rintro ⟨bytes, n⟩ ⟨hn, hT⟩
    unfold native.splice.batch.apply_all_loop.body
    dsimp only at hn hT ⊢
    split
    · rename_i hlt
      have hnl : n.val < edits.val.length := by scalar_tac
      step as ⟨r, hr⟩
      step with batch_step_spec as ⟨st, hst⟩
      have hlen : n.val < (replacePairsOf edits.val).length := by
        simp [replacePairsOf]; exact hnl
      have hdrop : (replacePairsOf edits.val).drop n.val =
          (r.before.val, r.after.val) :: (replacePairsOf edits.val).drop (n.val + 1) := by
        rw [List.drop_eq_getElem_cons hlen]
        congr 1
        simp [replacePairsOf, hr]
      rw [hdrop] at hT
      rw [splice_deref_val] at hst
      cases st with
      | Done nt =>
        simp only [steppedOf] at hst
        simp only [Calculus.Splice.run] at hT
        rw [← hst] at hT
        simp only at hT
        step as ⟨n1, hn1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        have : n1.val = n.val + 1 := by scalar_tac
        rw [this]; exact hT
      | Balked why =>
        simp only [steppedOf] at hst
        simp only [Calculus.Splice.run] at hT
        rw [← hst] at hT
        simp only [WP.spec_ok, editedOf]
        exact hT
    · rename_i hge
      have hd : (replacePairsOf edits.val).drop n.val = [] := by
        apply List.drop_of_length_le; simp [replacePairsOf]; scalar_tac
      rw [hd] at hT
      simp only [Calculus.Splice.run] at hT
      simp only [WP.spec_ok, editedOf]
      exact hT
  · exact ⟨hn, hT⟩

/-- The batch kernel implements the calculus at the host's bound, for every
text, replacements, view, digest and generation. -/
theorem apply_all_implements (text : Slice U8)
    (edits : Slice native.splice.batch.Replace) (view : native.splice.View)
    (now : Slice U8) (g : U64) :
    native.splice.batch.apply_all text edits view now g ⦃ r =>
      editedOf r = Calculus.Splice.applyAll Usize.max text.val
        (replacePairsOf edits.val) (viewOf view) now.val g.val ⦄ := by
  unfold native.splice.batch.apply_all
  step with splice_current_spec as ⟨o, ho⟩
  unfold Calculus.Splice.applyAll
  cases o with
  | some why =>
    simp only [Option.map_some] at ho
    simp [← ho, WP.spec_ok, editedOf]
  | none =>
    simp only [Option.map_none] at ho
    simp only [← ho]
    step with core.slice.Slice.is_empty_spec as ⟨e, he⟩
    split
    · rename_i hemp
      have : edits.val = [] := by
        have h0 : edits.val.length = 0 := by simpa [Slice.length, hemp] using he.symm
        exact List.length_eq_zero_iff.mp h0
      simp [WP.spec_ok, editedOf, balkOf, replacePairsOf, this]
    · rename_i hemp
      have hne : edits.val ≠ [] := by
        intro h'; apply hemp; simpa [Slice.length, h'] using he
      have hne' : replacePairsOf edits.val ≠ [] := by simpa [replacePairsOf] using hne
      simp only [hne', ite_false]
      have hcap : text.val.length ≤ Usize.max := by scalar_tac
      step with splice_copy_spec as ⟨bytes, hbytes⟩
      apply apply_all_loop_spec
      · simp
      · simp [hbytes]

end Writfold.Core.Conform
