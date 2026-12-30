import Calculus.Word
/-!
# Passing-command witness (`saw:shell.ok:<words>`, #1635)

Pure specification distinguishing `saw:shell.ok:<words>` (a matching shell
command exited 0) from `saw:shell:<words>` (a matching shell command ran to
completion, regardless of exit status):

- `shell_ok_requires_zero_exit`: `saw:shell.ok:` is met iff the recorded exit
  status is `zero` (refusing both non-zero exits and legacy lines with no exit).
- `shell_ok_implies_shell`: every witness of `saw:shell.ok:` also witnesses
  `saw:shell:`.
- `shell_ok_refuses_unrecorded`: an older ledger line with no exit status
  never meets `saw:shell.ok:`.
- `shell_ok_refuses_nonzero`: a failing command never meets `saw:shell.ok:`.
-/
namespace Calculus.Saw

/-- The recorded exit status of a shell command in the session ledger. -/
inductive ShellExit where
  | unrecorded
  | zero
  | nonZero
  deriving DecidableEq

/-- Whether one matching shell ledger entry meets `saw:shell:<words>`
(`requireOk = false`) or `saw:shell.ok:<words>` (`requireOk = true`). -/
def shellCounts (requireOk : Bool) (exit : ShellExit) : Bool :=
  if requireOk then
    match exit with
    | .zero => true
    | .unrecorded | .nonZero => false
  else
    true

/-- `saw:shell.ok:` is met iff the matching command recorded exit status 0. -/
theorem shell_ok_requires_zero_exit (exit : ShellExit) :
    shellCounts true exit = true ↔ exit = .zero := by
  cases exit <;> simp [shellCounts]

/-- Any ledger entry that meets `saw:shell.ok:` also meets `saw:shell:`. -/
theorem shell_ok_implies_shell (exit : ShellExit) :
    shellCounts true exit = true → shellCounts false exit = true := by
  cases exit <;> simp [shellCounts]

/-- A legacy ledger line with no recorded exit status never meets `saw:shell.ok:`. -/
theorem shell_ok_refuses_unrecorded :
    shellCounts true .unrecorded = false := rfl

/-- A command that exited non-zero never meets `saw:shell.ok:`. -/
theorem shell_ok_refuses_nonzero :
    shellCounts true .nonZero = false := rfl

end Calculus.Saw
