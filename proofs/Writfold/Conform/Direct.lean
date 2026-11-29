import Writfold.Conform.AdmissionGuard
import Writfold.Direct

/-!
# `command.direct` implements `Calculus.Tri.all` (#228)

An `argv` names a program exactly when every one of these holds: its
first element is no shell word, and each element is not `&&` or `||`.
Said in the calculus: `Program` is `Tri.all` over those checks, each a
two-valued word, so a refusal has a witness (`all_eq_no`) and the answer
is never unknown. Derived from `direct_program_iff`, so the kernel's
mutants calibrate unchanged.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

open Admit

theorem all_ofBool (bs : List Bool) :
    Calculus.Tri.all (bs.map ofBool) = ofBool (bs.all id) := by
  induction bs with
  | nil => rfl
  | cons b bs ih =>
    unfold Calculus.Tri.all at *
    simp only [List.map_cons, List.foldr_cons, List.all_cons, id_eq]
    rw [ih]
    cases b <;> cases (bs.all id) <;> rfl

/-- Whether an answer is `Program`. -/
def isProgram : command.direct.Direct → Bool
  | .Program => true
  | _ => false

theorem direct_implements (fr : Bool) (argv : Slice (alloc.vec.Vec U8)) :
    command.direct.direct fr argv ⦃ d =>
      ofBool (isProgram d) =
        Calculus.Tri.all (((!fr) :: argv.val.map (fun w => !decide (Core.Direct.Op w.val))).map ofBool) ⦄ := by
  apply WP.spec_mono (Core.Direct.direct_program_iff fr argv)
  intro d hd
  rw [all_ofBool]
  congr 1
  apply Bool.eq_iff_iff.mpr
  have hp : isProgram d = true ↔ d = .Program := by cases d <;> simp [isProgram]
  rw [hp, hd]
  simp [List.all_eq_true]

end Writfold.Core.Conform
