import Extracted.WritfoldCore.Life
import Extracted.WritfoldCore.Life.Types
import Extracted.WritfoldCore.Passage.Types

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


/-- The table of `way_of` (law T over data, #275). -/
def wayOfTable (finalFrom same listed past : Bool) : life.Way :=
  if finalFrom || same then .None
  else if listed then (if past then .Either else .Clean)
  else if past then .Past else .None

theorem way_of_spec (a s l p : Bool) : life.way_of a s l p ⦃ r => r = wayOfTable a s l p ⦄ := by
  unfold life.way_of wayOfTable
  cases a <;> cases s <;> cases l <;> cases p <;> simp

/-- Nothing leaves a state a table calls final, whatever it lists. -/
theorem final_never_leaves (s l p : Bool) : life.way_of true s l p ⦃ r => r = .None ⦄ := by
  unfold life.way_of; simp

/-- An edge a table does not list is never written. -/
theorem unlisted_unwritten (f s : Bool) : life.way_of f s false false ⦃ r => r = .None ⦄ := by
  unfold life.way_of; cases f <;> cases s <;> simp

/-- `takes`: a table writes a change unless its way is none (#310). -/
theorem takes_spec (w : life.Way) : life.takes w ⦃ b => b = true ↔ w ≠ .None ⦄ := by
  unfold life.takes
  cases w <;> simp

/-- A change off the table is never listed as a next step. -/
theorem none_never_taken : life.takes .None ⦃ b => b = false ⦄ := by
  unfold life.takes; simp

end Writfold.Core.Life
