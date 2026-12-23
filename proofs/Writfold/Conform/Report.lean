import Calculus.Report
import Extracted.WritfoldCore.Native.Report
import Writfold.Conform.Approval

/-!
# When a report about the tool may be posted (#878)

`native::report::sendable` implements `Calculus.Report.sendable` for every
standing, state and facts. Whose fault it is, the deny list, the digest an
answer names and the post itself are the host's (tested, once wired).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def reportStateOf : native.report.State → Calculus.ReportState
  | .Draft => .draft
  | .Sending => .sending
  | .Opened => .opened
  | .Sent => .sent
  | .Known => .known
  | .Dropped => .dropped

def reportFactsOf (f : native.report.Facts) : Calculus.Report.Facts :=
  ⟨reportStateOf f.state, f.ours, f.denied, f.answered, f.secret⟩

def reportWhyOf : native.report.Why → Calculus.Report.Why
  | .Off => .off
  | .NotOurs => .notOurs
  | .Denied => .denied
  | .Unresolved => .unresolved
  | .Closed => .closed

def reportVerdictOf : native.report.Verdict → Calculus.Report.Verdict
  | .Send => .send
  | .Ask => .ask
  | .Refuse why => .refuse (reportWhyOf why)

theorem reportStateOf_onto (s : Calculus.ReportState) : ∃ r, reportStateOf r = s := by
  cases s
  exacts [⟨.Draft, rfl⟩, ⟨.Sending, rfl⟩, ⟨.Opened, rfl⟩, ⟨.Sent, rfl⟩, ⟨.Known, rfl⟩,
    ⟨.Dropped, rfl⟩]

/-- The kernel gives the calculus's verdict for every standing, state and
facts, and never fails. -/
theorem report_sendable_implements (s : native.approval.Standing) (f : native.report.Facts) :
    native.report.sendable s f ⦃ r =>
      reportVerdictOf r = Calculus.Report.sendable (approvalStandingOf s) (reportFactsOf f) ⦄ := by
  rcases f with ⟨st, o, d, a, c⟩
  cases s <;> cases st <;> cases o <;> cases d <;> cases a <;> cases c <;>
    simp [native.report.sendable, approvalStandingOf, reportFactsOf, reportStateOf,
      reportVerdictOf, reportWhyOf, Calculus.Report.sendable]

end Writfold.Core.Conform
