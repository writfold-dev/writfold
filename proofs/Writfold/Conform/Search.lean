import Writfold.Account
import Writfold.Conform.Words

/-!
# `account`'s search as `Calculus.search` (#389)

Moved from `Conform/Kinds.lean` and `Conform/Interpret.lean`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

theorem searchF_tri (w f : Bool) : factTri (Core.Account.searchF w f) = Calculus.search w f := by
  cases w <;> cases f <;> rfl

/-- What `out:R` says, as a word of the calculus. -/
theorem searchF_is_search (w f : Bool) :
    factTri (Core.Account.searchF w f) = Calculus.search w f := by
  cases w <;> cases f <;> rfl

end Writfold.Core.Conform
