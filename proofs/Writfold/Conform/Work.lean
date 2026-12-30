import Calculus.Work
import Extracted.WritfoldCore.Native.Approval.Work
import Writfold.Conform.Approval

/-!
# Work folders (#1292)

`native::approval::work` implements the work folders of `Calculus.Approval`
for every asker, answer, place and folder list.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def workPlaceOf (p : native.approval.work.WorkPlace) : Calculus.Approval.WorkPlace :=
  ⟨p.holds_home, p.holds_tree, p.sign_in, p.tool_root, p.reserved, p.unlooked⟩

def workByOf : native.approval.work.WorkBy → Calculus.Approval.WorkBy
  | .Flag => .flag
  | .Typed => .typed
  | .Box => .box
  | .Project => .project
  | .Call => .call

/-- Which folders may be work folders. -/
theorem approval_workable_implements (p : native.approval.work.WorkPlace) :
    native.approval.work.workable p ⦃ b => b = Calculus.Approval.workable (workPlaceOf p) ⦄ := by
  unfold native.approval.work.workable
  rcases p with ⟨home, tree, sign, root, kept, unlooked⟩
  cases home <;> cases tree <;> cases sign <;> cases root <;> cases kept <;> cases unlooked <;>
    simp [WP.spec_ok, Calculus.Approval.workable, workPlaceOf]

/-- Who makes a work folder, for every asker, answer and place. -/
theorem approval_grants_work_implements (by_ : native.approval.work.WorkBy)
    (a : Option native.approval.Answer) (p : native.approval.work.WorkPlace) :
    native.approval.work.grants_work by_ a p ⦃ b =>
      b = Calculus.Approval.grantsWork (workByOf by_) (a.map approvalAnswerOf)
        (workPlaceOf p) ⦄ := by
  unfold native.approval.work.grants_work
  step with approval_workable_implements as ⟨w, hw⟩
  cases w <;> cases by_ <;> rcases a with _ | x <;> (try cases x) <;>
    simp [WP.spec_ok, Calculus.Approval.grantsWork, workByOf, approvalAnswerOf, ← hw]

/-- Whether one folder is a work folder or lies in one. -/
theorem approval_in_work_implements (granted : Slice (alloc.vec.Vec U64))
    (f : native.approval.Folder) :
    native.approval.work.in_work granted f ⦃ b =>
      b = (!(folderOf f).secret &&
        Calculus.Approval.within (pathsOf granted) (folderOf f).path) ⦄ := by
  unfold native.approval.work.in_work
  dsimp only
  step with approval_within_implements as ⟨held, hh⟩
  have hh' : held = Calculus.Approval.within (pathsOf granted) (folderOf f).path := by
    simpa [alloc.vec.Vec.deref, folderOf] using hh
  cases hs : f.secret <;> simp [WP.spec_ok, folderOf, hs, hh']

private theorem approval_next_index_val (a b : Usize) (h : a.val + b.val ≤ Usize.max) :
    (core.num.Usize.saturating_add a b).val = a.val + b.val := by
  simp only [core.num.Usize.saturating_add, UScalar.saturating_add, UScalar.val]
  rw [BitVec.toNat_ofNat]
  rw [Nat.min_eq_right (by simp only [UScalar.val] at h; scalar_tac)]
  apply Nat.mod_eq_of_lt
  have : a.val + b.val < 2 ^ UScalarTy.Usize.numBits := by scalar_tac
  simpa only [UScalar.val] using this

theorem approval_covers_work_loop_spec (granted : Slice (alloc.vec.Vec U64))
    (asked : Slice native.approval.Folder) :
    native.approval.work.covers_work_loop 0#usize granted asked true ⦃ r =>
      r = (asked.val.map folderOf).all (fun f =>
        !f.secret && Calculus.Approval.within (pathsOf granted) f.path) ⦄ := by
  unfold native.approval.work.covers_work_loop
  apply loop.spec_decr_nat (fun p : Usize × Bool => asked.val.length - p.1.val)
    (fun p : Usize × Bool =>
      (p.2 && ((asked.val.map folderOf).drop p.1.val).all (fun f =>
        !f.secret && Calculus.Approval.within (pathsOf granted) f.path)) =
      (asked.val.map folderOf).all (fun f =>
        !f.secret && Calculus.Approval.within (pathsOf granted) f.path))
  · rintro ⟨i, c⟩ inv
    unfold native.approval.work.covers_work_loop.body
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
      step with approval_in_work_implements as ⟨b, hb⟩
      rw [← List.map_drop, List.drop_eq_getElem_cons hil, hf, List.map_cons, List.all_cons,
        ← hb, List.map_drop] at inv
      have hsat : (core.num.Usize.saturating_add i 1#usize).val = i.val + 1 := by
        have hmax : asked.val.length ≤ Usize.max := asked.property
        rw [approval_next_index_val i 1#usize (by simp; omega)]
        simp
      cases b <;> simp [lift, WP.spec_ok, hsat] <;>
        exact ⟨by simpa using inv, by omega⟩
  · simp

/-- Whether the work folders cover every folder named, for every input. -/
theorem approval_covers_work_implements (granted : Slice (alloc.vec.Vec U64))
    (asked : Slice native.approval.Folder) :
    native.approval.work.covers_work granted asked ⦃ b =>
      b = Calculus.Approval.coversWork (pathsOf granted) (asked.val.map folderOf) ⦄ := by
  unfold native.approval.work.covers_work
  step as ⟨e, he⟩
  cases hem : e
  · have hne : asked.val ≠ [] := by
      intro h; simp_all
    simp only [Bool.false_eq_true, ↓reduceIte]
    apply WP.spec_mono (approval_covers_work_loop_spec granted asked)
    intro r hr
    rw [hr]
    simp [Calculus.Approval.coversWork, hne]
  · have hnil : asked.val = [] := by simpa [he] using hem
    simp [WP.spec_ok, Calculus.Approval.coversWork, hnil]

/-- Whether approving a worktree beside a shown repository covers a target folder (#1313). -/
theorem approval_worktree_covers_implements (answer : Option native.approval.Answer)
    (place : native.approval.work.WorkPlace) (repository new_folder : Slice U64)
    (target : native.approval.Folder) :
    native.approval.work.worktree_covers answer place repository new_folder target ⦃ b =>
      b = Calculus.Approval.worktreeCovers (answer.map approvalAnswerOf) (workPlaceOf place)
        (repository.val.map (·.val)) (new_folder.val.map (·.val)) (folderOf target) ⦄ := by
  unfold native.approval.work.worktree_covers
  step with approval_grants_work_implements as ⟨g, hg⟩
  cases hg' : g
  · have hgf : Calculus.Approval.grantsWork .box (answer.map approvalAnswerOf)
        (workPlaceOf place) = false := by
      simpa [workByOf] using hg.symm.trans hg'
    simp [WP.spec_ok, Calculus.Approval.worktreeCovers, hgf]
  · have hgt : Calculus.Approval.grantsWork .box (answer.map approvalAnswerOf)
        (workPlaceOf place) = true := by
      simpa [workByOf] using hg.symm.trans hg'
    simp only [↓reduceIte]
    step as ⟨e, he⟩
    cases hem : e
    · have hne : new_folder.val ≠ [] := by intro h; simp_all
      have hne' : (new_folder.val.map (·.val)).isEmpty = false := by simp [hne]
      simp only [Bool.false_eq_true, ↓reduceIte]
      cases hsec : target.secret
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step with approval_prefix_implements as ⟨pr, hpr⟩
        cases hpr' : pr
        · simp only [Bool.false_eq_true, ↓reduceIte]
          step with approval_prefix_implements as ⟨pt, hpt⟩
          have hpt' : pt = Calculus.Approval.isPrefix (new_folder.val.map (·.val))
              (folderOf target).path := by
            simpa [alloc.vec.Vec.deref, folderOf] using hpt
          simp [Calculus.Approval.worktreeCovers, hgt, hne', folderOf, hsec,
            ← hpr, hpr', hpt']
        · simp [WP.spec_ok, Calculus.Approval.worktreeCovers, hgt, hne', folderOf, hsec,
            ← hpr, hpr']
      · simp [WP.spec_ok, Calculus.Approval.worktreeCovers, folderOf, hsec]
    · have hnil : new_folder.val = [] := by simpa [he] using hem
      simp [WP.spec_ok, Calculus.Approval.worktreeCovers, hnil]

end Writfold.Core.Conform
