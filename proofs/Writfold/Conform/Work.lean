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
  ⟨p.holds_home, p.holds_tree, p.sign_in, p.tool_root⟩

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
  rcases p with ⟨home, tree, sign, root⟩
  cases home <;> cases tree <;> cases sign <;> cases root <;>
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

theorem approval_covers_work_loop_spec (granted : Slice (alloc.vec.Vec U64))
    (asked : Slice native.approval.Folder) :
    native.approval.work.covers_work_loop granted asked true 0#usize ⦃ r =>
      r = (asked.val.map folderOf).all (fun f =>
        !f.secret && Calculus.Approval.within (pathsOf granted) f.path) ⦄ := by
  unfold native.approval.work.covers_work_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => asked.val.length - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 && ((asked.val.map folderOf).drop p.2.val).all (fun f =>
        !f.secret && Calculus.Approval.within (pathsOf granted) f.path)) =
      (asked.val.map folderOf).all (fun f =>
        !f.secret && Calculus.Approval.within (pathsOf granted) f.path))
  · rintro ⟨c, i⟩ inv
    unfold native.approval.work.covers_work_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < asked.val.length := by scalar_tac
      step as ⟨f, hf⟩
      step with approval_in_work_implements as ⟨b, hb⟩
      rw [← List.map_drop, List.drop_eq_getElem_cons hil, ← hf, List.map_cons, List.all_cons,
        ← hb, List.map_drop] at inv
      cases b <;> simp only [Bool.false_eq_true, ↓reduceIte, bind_tc_ok] <;>
        step as ⟨j, hj⟩ <;> refine ⟨?_, by scalar_tac⟩ <;> simpa [hj] using inv
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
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

end Writfold.Core.Conform
