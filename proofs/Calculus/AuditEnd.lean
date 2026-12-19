import Calculus.Word
/-!
# An audit rule states its end (#706)

An audit rule is judged and logged and decides nothing; a rule that says
`mode = "audit"` also names the last day of the audit (`audit_until`).
Through that day it is an audit, exactly as before; after it, the rule
enforces. A day the site cannot tell is never an exemption. Days are numbers
that grow with the calendar; reading and comparing dates, and the site's
clock, are the caller's.
-/
namespace Calculus.AuditEnd

/-- Whether a rule decides or is being tried. -/
inductive Mode where
  | enforce | audit
  deriving DecidableEq

/-- The mode a rule has on a day: an audit only through its last day, and
only when both days are known. -/
def modeAt : Mode → Option Nat → Option Nat → Mode
  | .enforce, _, _ => .enforce
  | .audit, some last, some day => if day ≤ last then .audit else .enforce
  | .audit, _, _ => .enforce

/-- What a rule's decision does to the call in a mode. -/
def effect : Mode → Decision → Decision
  | .enforce, d => d
  | .audit, _ => .pass

/-- How strict a decision is: a pass is the least, a denial the most. -/
def rank : Decision → Nat
  | .pass => 0
  | .ask => 1
  | .deny => 2

/-- After the day an audit rule enforces. -/
theorem audit_lapses (last day : Nat) (h : last < day) :
    modeAt .audit (some last) (some day) = .enforce := by
  simp [modeAt, Nat.not_le.mpr h]

/-- On or before the day an audit rule is an audit, as it was without an end. -/
theorem audit_within_unchanged (last day : Nat) (h : day ≤ last) :
    modeAt .audit (some last) (some day) = .audit := by
  simp [modeAt, h]

/-- With no day the rule enforces: an exemption is never granted on an
unknown, whether the site cannot tell the day or the rule names none. -/
theorem unknown_day_enforces (bound : Option Nat) :
    modeAt .audit bound none = .enforce ∧ modeAt .audit none none = .enforce := by
  cases bound <;> simp [modeAt]

/-- An enforcing rule is not touched by any day. -/
theorem enforce_unchanged (bound today : Option Nat) : modeAt .enforce bound today = .enforce := by
  rfl

/-- For every input the decision under an end is at least as strict as the
decision without one (an audit rule that never ends). -/
theorem bound_only_narrows (m : Mode) (bound today : Option Nat) (d : Decision) :
    rank (effect m d) ≤ rank (effect (modeAt m bound today) d) := by
  cases m
  · simp [modeAt, effect]
  · cases bound with
    | none => simp [modeAt, effect, rank]
    | some last =>
      cases today with
      | none => simp [modeAt, effect, rank]
      | some day =>
        by_cases h : day ≤ last <;> simp [modeAt, effect, rank, h]

end Calculus.AuditEnd
