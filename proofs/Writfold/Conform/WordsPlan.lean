import Calculus.Life
import Extracted.WritfoldCore.Plan

/-!
# The dictionary: a plan node's state (#389)

Moved from `Conform/Life.lean`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- A plan node's state: done wins over skipped (a merge may carry both). -/
def nodeState (n : plan.Node) : Calculus.StepState :=
  if n.done then .done else if n.skipped then .skipped else .open

end Writfold.Core.Conform
