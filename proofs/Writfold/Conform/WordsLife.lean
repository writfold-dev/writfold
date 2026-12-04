import Calculus.Life
import Extracted.WritfoldCore.Life.Types

/-!
# The dictionary: a lifecycle's ways (#389)

Moved from `Conform/Life.lean`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def lifeWayOf : life.Way → Calculus.Way
  | .None => .none
  | .Clean => .clean
  | .Past => .past
  | .Either => .either

theorem lifeWayOf_onto (w : Calculus.Way) : ∃ x, lifeWayOf x = w := by
  cases w
  · exact ⟨.None, rfl⟩
  · exact ⟨.Clean, rfl⟩
  · exact ⟨.Past, rfl⟩
  · exact ⟨.Either, rfl⟩

end Writfold.Core.Conform
