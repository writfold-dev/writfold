import Calculus.Kinds
import Extracted.WritfoldCore.Vocab.Types

/-!
# The dictionary: a vocabulary's fits, shapes and read values (#389)

Moved from `Conform/Life.lean` and `Conform/Kinds.lean` so a file that
needs only these words imports neither hub.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def fitOf : vocab.Fit → Calculus.Fit
  | .Free => .free
  | .Fits => .fits
  | .Misfit => .misfit
  | .Untyped => .untyped

theorem fitOf_onto (f : Calculus.Fit) : ∃ x, fitOf x = f := by
  cases f
  · exact ⟨.Free, rfl⟩
  · exact ⟨.Fits, rfl⟩
  · exact ⟨.Misfit, rfl⟩
  · exact ⟨.Untyped, rfl⟩

def shapeOf : vocab.Shape → Calculus.Shape
  | .Text => .text
  | .Int lo hi => .int (lo.map (·.val)) (hi.map (·.val))
  | .Bool => .bool
  | .OneOf => .oneOf

def seenOf : vocab.Seen → Calculus.Seen
  | .Text => .text
  | .Int i => .int i.val
  | .Bool => .bool
  | .Null => .null
  | .Other => .other
  | .Unread => .unread

end Writfold.Core.Conform
