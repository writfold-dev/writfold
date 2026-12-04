import Writfold.Pin

/-!
# The dictionary: premises and pins (#389)

Moved from `Conform/Premise.lean` and `Conform/EvidenceGround.lean`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- A premise as a verdict: held (`yes`), moved or aged (`no`, a claim of
change), unreadable (`unknown`). -/
def premiseTri : pin.Pin → Calculus.Tri
  | .Held => .yes
  | .Moved => .no
  | .Aged => .no
  | .Unreadable => .unknown

/-- A pin as a requirement: held, or not. -/
def pinHeldTri (p : pin.Pin) : Calculus.Tri := if Core.Pin.heldB p then .yes else .no

end Writfold.Core.Conform
