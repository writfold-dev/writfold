import Calculus.Account
import Writfold.Runs
import Writfold.Walk

/-!
# Law U: walks and runs read whole (#211, #389)

Moved from `Conform/Links.lean`: `walk.complete_within` and `runs.complete`
are `Calculus.whole` over their counts.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

theorem walk_complete_within_implements (frontier skipped : Usize) (truncated : Bool) :
    walk.complete_within frontier skipped truncated ⦃ b =>
      b = Calculus.whole (Calculus.Member.counts 0 0
        (frontier.val + skipped.val + if truncated then 1 else 0)) ⦄ := by
  apply WP.spec_mono (Core.Walk.complete_within_iff frontier skipped truncated)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.whole_counts]
  cases truncated <;> simp <;> omega

theorem runs_complete_implements (u n : Usize) :
    runs.complete u n ⦃ b =>
      b = Calculus.whole (Calculus.Member.counts 0 0 (u.val + n.val)) ⦄ := by
  apply WP.spec_mono (Core.Runs.complete_spec u n)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.whole_counts]
  omega

end Writfold.Core.Conform
