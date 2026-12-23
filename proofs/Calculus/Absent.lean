/-!
# A sitting with no operator (#1071,
docs/rfcs/2026-12-23-driven-by-a-program.md)

A program's sitting starts only when nothing found forbids it. It goes on
only with a session no person sat at, and no session approval counts in it.
A question with no operator is handed to the program or left unanswered,
never put.
-/
namespace Calculus.Absent

inductive Sat where
  | unsaid | program | person
  deriving DecidableEq

inductive Line where
  | program | person | other
  deriving DecidableEq

def seat : Sat → Line → Sat
  | .person, _ => .person
  | .program, .person => .person
  | .program, _ => .program
  | .unsaid, .program => .program
  | .unsaid, _ => .person

/-- What a whole journal says. -/
def record (lines : List Line) : Sat := lines.foldl seat .unsaid

def hadOperator (sat : Sat) : Bool := sat != .program

structure Asked where
  write : Bool
  resume : Bool

structure Found where
  hadOperator : Bool
  nested : Bool
  othersOpen : Bool
  plan : Bool
  planAllowed : Bool

inductive Why where
  | hadOperator | nested | notAlone | planNotAllowed
  deriving DecidableEq

inductive Start where
  | go
  | refuse (why : Why)
  deriving DecidableEq

def start (asked : Asked) (found : Found) : Start :=
  if asked.resume && found.hadOperator then .refuse .hadOperator
  else if found.nested then .refuse .nested
  else if asked.write && found.othersOpen then .refuse .notAlone
  else if found.plan && !found.planAllowed then .refuse .planNotAllowed
  else .go

def counts (operator kept : Bool) : Bool := operator && kept

def picks (operator : Bool) (sat : Sat) : Bool := operator == hadOperator sat

inductive Goes where
  | put | hand | unanswered
  deriving DecidableEq

def question (operator driven : Bool) : Goes :=
  if operator then .put else if driven then .hand else .unanswered

theorem continues_only_its_own (asked : Asked) (found : Found)
    (went : start asked found = .go) (resume : asked.resume = true) :
    found.hadOperator = false := by
  sorry

theorem never_nested (asked : Asked) (found : Found) (nested : found.nested = true) :
    start asked found ≠ .go := by
  sorry

theorem write_needs_alone (asked : Asked) (found : Found)
    (went : start asked found = .go) (write : asked.write = true) :
    found.othersOpen = false := by
  sorry

theorem plan_needs_word (asked : Asked) (found : Found)
    (went : start asked found = .go) (plan : found.plan = true) :
    found.planAllowed = true := by
  sorry

theorem plain_start_passes (resume : Bool) :
    start ⟨false, resume⟩ ⟨false, false, false, false, false⟩ = .go := by
  sorry

/-- Each reason is given exactly when it holds and none before it does. -/
theorem first_reason_stable (a : Asked) (f : Found) :
    (start a f = .refuse .hadOperator ↔ (a.resume && f.hadOperator) = true) ∧
    (start a f = .refuse .nested ↔ (a.resume && f.hadOperator) = false ∧ f.nested = true) ∧
    (start a f = .refuse .notAlone ↔ (a.resume && f.hadOperator) = false ∧ f.nested = false ∧
      (a.write && f.othersOpen) = true) ∧
    (start a f = .refuse .planNotAllowed ↔ (a.resume && f.hadOperator) = false ∧
      f.nested = false ∧ (a.write && f.othersOpen) = false ∧
      (f.plan && !f.planAllowed) = true) := by
  sorry

theorem program_only_when_said (lines : List Line) :
    record lines = .program ↔ (∃ rest, lines = .program :: rest) ∧ Line.person ∉ lines := by
  sorry

/-- After a person sat, whatever is written later, no program goes on with
the session. -/
theorem a_person_stays (lines more : List Line) (sat : Line.person ∈ lines)
    (asked : Asked) (resume : asked.resume = true) (found : Found)
    (read : found.hadOperator = hadOperator (record (lines ++ more))) :
    start asked found = .refuse .hadOperator := by
  sorry

theorem no_operator_no_allowance (kept : Bool) : counts false kept = false := by
  sorry

/-- An operator's sitting counts exactly what was kept. -/
theorem allowance_is_what_was_kept (kept : Bool) : counts true kept = kept := by
  sorry

theorem bare_resume_stays_on_its_side (operator : Bool) (sat : Sat) :
    picks operator sat = true ↔ operator = hadOperator sat := by
  sorry

theorem operator_is_asked (driven : Bool) : question true driven = .put := by
  sorry

theorem hand_needs_absence (operator driven : Bool) (handed : question operator driven = .hand) :
    operator = false ∧ driven = true := by
  sorry

theorem hand_raises_nothing (operator driven : Bool) (absent : operator = false) :
    question operator driven ≠ .put := by
  sorry

end Calculus.Absent
