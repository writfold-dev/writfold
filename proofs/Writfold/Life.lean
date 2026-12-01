import Extracted.WritfoldCore.Life
import Extracted.WritfoldCore.Types

/-!
# Law T's edge, as a kernel (#270)

`change_spec`: `life.change` is exactly the table of `Calculus.Way.take`
(`changeOf`): off the table, refused; an edge taken only cleanly refuses
the way past; an edge taken only by the way past refuses a clean answer;
otherwise law L's answer stands.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Life

/-- The table of `life.rs`. -/
def changeOf : life.Way → passage.Passage → passage.Passage
  | .None, _ => .Refused
  | .Clean, .OnRecord => .Refused
  | .Past, .Clean => .Refused
  | _, a => a

theorem change_spec (w : life.Way) (a : passage.Passage) :
    life.change w a ⦃ r => r = changeOf w a ⦄ := by
  unfold life.change
  cases w <;> cases a <;> simp [changeOf]

end Writfold.Core.Life
