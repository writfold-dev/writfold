import Calculus.Evidence
import Extracted.WritfoldCore.Policy

/-!
# The dictionary: a policy's acceptance (#206, #389)

`acceptOf`, apart from `Words.lean` because `policy.Accept` is declared in
the translation of `policy`, not in a types file: a file that uses no
policy word does not import the policy kernel.
-/

open writfold_core

namespace Writfold.Core.Conform

/-- A policy's accepted standings. -/
def acceptOf (a : policy.Accept) : Calculus.Accept := ⟨a.satisfied, a.attested, a.waived⟩

theorem acceptOf_onto (a : Calculus.Accept) : ∃ p, acceptOf p = a :=
  ⟨⟨a.satisfied, a.attested, a.waived⟩, rfl⟩

end Writfold.Core.Conform
