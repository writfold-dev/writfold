import Writfold.Referent

/-!
# The dictionary: verdicts as a vocabulary (#389)

Moved from `Conform/Referents.lean`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- Verdicts as a vocabulary: `unverifiable` cannot be told; changed, gone,
moved and renamed claim change. -/
def verdictWords : Calculus.Words verdict.Verdict :=
  ⟨.Unverifiable, Core.Referent.claimsB, rfl⟩

end Writfold.Core.Conform
