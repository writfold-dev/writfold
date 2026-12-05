import Writfold.Conform.Words
import Writfold.Gate
import Calculus.Referent

/-!
# A gate outcome is `settle` (#402)

Moved from `Conform/AdmissionGuard.lean`, so that `Conform/Input.lean`
reads it without importing the guard, prose, vale and invoke links.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

theorem outcomeOf_settle (e : gate.Ending) (moved answered : Bool) :
    outcomeTri (Core.Gate.outcomeOf e moved answered) =
      Calculus.settle Calculus.Tri.words (!moved && answered) true (endingTri e) := by
  cases moved <;> cases answered
  · rfl
  · cases e with
    | Exited i =>
      by_cases h : i.val = 0 <;>
        simp [h, Core.Gate.outcomeOf, endingTri, outcomeTri, Calculus.settle, Calculus.Tri.words]
    | _ => rfl
  · rfl
  · rfl

end Writfold.Core.Conform
