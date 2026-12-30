import Calculus.Saw
import Extracted.WritfoldCore.Guard.Saw

/-!
# Passing-command witness conformance (#1635)

`writfold_core::guard::saw::shell_counts` implements `Calculus.Saw.shellCounts`
for every input.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def shellExitOf : guard.saw.ShellExit → Calculus.Saw.ShellExit
  | .Unrecorded => .unrecorded
  | .Zero => .zero
  | .NonZero => .nonZero

theorem guard_saw_shell_counts_implements (requireOk : Bool) (exit : guard.saw.ShellExit) :
    guard.saw.shell_counts requireOk exit ⦃ b =>
      b = Calculus.Saw.shellCounts requireOk (shellExitOf exit) ⦄ := by
  unfold guard.saw.shell_counts Calculus.Saw.shellCounts
  cases requireOk <;> cases exit <;> simp [WP.spec_ok, shellExitOf]

end Writfold.Core.Conform
