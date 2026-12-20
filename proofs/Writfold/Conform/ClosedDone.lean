import Writfold.Conform.Words
import Writfold.Guard
import Calculus.ClosedDone

/-!
# `closed_when_done` linked (#399)

`guard::require::closed_when_done` against `Calculus.ClosedDone.closedWhenDone`.
Reading the session's run and the plan's summary, the refusal's words and the
lint are the caller's (tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core
namespace Writfold.Core.Conform

/-- `closed_when_done` is `Calculus.ClosedDone.closedWhenDone`. -/
theorem closed_when_done_implements (done : guard.Fact) (clean opn : Bool) :
    guard.require.closed_when_done done clean opn ⦃ r =>
      factTri r = Calculus.ClosedDone.closedWhenDone (factTri done) clean opn ⦄ := by
  unfold guard.require.closed_when_done
  cases done <;> cases clean <;> cases opn <;> simp [WP.spec_ok, factTri, Calculus.ClosedDone.closedWhenDone]

end Writfold.Core.Conform
