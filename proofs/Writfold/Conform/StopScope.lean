import Writfold.StopScope

/-!
# A stop rule scoped by what was done, linked (#764)

`guard::stopscope::{stop_scope, in_stop_scope}` against
`Calculus.StopScope`. Reading the scope of a call, writing and reading
the ledger's lines, and which actor started which are the caller's.
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.StopScope (lineOf wholeOf)

namespace Writfold.Core.Conform

/-- `stop_scope` is `Calculus.StopScope.scopeFact`, which is `Calculus.search`
over the stopping actor's lines. -/
theorem stop_scope_implements (ledger : guard.require.Ledger)
    (lines : Slice (guard.stopscope.Whose × guard.stopscope.Scoped)) :
    guard.stopscope.stop_scope ledger lines ⦃ r =>
      factTri r = Calculus.StopScope.scopeFact (wholeOf ledger) (lines.val.map lineOf) ⦄ :=
  StopScope.stop_scope_spec ledger lines

/-- `in_stop_scope` is `Calculus.StopScope.inScope`, which is
`Calculus.Site.applies` over the scope fact. -/
theorem in_stop_scope_implements (keyed : Bool) (scope : guard.Fact) :
    guard.stopscope.in_stop_scope keyed scope ⦃ b =>
      b = Calculus.StopScope.inScope keyed (factTri scope) ⦄ :=
  StopScope.in_stop_scope_spec keyed scope

end Writfold.Core.Conform
