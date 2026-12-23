import Calculus.Stopped
import Extracted.WritfoldCore.Native.Stopped
import Writfold.Guard

/-!
# A call stopped while it ran (#972)

`native::stopped::uncertain` implements `Calculus.Stopped.uncertain` on
every input.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- Whether a stopped call is uncertain. -/
theorem stopped_uncertain_implements (write outside beyond : Bool) :
    native.stopped.uncertain write outside beyond ⦃ b =>
      b = Calculus.Stopped.uncertain write outside beyond ⦄ := by
  unfold native.stopped.uncertain
  cases write <;> cases outside <;> cases beyond <;>
    simp [WP.spec_ok, Calculus.Stopped.uncertain]

end Writfold.Core.Conform
