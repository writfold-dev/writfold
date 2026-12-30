import Calculus.Kept
import Extracted.WritfoldCore.Native.Approval.Kept
import Writfold.Conform.Work

/-!
# Kept folders (#1314)

`native::approval::kept` implements the kept folders of `Calculus.Approval`
for every source, operator presence, tree, place, answer and folder list.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def keptByOf : native.approval.kept.KeptBy → Calculus.Approval.KeptBy
  | .Operator => .operator
  | .Project => .project
  | .Child => .child
  | .Absent => .absent

def keptFolderOf (k : native.approval.kept.KeptFolder) : Calculus.Approval.KeptFolder :=
  ⟨k.tree.val.map (·.val), k.path.val.map (·.val), k.write⟩

/-- Whether two paths are equal and non-empty. -/
theorem approval_same_path_implements (a b : Slice U64) :
    native.approval.kept.same_path a b ⦃ r =>
      r = Calculus.Approval.samePath (a.val.map (·.val)) (b.val.map (·.val)) ⦄ := by
  unfold native.approval.kept.same_path
  step as ⟨e, he⟩
  cases hem : e
  · have hne : a.val ≠ [] := by
      intro h; simp_all
    simp only [Bool.false_eq_true, ↓reduceIte]
    have hne' : (a.val.map (·.val)).isEmpty = false := by simp [hne]
    by_cases hlen : a.val.length = b.val.length
    · have heq : Slice.len a = Slice.len b :=
        UScalar.eq_of_val_eq (by simpa [Slice.len_val] using hlen)
      have hneq : (Slice.len a != Slice.len b) = false := by simp [heq]
      simp only [hneq, Bool.false_eq_true, ↓reduceIte]
      step with approval_prefix_implements as ⟨p, hp⟩
      simp [Calculus.Approval.samePath, hne', hlen, hp]
    · have hneq : (Slice.len a != Slice.len b) = true := by
        simp only [bne_iff_ne, ne_eq]
        intro eq
        apply hlen
        have := congrArg UScalar.val eq
        simpa [Slice.len_val] using this
      simp [WP.spec_ok, hneq, Calculus.Approval.samePath, hne', hlen]
  · have hnil : a.val = [] := by simpa [he] using hem
    simp [WP.spec_ok, Calculus.Approval.samePath, hnil]

/-- Which folders may be kept. -/
theorem approval_keepable_implements (p : native.approval.work.WorkPlace) (write : Bool) :
    native.approval.kept.keepable p write ⦃ b =>
      b = Calculus.Approval.keepable (workPlaceOf p) write ⦄ := by
  unfold native.approval.kept.keepable
  rcases p with ⟨home, tree, sign, root, res, unl⟩
  cases home <;> cases tree <;> cases sign <;> cases root <;> cases res <;> cases unl <;>
    cases write <;> simp [WP.spec_ok, Calculus.Approval.keepable, workPlaceOf]

/-- Who may keep a folder at the box. -/
theorem approval_keeps_folder_implements (by_ : native.approval.kept.KeptBy)
    (a : Option native.approval.Answer) (p : native.approval.work.WorkPlace) (write : Bool) :
    native.approval.kept.keeps_folder by_ a p write ⦃ b =>
      b = Calculus.Approval.keepsFolder (keptByOf by_) (a.map approvalAnswerOf)
        (workPlaceOf p) write ⦄ := by
  unfold native.approval.kept.keeps_folder
  step with approval_keepable_implements as ⟨k, hk⟩
  cases k <;> cases by_ <;> rcases a with _ | x <;> (try cases x) <;>
    simp [WP.spec_ok, Calculus.Approval.keepsFolder, keptByOf, approvalAnswerOf, ← hk]

/-- Whether a kept folder entry applies in this tree and sitting. -/
theorem approval_kept_applies_implements (by_ : native.approval.kept.KeptBy) (present : Bool)
    (kept_tree session_tree : Slice U64) :
    native.approval.kept.kept_applies by_ present kept_tree session_tree ⦃ b =>
      b = Calculus.Approval.keptApplies (keptByOf by_) present
        (kept_tree.val.map (·.val)) (session_tree.val.map (·.val)) ⦄ := by
  unfold native.approval.kept.kept_applies
  cases present
  · simp [WP.spec_ok, Calculus.Approval.keptApplies]
  · cases by_
    · simp only [↓reduceIte]
      step with approval_same_path_implements as ⟨s, hs⟩
      simp [Calculus.Approval.keptApplies, keptByOf, hs]
    · simp [WP.spec_ok, Calculus.Approval.keptApplies, keptByOf]
    · simp [WP.spec_ok, Calculus.Approval.keptApplies, keptByOf]
    · simp [WP.spec_ok, Calculus.Approval.keptApplies, keptByOf]

/-- Whether one folder is covered by a kept folder. -/
theorem approval_in_kept_implements (kept : native.approval.kept.KeptFolder)
    (f : native.approval.Folder) :
    native.approval.kept.in_kept kept f ⦃ b =>
      b = (!(folderOf f).secret &&
        ((keptFolderOf kept).write || Calculus.Approval.grantable (folderOf f)) &&
        Calculus.Approval.within [(keptFolderOf kept).path] (folderOf f).path) ⦄ := by
  unfold native.approval.kept.in_kept
  cases hs : f.secret
  · simp only [Bool.false_eq_true, ↓reduceIte]
    cases hw : kept.write
    · simp only [Bool.false_eq_true, ↓reduceIte]
      step with approval_grantable_implements as ⟨g, hg⟩
      cases hg' : g
      · have hgf : Calculus.Approval.grantable (folderOf f) = false := by rw [← hg, hg']
        simp only [WP.spec_ok, hgf, Bool.false_eq_true, ↓reduceIte]
        simp [keptFolderOf, hw]
      · have hgt : Calculus.Approval.grantable (folderOf f) = true := by rw [← hg, hg']
        simp only [↓reduceIte]
        step as ⟨e, he⟩
        cases hem : e
        · have hne : kept.path.val ≠ [] := by
            intro h; simp_all [alloc.vec.Vec.deref]
          simp only [Bool.false_eq_true, ↓reduceIte]
          step with approval_prefix_implements as ⟨p, hp⟩
          have hp' : p = Calculus.Approval.isPrefix (kept.path.val.map (·.val)) (f.path.val.map (·.val)) := by
            simpa [alloc.vec.Vec.deref] using hp
          have hne' : (kept.path.val.map (·.val)).isEmpty = false := by simp [hne]
          simp only [hgt, Bool.or_true, Bool.and_true]
          simp [folderOf, keptFolderOf, Calculus.Approval.within, hs, hne', hp']
        · have hnil : kept.path.val = [] := by simpa [he, alloc.vec.Vec.deref] using hem
          simp [WP.spec_ok, folderOf, keptFolderOf, Calculus.Approval.within, hs, hw, hnil]
    · simp only [↓reduceIte]
      step as ⟨e, he⟩
      cases hem : e
      · have hne : kept.path.val ≠ [] := by
          intro h; simp_all [alloc.vec.Vec.deref]
        simp only [Bool.false_eq_true, ↓reduceIte]
        step with approval_prefix_implements as ⟨p, hp⟩
        have hp' : p = Calculus.Approval.isPrefix (kept.path.val.map (·.val)) (f.path.val.map (·.val)) := by
          simpa [alloc.vec.Vec.deref] using hp
        have hne' : (kept.path.val.map (·.val)).isEmpty = false := by simp [hne]
        simp [folderOf, keptFolderOf, Calculus.Approval.within, hs, hw, hne', hp']
      · have hnil : kept.path.val = [] := by simpa [he, alloc.vec.Vec.deref] using hem
        simp [WP.spec_ok, folderOf, keptFolderOf, Calculus.Approval.within, hs, hw, hnil]
  · simp [WP.spec_ok, folderOf, hs]

private theorem approval_kept_next_index_val (a b : Usize) (h : a.val + b.val ≤ Usize.max) :
    (core.num.Usize.saturating_add a b).val = a.val + b.val := by
  simp only [core.num.Usize.saturating_add, UScalar.saturating_add, UScalar.val]
  rw [BitVec.toNat_ofNat]
  rw [Nat.min_eq_right (by simp only [UScalar.val] at h; scalar_tac)]
  apply Nat.mod_eq_of_lt
  have : a.val + b.val < 2 ^ UScalarTy.Usize.numBits := by scalar_tac
  simpa only [UScalar.val] using this

theorem approval_covers_kept_loop_spec (v v1 : alloc.vec.Vec U64) (bw : Bool)
    (asked : Slice native.approval.Folder) :
    native.approval.kept.covers_kept_loop 0#usize v v1 bw asked true ⦃ r =>
      r = (asked.val.map folderOf).all (fun f =>
        !f.secret && (bw || Calculus.Approval.grantable f) &&
        Calculus.Approval.within [v1.val.map (·.val)] f.path) ⦄ := by
  unfold native.approval.kept.covers_kept_loop
  apply loop.spec_decr_nat (fun p : Usize × Bool => asked.val.length - p.1.val)
    (fun p : Usize × Bool =>
      (p.2 && ((asked.val.map folderOf).drop p.1.val).all (fun f =>
        !f.secret && (bw || Calculus.Approval.grantable f) &&
        Calculus.Approval.within [v1.val.map (·.val)] f.path)) =
      (asked.val.map folderOf).all (fun f =>
        !f.secret && (bw || Calculus.Approval.grantable f) &&
        Calculus.Approval.within [v1.val.map (·.val)] f.path))
  · rintro ⟨i, c⟩ inv
    unfold native.approval.kept.covers_kept_loop.body
    dsimp only at inv ⊢
    have hg : core.slice.Slice.get (core.slice.index.SliceIndexUsizeSlice
        native.approval.Folder) asked i = ok asked.val[i.val]? := by
      simp [core.slice.Slice.get, core.slice.index.Usize.get]
    rw [hg]
    cases ho : asked.val[i.val]? with
    | none =>
      have hlen : asked.val.length ≤ i.val := List.getElem?_eq_none_iff.mp ho
      rw [List.drop_of_length_le (by simpa using hlen)] at inv
      simpa [WP.spec_ok] using inv
    | some f =>
      obtain ⟨hil, hf⟩ := List.getElem?_eq_some_iff.mp ho
      step with approval_in_kept_implements as ⟨b, hb⟩
      have hb' : b = (!(folderOf f).secret &&
          (bw || Calculus.Approval.grantable (folderOf f)) &&
          Calculus.Approval.within [v1.val.map (·.val)] (folderOf f).path) := by
        simpa [keptFolderOf] using hb
      rw [← List.map_drop, List.drop_eq_getElem_cons hil, hf, List.map_cons, List.all_cons,
        ← hb', List.map_drop] at inv
      have hsat : (core.num.Usize.saturating_add i 1#usize).val = i.val + 1 := by
        have hmax : asked.val.length ≤ Usize.max := asked.property
        rw [approval_kept_next_index_val i 1#usize (by simp; omega)]
        simp
      cases b <;> simp [lift, WP.spec_ok, hsat] <;>
        exact ⟨by simpa using inv, by omega⟩
  · simp

/-- Whether a kept folder covers every folder named, for every input. -/
theorem approval_covers_kept_implements (by_ : native.approval.kept.KeptBy) (present : Bool)
    (session_tree : Slice U64) (kept : native.approval.kept.KeptFolder)
    (asked : Slice native.approval.Folder) :
    native.approval.kept.covers_kept by_ present session_tree kept asked ⦃ b =>
      b = Calculus.Approval.coversKept (keptByOf by_) present
        (session_tree.val.map (·.val)) (keptFolderOf kept) (asked.val.map folderOf) ⦄ := by
  unfold native.approval.kept.covers_kept
  dsimp only
  step with approval_kept_applies_implements as ⟨ap, hap⟩
  have hap' : ap = Calculus.Approval.keptApplies (keptByOf by_) present
      (keptFolderOf kept).tree (session_tree.val.map (·.val)) := by
    simpa [alloc.vec.Vec.deref, keptFolderOf] using hap
  cases hap'' : ap
  · simp [WP.spec_ok, Calculus.Approval.coversKept, ← hap', hap'']
  · simp only [↓reduceIte]
    step as ⟨e, he⟩
    cases hem : e
    · have hne : asked.val ≠ [] := by
        intro h; simp_all
      simp only [Bool.false_eq_true, ↓reduceIte]
      apply WP.spec_mono (approval_covers_kept_loop_spec kept.tree kept.path kept.write asked)
      intro r hr
      have hapt : Calculus.Approval.keptApplies (keptByOf by_) present (keptFolderOf kept).tree
          (session_tree.val.map (·.val)) = true := by rw [← hap', hap'']
      rw [hr]
      simp only [Calculus.Approval.coversKept, hapt, Bool.true_and]
      simp [keptFolderOf, hne]
    · have hnil : asked.val = [] := by simpa [he] using hem
      simp [WP.spec_ok, Calculus.Approval.coversKept, hnil]

end Writfold.Core.Conform
