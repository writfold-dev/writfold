import Calculus.Asked
/-!
# A sitting with no operator (#1071,
docs/rfcs/2026-12-23-driven-by-a-program.md)

A program's sitting starts only when nothing found forbids it. It goes on
only with a session no person sat at, and no session approval counts in it,
nor, in any sitting, one that a program gave.
A question with no operator is handed to the program or left unanswered,
never put.
-/
namespace Calculus.Absent

inductive Sat where
  | unsaid | program | person
  deriving DecidableEq

inductive Journaled where
  | program | person | other
  deriving DecidableEq

def seat : Sat → Journaled → Sat
  | .person, _ => .person
  | .program, .person => .person
  | .program, _ => .program
  | .unsaid, .program => .program
  | .unsaid, _ => .person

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

/-- Who gave a yes the journal holds; `unsaid` is a line from before the
mark. -/
inductive Giver where
  | person | program | unsaid
  deriving DecidableEq

def counts (operator : Bool) : Giver → Bool
  | .program => false
  | _ => operator

def picks (operator : Bool) (sat : Sat) : Bool := operator == hadOperator sat

inductive Goes where
  | put | hand | unanswered
  deriving DecidableEq

def question (operator driven : Bool) : Goes :=
  if operator then .put else if driven then .hand else .unanswered

/-- A start that goes on with a session finds one no person sat at. -/
theorem continues_only_its_own (asked : Asked) (found : Found)
    (went : start asked found = .go) (resume : asked.resume = true) :
    found.hadOperator = false := by
  cases asked; cases found
  simp [start] at *
  split at went
  · cases went
  · simp_all

/-- Nothing starts inside a session's own command. -/
theorem never_nested (asked : Asked) (found : Found) (nested : found.nested = true) :
    start asked found ≠ .go := by
  simp only [start, nested]
  split <;> simp

/-- A sitting that writes starts only alone in the work tree. -/
theorem write_needs_alone (asked : Asked) (found : Found)
    (went : start asked found = .go) (write : asked.write = true) :
    found.othersOpen = false := by
  obtain ⟨w, r⟩ := asked; obtain ⟨h, n, o, p, a⟩ := found
  subst write
  cases r <;> cases h <;> cases n <;> cases o <;> cases p <;> cases a <;> simp [start] at *

/-- A plan sign-in is used only where the operator's file allows it. -/
theorem plan_needs_word (asked : Asked) (found : Found)
    (went : start asked found = .go) (plan : found.plan = true) :
    found.planAllowed = true := by
  obtain ⟨w, r⟩ := asked; obtain ⟨h, n, o, p, a⟩ := found
  subst plan
  cases w <;> cases r <;> cases h <;> cases n <;> cases o <;> cases a <;> simp [start] at *

/-- With nothing found and nothing asked, the sitting starts. -/
theorem plain_start_passes (resume : Bool) :
    start ⟨false, resume⟩ ⟨false, false, false, false, false⟩ = .go := by
  cases resume <;> rfl

/-- Each reason is given exactly when it holds and none before it does. -/
theorem first_reason_stable (a : Asked) (f : Found) :
    (start a f = .refuse .hadOperator ↔ (a.resume && f.hadOperator) = true) ∧
    (start a f = .refuse .nested ↔ (a.resume && f.hadOperator) = false ∧ f.nested = true) ∧
    (start a f = .refuse .notAlone ↔ (a.resume && f.hadOperator) = false ∧ f.nested = false ∧
      (a.write && f.othersOpen) = true) ∧
    (start a f = .refuse .planNotAllowed ↔ (a.resume && f.hadOperator) = false ∧
      f.nested = false ∧ (a.write && f.othersOpen) = false ∧
      (f.plan && !f.planAllowed) = true) := by
  obtain ⟨w, r⟩ := a; obtain ⟨h, n, o, p, al⟩ := f
  cases w <;> cases r <;> cases h <;> cases n <;> cases o <;> cases p <;> cases al <;> decide

/-- Once a journal says a person sat, nothing written later changes that. -/
theorem fold_person (lines : List Journaled) : lines.foldl seat .person = .person := by
  induction lines with
  | nil => rfl
  | cons line rest ih => simpa [seat] using ih

/-- A program's journal stays one exactly while no person sits at it. -/
theorem fold_program (lines : List Journaled) :
    lines.foldl seat .program = .program ↔ Journaled.person ∉ lines := by
  induction lines with
  | nil => simp
  | cons line rest ih => cases line <;> simp [seat, ih, fold_person]

/-- A journal is a program's only when its first mark says so and no later one says a person sat: silence counts as a person. -/
theorem program_only_when_said (lines : List Journaled) :
    lines.foldl seat .unsaid = .program ↔ (∃ rest, lines = .program :: rest) ∧ Journaled.person ∉ lines := by
  cases lines with
  | nil => simp
  | cons line rest => cases line <;> simp [seat, fold_program, fold_person]

/-- After a person sat, whatever is written later, no program goes on with
the session. -/
theorem a_person_stays (lines more : List Journaled) (sat : Journaled.person ∈ lines)
    (asked : Asked) (resume : asked.resume = true) (found : Found)
    (read : found.hadOperator = hadOperator ((lines ++ more).foldl seat .unsaid)) :
    start asked found = .refuse .hadOperator := by
  have said : (lines ++ more).foldl seat .unsaid ≠ .program := by
    intro program
    have := ((program_only_when_said _).1 program).2
    exact this (List.mem_append_left _ sat)
  have had : found.hadOperator = true := by
    rw [read]; simpa [hadOperator] using said
  simp [start, resume, had]

/-- With no operator, no session approval counts, whoever gave it. -/
theorem no_operator_no_allowance (giver : Giver) : counts false giver = false := by
  cases giver <;> rfl

/-- What a program answered is never kept: no later sitting counts it, the
sitting of a person who opens the session included. -/
theorem programs_yes_never_counts (operator : Bool) : counts operator .program = false := rfl

/-- Both directions: a session approval counts exactly when an operator sits
now and it was not a program that gave it. -/
theorem approval_counts_iff (operator : Bool) (giver : Giver) :
    counts operator giver = true ↔ operator = true ∧ giver ≠ .program := by
  cases operator <;> cases giver <;> simp [counts]

/-- A resume with no id picks only a session of its own side. -/
theorem bare_resume_stays_on_its_side (operator : Bool) (sat : Sat) :
    picks operator sat = true ↔ operator = hadOperator sat := by
  simp [picks]

/-- With an operator a question is put to them, whoever started the sitting. -/
theorem operator_is_asked (driven : Bool) : question true driven = .put := by
  rfl

/-- A question is handed over only with no operator and a program calling. -/
theorem hand_needs_absence (operator driven : Bool) (handed : question operator driven = .hand) :
    operator = false ∧ driven = true := by
  cases operator <;> cases driven <;> simp [question] at *

/-- With no operator no question is put, so none is raised. -/
theorem hand_raises_nothing (operator driven : Bool) (absent : operator = false) :
    question operator driven ≠ .put := by
  subst absent; cases driven <;> simp [question]

/-- With `Calculus.Asked`: where a request is raised only for a question
that is put, a sitting with no operator raises none, so no answer ever takes
a handed question (`taken_were_raised`). -/
theorem handed_is_never_taken (driven : Bool) (ops : List Calculus.Asked.Op)
    (only : ∀ r, Calculus.Asked.Op.raise r ∈ ops → question false driven = .put) :
    (Calculus.Asked.Run.init.exec ops).taken = [] := by
  have none : ∀ r, Calculus.Asked.Op.raise r ∉ ops := fun r there => by
    have put := only r there
    cases driven <;> simp [question] at put
  have kept : ∀ (l : List Calculus.Asked.Op) (s : Calculus.Asked.Run),
      (∀ r, Calculus.Asked.Op.raise r ∉ l) → (s.exec l).raised = s.raised := by
    intro l
    induction l with
    | nil => intro s _; rfl
    | cons o rest ih =>
      intro s h
      have tail : ∀ r, Calculus.Asked.Op.raise r ∉ rest :=
        fun r m => h r (List.mem_cons_of_mem _ m)
      show ((s.step o).exec rest).raised = s.raised
      rw [ih _ tail]
      cases o with
      | raise r => exact absurd List.mem_cons_self (h r)
      | answer id fits => rfl
      | withdraw a => rfl
  apply List.eq_nil_iff_forall_not_mem.2
  intro r there
  have := Calculus.Asked.taken_were_raised ops r there
  rw [kept ops _ none] at this
  exact absurd this (by simp [Calculus.Asked.Run.init])

end Calculus.Absent
