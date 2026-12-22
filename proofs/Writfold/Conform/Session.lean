import Calculus.Session
import Extracted.WritfoldCore.Native.Session

/-!
# Whether a session may be opened from its journal (#849)

`native::session::opening` answers exactly as `Calculus.Session.opening`
does, for every journal, and it never fails. Taking the lock, parsing the
lines and cutting a torn one off are tested, not proved.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def openingOf : native.session.Opening → Calculus.Session.Opening
  | .Open => .whole
  | .Torn => .torn
  | .Held => .held
  | .Damaged i => .damaged i.val

theorem session_opening_spec (parsed : Slice Bool) (tail held : Bool) :
    native.session.opening parsed tail held ⦃ o =>
      openingOf o = Calculus.Session.opening parsed.val tail held ⦄ := by
  unfold native.session.opening Calculus.Session.opening
  cases held
  · simp only [Bool.false_eq_true, ite_false]
    unfold native.session.opening_loop
    apply loop.spec_decr_nat (fun i : Usize => parsed.val.length - i.val)
      (fun i : Usize => Calculus.Session.firstBad i.val (parsed.val.drop i.val)
        = Calculus.Session.firstBad 0 parsed.val)
    · intro i inv
      unfold native.session.opening_loop.body
      dsimp only
      split
      · have hil : i.val < parsed.val.length := by scalar_tac
        step as ⟨b, hb⟩
        rw [List.drop_eq_getElem_cons hil, ← hb] at inv
        cases b
        · simp only [Calculus.Session.firstBad, Bool.false_eq_true, ite_false] at inv
          simp [← inv, openingOf]
        · simp only [Calculus.Session.firstBad, ite_true] at inv
          simp only [ite_true]
          step as ⟨j, hj⟩
          refine ⟨?_, by scalar_tac⟩
          rw [← inv, hj]
      · rw [List.drop_of_length_le (by scalar_tac)] at inv
        rw [← inv]
        cases tail <;> simp [Calculus.Session.firstBad, openingOf]
    · simp
  · simp [openingOf]

end Writfold.Core.Conform
