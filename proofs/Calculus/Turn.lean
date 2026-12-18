import Calculus.Word
/-!
# One agent's turn (#464, docs/rfcs/2026-12-18-harness-direction.md)

What may happen next in a turn: a step machine from what happened to what
the harness engine must do. The engine may only do what `step` answers, so
these laws are the harness's: a call runs only after its site passed, a
result reaches the model only after it was recorded, every call being
judged is answered, an undecided answer never passes, a turn settles only
when its stop site passes and continues past a blocked stop a bounded
number of times. Call identities are a parameter: the host assigns them.
-/
namespace Calculus.Turn

variable {α : Type} [DecidableEq α]

/-- Where a turn is. -/
inductive Phase (α : Type) where
  | idle
  | opening
  | model
  | judging (c : α)
  | running (c : α)
  | settling (c : α)
  | stopping
  deriving DecidableEq

/-- A turn: its phase and how often its stop was blocked. -/
structure State (α : Type) where
  phase : Phase α
  blocked : Nat
  deriving DecidableEq

/-- What happened. -/
inductive Input (α : Type) where
  | prompt
  | prompted (d : Decision)
  | wants (c : α)
  | judged (c : α) (d : Decision)
  | returned (c : α)
  | recorded (c : α)
  | done
  | stopJudged (d : Decision)
  | expired
  | interrupt

/-- How a turn ended. -/
inductive Ended where
  | settled | unsettled | declined | held | interrupted
  deriving DecidableEq

/-- What the engine must do next. `resume` continues a turn whose stop was
refused, with what is owed. -/
inductive Output (α : Type) where
  | reject
  | judgePrompt
  | request
  | judge (c : α)
  | askOperator (c : α)
  | dispatch (c : α)
  | refuse (c : α)
  | record (c : α)
  | release (c : α)
  | judgeStop
  | resume
  | ended (e : Ended)
  deriving DecidableEq

/-- Nothing in progress. -/
def idle : State α := ⟨.idle, 0⟩

/-- The pre-tool site answered the call being judged. -/
def judged (t : State α) (c : α) : Decision → State α × Output α
  | .pass => (⟨.running c, t.blocked⟩, .dispatch c)
  | .deny => (⟨.model, t.blocked⟩, .refuse c)
  | .ask => (t, .askOperator c)

/-- The stop site answered: a refusal continues while the bound allows. -/
def stop (t : State α) (d : Decision) (limit : Nat) : State α × Output α :=
  match d with
  | .pass => (idle, .ended .settled)
  | _ => if t.blocked < limit then (⟨.model, t.blocked + 1⟩, .resume)
         else (idle, .ended .unsettled)

/-- The transition. -/
def step (t : State α) (i : Input α) (limit : Nat) : State α × Output α :=
  match t.phase, i with
  | .idle, .prompt => (⟨.opening, 0⟩, .judgePrompt)
  | .idle, _ => (t, .reject)
  | _, .interrupt => (idle, .ended .interrupted)
  | .opening, .prompted .pass => (⟨.model, t.blocked⟩, .request)
  | .opening, .prompted _ => (idle, .ended .declined)
  | .opening, .expired => (idle, .ended .declined)
  | .model, .wants c => (⟨.judging c, t.blocked⟩, .judge c)
  | .model, .done => (⟨.stopping, t.blocked⟩, .judgeStop)
  | .judging c, .judged a d => if a = c then judged t c d else (t, .reject)
  | .judging c, .expired => (⟨.model, t.blocked⟩, .refuse c)
  | .running c, .returned a => if a = c then (⟨.settling c, t.blocked⟩, .record c) else (t, .reject)
  | .settling c, .recorded a => if a = c then (⟨.model, t.blocked⟩, .release c) else (t, .reject)
  | .settling _, .expired => (idle, .ended .held)
  | .stopping, .stopJudged d => stop t d limit
  | .stopping, .expired => stop t .deny limit
  | _, _ => (t, .reject)

/-! ## Laws of one step -/

/-- Unfold one step and settle each branch, splitting the conditions in
the goal and in `h`. -/
local macro "turn_simp" h:ident : tactic =>
  `(tactic| (simp only [step, judged, stop, idle] at $h:ident ⊢ <;>
    (repeat' (first | split at $h:ident | split)) <;> (try simp_all) <;> (try omega)))

/-- An input the phase does not accept leaves the turn unchanged. -/
theorem reject_identity (t : State α) (i : Input α) (limit : Nat)
    (h : (step t i limit).2 = .reject) : (step t i limit).1 = t := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> turn_simp h

/-- A call runs only after the pre-tool site passed that very call. -/
theorem dispatch_needs_pass (t : State α) (i : Input α) (limit : Nat) (c : α)
    (h : (step t i limit).2 = .dispatch c) :
    t.phase = .judging c ∧ i = .judged c .pass ∧ (step t i limit).1.phase = .running c := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> turn_simp h

/-- A result is released only on its own record, while it settles. -/
theorem release_needs_record_step (t : State α) (i : Input α) (limit : Nat) (c : α)
    (h : (step t i limit).2 = .release c) :
    t.phase = .settling c ∧ i = .recorded c := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> turn_simp h

/-- From `judging c`, every input is rejected, asks the operator about `c`,
dispatches `c`, refuses `c` or ends the turn by an interrupt: the model is
never asked again with `c` unanswered. The site's deadline refuses `c`. -/
theorem every_call_answered (b : Nat) (c : α) (i : Input α) (limit : Nat) :
    ((step ⟨.judging c, b⟩ i limit).2 = .reject ∧ (step ⟨.judging c, b⟩ i limit).1 = ⟨.judging c, b⟩ ∨
     (step ⟨.judging c, b⟩ i limit).2 = .askOperator c ∧
       (step ⟨.judging c, b⟩ i limit).1 = ⟨.judging c, b⟩ ∨
     (step ⟨.judging c, b⟩ i limit).2 = .dispatch c ∧ (step ⟨.judging c, b⟩ i limit).1 = ⟨.running c, b⟩ ∨
     (step ⟨.judging c, b⟩ i limit).2 = .refuse c ∧ (step ⟨.judging c, b⟩ i limit).1 = ⟨.model, b⟩ ∨
     (step ⟨.judging c, b⟩ i limit).2 = .ended .interrupted ∧ (step ⟨.judging c, b⟩ i limit).1 = idle) ∧
    step ⟨.judging c, b⟩ .expired limit = (⟨.model, b⟩, .refuse c) := by
  refine ⟨?_, rfl⟩
  cases i <;> (try (rename_i d; cases d)) <;> simp only [step, judged, idle] <;>
    (repeat' split) <;> simp_all

/-- An input that decides nothing: a site's deadline, or an `Ask`. -/
def Undecided : Input α → Prop
  | .expired => True
  | .judged _ .ask => True
  | .prompted .ask => True
  | .stopJudged .ask => True
  | _ => False

/-- An undecided answer never dispatches, releases, requests the model or
settles the turn. -/
theorem undecided_never_passes (t : State α) (i : Input α) (limit : Nat) (c : α)
    (hu : Undecided i) :
    (step t i limit).2 ≠ .dispatch c ∧ (step t i limit).2 ≠ .release c ∧
    (step t i limit).2 ≠ .request ∧ (step t i limit).2 ≠ .ended .settled := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> simp only [Undecided] at hu <;>
    turn_simp hu

/-- A turn settles only when its stop site passed. -/
theorem end_needs_stop (t : State α) (i : Input α) (limit : Nat)
    (h : (step t i limit).2 = .ended .settled) :
    t.phase = .stopping ∧ i = .stopJudged .pass := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> turn_simp h

/-- The operator's interrupt ends any turn in progress. -/
theorem interrupt_ends (t : State α) (limit : Nat) (h : t.phase ≠ .idle) :
    step t .interrupt limit = (idle, .ended .interrupted) := by
  rcases t with ⟨p, b⟩
  cases p <;> simp_all [step]

/-! ## Laws of every trace -/

/-- `Reach limit t h`: some inputs from `idle` reach `t`; `h` holds the
answers that were not `reject`, newest first. -/
inductive Reach (limit : Nat) : State α → List (Output α) → Prop where
  | start : Reach limit idle []
  | next {t : State α} {h : List (Output α)} (i : Input α) :
      Reach limit t h →
      Reach limit (step t i limit).1
        (if (step t i limit).2 = .reject then h else (step t i limit).2 :: h)

/-- How often the current turn continued past a blocked stop: the
`resume` answers since the last end. -/
def resumes : List (Output α) → Nat
  | [] => 0
  | .ended _ :: _ => 0
  | .resume :: h => resumes h + 1
  | _ :: h => resumes h

/-- What a reachable turn knows of its own history. -/
def Inv (limit : Nat) (t : State α) (h : List (Output α)) : Prop :=
  t.blocked = resumes h ∧ t.blocked ≤ limit ∧ (t.phase = .idle → t.blocked = 0) ∧
  match t.phase with
  | .running c => h.head? = some (.dispatch c)
  | .settling c => h.take 2 = [.record c, .dispatch c]
  | _ => True

/-- Every reachable turn keeps its invariant: the stop count is the
resumes since the last end and within the bound, and a running or settling
call was dispatched (and recorded) just before. -/
theorem reach_inv {limit : Nat} {t : State α} {h : List (Output α)}
    (r : Reach limit t h) : Inv limit t h := by
  induction r with
  | start => simp [Inv, idle, resumes]
  | @next t h i _ ih =>
    rcases t with ⟨p, b⟩
    obtain ⟨hb, hl, hi, hp⟩ := ih
    cases p <;> cases i <;> (try (rename_i d; cases d)) <;>
      simp only [step, judged, stop, idle] at hp ⊢ <;> (repeat' split) <;>
      (try simp_all [Inv, resumes]) <;> (try omega) <;> (cases h <;> simp_all)

/-- In every trace, a result released to the model was recorded just
before, and dispatched just before that: the last two answers before a
`release c` that were not rejections are `record c` and `dispatch c`. -/
theorem release_needs_record {limit : Nat} {t : State α} {h : List (Output α)}
    (r : Reach limit t h) (i : Input α) (c : α) (hr : (step t i limit).2 = .release c) :
    h.take 2 = [.record c, .dispatch c] := by
  obtain ⟨hp, -⟩ := release_needs_record_step t i limit c hr
  have := (reach_inv r).2.2.2
  rw [hp] at this
  exact this

/-- Between a prompt and its turn's end the turn continues past a blocked
stop at most `limit` times, whatever calls happen between: so far, and a
next step continues only while fewer than `limit` happened. -/
theorem stop_bounded {limit : Nat} {t : State α} {h : List (Output α)}
    (r : Reach limit t h) (i : Input α) :
    resumes h ≤ limit ∧ ((step t i limit).2 = .resume → resumes h < limit) := by
  obtain ⟨hb, hl, -⟩ := reach_inv r
  refine ⟨by omega, fun hs => ?_⟩
  rcases t with ⟨p, b⟩
  simp only at hb
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;>
    simp only [step, judged, stop] at hs <;> (repeat' split at hs) <;> simp_all <;> omega

end Calculus.Turn
