import Calculus.LeftMember
import Writfold.Conform.Site
import Extracted.WritfoldCore.Guard.Call

/-!
# A member nobody read, under a closed posture (#707)

`guard::call::with_left` is `Calculus.Site.withLeft` for every input. Which
members a command reader left, and whether some rule in view names
commands, are the caller's, tested.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- `with_left` is the calculus's basis once a member was left. -/
theorem with_left_implements (j : site.Basis) (left names : Bool) :
    guard.call.with_left j left names ⦃ r =>
      basisOf r = Calculus.Site.withLeft (basisOf j) left names ⦄ := by
  unfold guard.call.with_left
  cases j with
  | NoRules => cases left <;> cases names <;> simp [WP.spec_ok, basisOf, Calculus.Site.withLeft]
  | NoMatch => cases left <;> cases names <;> simp [WP.spec_ok, basisOf, Calculus.Site.withLeft]
  | Undecided => cases left <;> cases names <;> simp [WP.spec_ok, basisOf, Calculus.Site.withLeft]
  | Judged d =>
    cases d <;> cases left <;> cases names <;>
      simp [WP.spec_ok, basisOf, Calculus.Site.withLeft, decisionOf]

end Writfold.Core.Conform
