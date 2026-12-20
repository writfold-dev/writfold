import Calculus.Word

/-!
# `run.closed-when-done` (#399, docs/rfcs/2026-12-20-closed-when-done.md)

A stop requirement on the session's own run: law L (would a close pass
clean) read at a guard, with the plan's summary word. No clock, no other
session's run.
-/
namespace Calculus.ClosedDone
open Calculus

/-- A stop requirement on the session's own run. `done`: the plan reads
complete (unknown when it could not be read); `clean`: a close would pass
clean under the run policy; `open_`: the run is open. -/
def closedWhenDone (done : Tri) (clean open_ : Bool) : Tri :=
  match done with
  | .unknown => .unknown
  | .no => .yes
  | .yes => if open_ && clean then .no else .yes

/-- A finished plan on a run that is still open, whose close would be clean,
is not met: the session is asked to close it. -/
theorem finished_open_never_met : closedWhenDone .yes true true = .no := rfl

/-- A run that still owes work is met: there is nothing to close yet. -/
theorem owing_run_met (c o : Bool) : closedWhenDone .no c o = .yes := by
  cases c <;> cases o <;> rfl

/-- A plan that could not be read is never met, so the rule takes its action. -/
theorem unread_plan_never_met (c o : Bool) : closedWhenDone .unknown c o ≠ .yes := by
  cases c <;> cases o <;> simp [closedWhenDone]

/-- A close that would not be clean is not asked for. -/
theorem unclean_close_not_asked (o : Bool) : closedWhenDone .yes false o = .yes := by
  cases o <;> rfl

end Calculus.ClosedDone
