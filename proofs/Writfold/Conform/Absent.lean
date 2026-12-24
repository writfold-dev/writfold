import Calculus.Absent
import Extracted.WritfoldCore.Native.Absent

/-!
# A sitting with no operator (#1071)

`native::absent` implements `Calculus.Absent` for every journal state, line,
invocation and finding. Reading the journal, the locks, the environment and
the operator's file is the host's (tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def satOf : native.absent.Sat → Calculus.Absent.Sat
  | .Unsaid => .unsaid
  | .Program => .program
  | .Person => .person

def journaledOf : native.absent.Journaled → Calculus.Absent.Journaled
  | .Program => .program
  | .Person => .person
  | .Other => .other

def askedOf (a : native.absent.Asked) : Calculus.Absent.Asked := ⟨a.write, a.resume⟩

def absentFoundOf (f : native.absent.Found) : Calculus.Absent.Found :=
  ⟨f.had_operator, f.nested, f.others_open, f.plan, f.plan_allowed⟩

def whyOf : native.absent.Why → Calculus.Absent.Why
  | .HadOperator => .hadOperator
  | .Nested => .nested
  | .NotAlone => .notAlone
  | .PlanNotAllowed => .planNotAllowed

def startOf : native.absent.Start → Calculus.Absent.Start
  | .Go => .go
  | .Refuse why => .refuse (whyOf why)

def giverOf : native.absent.Giver → Calculus.Absent.Giver
  | .Person => .person
  | .Program => .program
  | .Unsaid => .unsaid

def goesOf : native.absent.Goes → Calculus.Absent.Goes
  | .Put => .put
  | .Hand => .hand
  | .Unanswered => .unanswered

/-- What a journal says after a line. -/
theorem absent_seat_implements (before : native.absent.Sat) (line : native.absent.Journaled) :
    native.absent.seat before line ⦃ after =>
      satOf after = Calculus.Absent.seat (satOf before) (journaledOf line) ⦄ := by
  cases before <;> cases line <;>
    simp [native.absent.seat, WP.spec_ok, satOf, journaledOf, Calculus.Absent.seat]

theorem absent_had_operator_implements (sat : native.absent.Sat) :
    native.absent.had_operator sat ⦃ had =>
      had = Calculus.Absent.hadOperator (satOf sat) ⦄ := by
  cases sat <;>
    simp [native.absent.had_operator, WP.spec_ok, satOf, Calculus.Absent.hadOperator]

theorem absent_start_implements (asked : native.absent.Asked) (found : native.absent.Found) :
    native.absent.start asked found ⦃ started =>
      startOf started = Calculus.Absent.start (askedOf asked) (absentFoundOf found) ⦄ := by
  obtain ⟨w, r⟩ := asked
  obtain ⟨h, n, o, p, a⟩ := found
  cases w <;> cases r <;> cases h <;> cases n <;> cases o <;> cases p <;> cases a <;>
    simp [native.absent.start, WP.spec_ok, startOf, whyOf, askedOf, absentFoundOf,
      Calculus.Absent.start]

theorem absent_counts_implements (operator : Bool) (giver : native.absent.Giver) :
    native.absent.counts operator giver ⦃ counted =>
      counted = Calculus.Absent.counts operator (giverOf giver) ⦄ := by
  cases giver <;>
    simp [native.absent.counts, WP.spec_ok, giverOf, Calculus.Absent.counts]

theorem absent_picks_implements (operator : Bool) (sat : native.absent.Sat) :
    native.absent.picks operator sat ⦃ picked =>
      picked = Calculus.Absent.picks operator (satOf sat) ⦄ := by
  cases operator <;> cases sat <;>
    simp [native.absent.picks, native.absent.had_operator, WP.spec_ok, satOf,
      Calculus.Absent.picks, Calculus.Absent.hadOperator]

theorem absent_question_implements (operator driven : Bool) :
    native.absent.question operator driven ⦃ goes =>
      goesOf goes = Calculus.Absent.question operator driven ⦄ := by
  cases operator <;> cases driven <;>
    simp [native.absent.question, WP.spec_ok, goesOf, Calculus.Absent.question]

end Writfold.Core.Conform
