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

def foundSeatOf (f : native.absent.Found) : Calculus.Absent.Found :=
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

def lineFoundOf (f : native.absent.LineFound) : Calculus.Absent.LineFound :=
  ⟨f.own, f.inside, f.seen⟩

def skipWhyOf : native.absent.SkipWhy → Calculus.Absent.SkipWhy
  | .NotOwn => .notOwn
  | .Outside => .outside
  | .Seen => .seen
  | .Unfit => .unfit

def takenOf : native.absent.Taken → Calculus.Absent.Taken
  | .Take => .take
  | .Skip why => .skip (skipWhyOf why)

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
      startOf started = Calculus.Absent.start (askedOf asked) (foundSeatOf found) ⦄ := by
  obtain ⟨w, r⟩ := asked
  obtain ⟨h, n, o, p, a⟩ := found
  cases w <;> cases r <;> cases h <;> cases n <;> cases o <;> cases p <;> cases a <;>
    simp [native.absent.start, WP.spec_ok, startOf, whyOf, askedOf, foundSeatOf,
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

theorem absent_takes_implements (fits : Bool) (found : native.absent.LineFound) :
    native.absent.takes fits found ⦃ taken =>
      takenOf taken = Calculus.Absent.takes fits (lineFoundOf found) ⦄ := by
  obtain ⟨o, i, s⟩ := found
  cases fits <;> cases o <;> cases i <;> cases s <;>
    simp [native.absent.takes, WP.spec_ok, takenOf, skipWhyOf, lineFoundOf,
      Calculus.Absent.takes]

theorem absent_waits_implements (present : Bool) (wait : Option U64) :
    native.absent.waits present wait ⦃ out =>
      out.map (·.val) = Calculus.Absent.waits present (wait.map (·.val)) ⦄ := by
  cases present
  · cases wait with
    | none => simp [native.absent.waits, WP.spec_ok, Calculus.Absent.waits]
    | some secs =>
      unfold native.absent.waits Calculus.Absent.waits
      simp only [Bool.false_eq_true, ↓reduceIte, Option.map_some]
      by_cases h1 : secs < 1#u64
      · have h1' : secs.val < 1 := by scalar_tac
        simp [h1, h1', WP.spec_ok]
      · have h1' : ¬ secs.val < 1 := by scalar_tac
        by_cases h2 : secs > 3600#u64
        · have h2' : secs.val > 3600 := by scalar_tac
          simp [h1, h1', h2, h2', WP.spec_ok]
        · have h2' : ¬ secs.val > 3600 := by scalar_tac
          simp [h1, h1', h2, h2', WP.spec_ok]
  · simp [native.absent.waits, WP.spec_ok, Calculus.Absent.waits]

end Writfold.Core.Conform
