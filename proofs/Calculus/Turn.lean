import Calculus.Word
/-!
# One agent's turn (#464, docs/rfcs/2026-12-18-harness-direction.md)

What may happen next in a turn: a step machine from what happened to what
the harness engine must do. The engine may only do what `step` answers, so
these laws are the harness's: a call runs only after its site passed, a
result reaches the model only after it was recorded, every call being
judged is answered, an undecided answer never passes, a turn settles only
when its stop site passes and continues past a blocked stop a bounded
number of times, and an answer counts only for the wait it names. Call
identities and wait tokens are parameters: the host assigns them.
-/
namespace Calculus.Turn

variable {α κ : Type} [DecidableEq α] [DecidableEq κ]

/-- Where a turn is. A phase that waits on a site holds the token of that
wait. -/
inductive Phase (α κ : Type) where
  | idle
  | opening (k : κ)
  | model
  | judging (c : α) (k : κ)
  | asking (c : α) (k : κ)
  | running (c : α)
  | settling (c : α) (k : κ)
  | stopping (k : κ)
  deriving DecidableEq

/-- A turn: its phase and how often its stop was blocked. -/
structure State (α κ : Type) where
  phase : Phase α κ
  blocked : Nat
  deriving DecidableEq

/-- What happened. An input that begins a wait carries its fresh token; an
answer or a deadline names the token it answers. `stopCarried` is a stop
refused only for what the agent's last turn already ended owing. -/
inductive Input (α κ : Type) where
  | prompt (k : κ)
  | prompted (k : κ) (d : Decision)
  | wants (c : α) (k : κ)
  | judged (k : κ) (d : Decision)
  | answered (k : κ) (approved : Bool)
  | reask (c : α) (k : κ)
  | returned (c : α) (k : κ)
  | recorded (c : α)
  | done (k : κ)
  | stopJudged (k : κ) (d : Decision)
  | stopCarried (k : κ)
  | expired (k : κ)
  | interrupt

/-- How a turn ended. -/
inductive Ended where
  | settled | unsettled | declined | held | interrupted
  deriving DecidableEq

/-- What the engine must do next. `resume` continues a turn whose stop was
refused, with what is owed. -/
inductive Output (α κ : Type) where
  | reject
  | judgePrompt (k : κ)
  | request
  | judge (c : α) (k : κ)
  | askOperator (c : α) (k : κ)
  | dispatch (c : α)
  | refuse (c : α)
  | record (c : α) (k : κ)
  | release (c : α)
  | judgeStop (k : κ)
  | resume
  | ended (e : Ended)
  deriving DecidableEq

/-- Nothing in progress. -/
def idle : State α κ := ⟨.idle, 0⟩

/-- The prompt-submit site answered: only a pass sends the prompt. -/
def prompted (t : State α κ) : Decision → State α κ × Output α κ
  | .pass => (⟨.model, t.blocked⟩, .request)
  | _ => (idle, .ended .declined)

/-- The pre-tool site answered the call being judged under `k`. -/
def judged (t : State α κ) (c : α) (k : κ) : Decision → State α κ × Output α κ
  | .pass => (⟨.running c, t.blocked⟩, .dispatch c)
  | .deny => (⟨.model, t.blocked⟩, .refuse c)
  | .ask => (⟨.asking c k, t.blocked⟩, .askOperator c k)

/-- The stop site answered: a refusal continues while the bound allows. -/
def stop (t : State α κ) (d : Decision) (limit : Nat) : State α κ × Output α κ :=
  match d with
  | .pass => (idle, .ended .settled)
  | _ => if t.blocked < limit then (⟨.model, t.blocked + 1⟩, .resume)
         else (idle, .ended .unsettled)

/-- Whether a refused stop owes only what the last turn already ended
owing: `known` says it of each obligation the refusal names. -/
def carried (known : List Bool) : Bool := !known.isEmpty && known.all id

/-- The transition. An answer or a deadline counts only for the token the
phase waits on. -/
def step (t : State α κ) (i : Input α κ) (limit : Nat) : State α κ × Output α κ :=
  match t.phase, i with
  | .idle, .prompt k => (⟨.opening k, 0⟩, .judgePrompt k)
  | .idle, _ => (t, .reject)
  | _, .interrupt => (idle, .ended .interrupted)
  | .opening k, .prompted a d => if a = k then prompted t d else (t, .reject)
  | .opening k, .expired a => if a = k then (idle, .ended .declined) else (t, .reject)
  | .model, .wants c k => (⟨.judging c k, t.blocked⟩, .judge c k)
  | .model, .done k => (⟨.stopping k, t.blocked⟩, .judgeStop k)
  | .judging c k, .judged a d => if a = k then judged t c k d else (t, .reject)
  | .judging c k, .expired a => if a = k then (⟨.model, t.blocked⟩, .refuse c) else (t, .reject)
  | .asking c k, .answered a ok =>
      if a = k then (if ok then (⟨.running c, t.blocked⟩, .dispatch c) else (⟨.model, t.blocked⟩, .refuse c))
      else (t, .reject)
  | .asking c k, .expired a => if a = k then (⟨.model, t.blocked⟩, .refuse c) else (t, .reject)
  | .running c, .returned a k =>
      if a = c then (⟨.settling c k, t.blocked⟩, .record c k) else (t, .reject)
  | .running c, .reask a k =>
      if a = c then (⟨.asking c k, t.blocked⟩, .askOperator c k) else (t, .reject)
  | .settling c _, .recorded a => if a = c then (⟨.model, t.blocked⟩, .release c) else (t, .reject)
  | .settling _ k, .expired a => if a = k then (idle, .ended .held) else (t, .reject)
  | .stopping k, .stopJudged a d => if a = k then stop t d limit else (t, .reject)
  | .stopping k, .stopCarried a => if a = k then (idle, .ended .unsettled) else (t, .reject)
  | .stopping k, .expired a => if a = k then stop t .deny limit else (t, .reject)
  | _, _ => (t, .reject)

/-! ## Laws of one step -/

/-- Unfold one step and settle each branch, splitting the conditions in
the goal and in `h`. -/
local macro "turn_simp" h:ident : tactic =>
  `(tactic| (simp only [step, prompted, judged, stop, idle] at $h:ident ⊢ <;>
    (repeat' (first | split at $h:ident | split)) <;> (try simp_all) <;> (try omega)))

/-- An input the phase does not accept leaves the turn unchanged. -/
theorem reject_identity (t : State α κ) (i : Input α κ) (limit : Nat)
    (h : (step t i limit).2 = .reject) : (step t i limit).1 = t := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> turn_simp h

/-- A call runs only after the pre-tool site passed that very call while
it was judged, or after the operator approved it while it was asked about,
under the token of its own wait. -/
theorem dispatch_needs_pass (t : State α κ) (i : Input α κ) (limit : Nat) (c : α)
    (h : (step t i limit).2 = .dispatch c) :
    ∃ k, ((t.phase = .judging c k ∧ i = .judged k .pass) ∨
          (t.phase = .asking c k ∧ i = .answered k true)) ∧
      (step t i limit).1.phase = .running c := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> turn_simp h

/-- A result is released only on its own record, while it settles. -/
theorem release_needs_record_step (t : State α κ) (i : Input α κ) (limit : Nat) (c : α)
    (h : (step t i limit).2 = .release c) :
    (∃ k, t.phase = .settling c k) ∧ i = .recorded c := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> turn_simp h

/-- From `judging c k`, every input is rejected, asks the operator about
`c`, dispatches `c`, refuses `c` or ends the turn by an interrupt: the model
is never asked again with `c` unanswered. The wait's deadline refuses `c`. -/
theorem every_call_answered (b : Nat) (c : α) (k : κ) (i : Input α κ) (limit : Nat) :
    ((step ⟨.judging c k, b⟩ i limit).2 = .reject ∧
       (step ⟨.judging c k, b⟩ i limit).1 = ⟨.judging c k, b⟩ ∨
     (step ⟨.judging c k, b⟩ i limit).2 = .askOperator c k ∧
       (step ⟨.judging c k, b⟩ i limit).1 = ⟨.asking c k, b⟩ ∨
     (step ⟨.judging c k, b⟩ i limit).2 = .dispatch c ∧
       (step ⟨.judging c k, b⟩ i limit).1 = ⟨.running c, b⟩ ∨
     (step ⟨.judging c k, b⟩ i limit).2 = .refuse c ∧
       (step ⟨.judging c k, b⟩ i limit).1 = ⟨.model, b⟩ ∨
     (step ⟨.judging c k, b⟩ i limit).2 = .ended .interrupted ∧
       (step ⟨.judging c k, b⟩ i limit).1 = idle) ∧
    step ⟨.judging c k, b⟩ (.expired k) limit = (⟨.model, b⟩, .refuse c) := by
  refine ⟨?_, by simp [step]⟩
  cases i <;> (try (rename_i d; cases d)) <;> simp only [step, judged, idle] <;>
    (repeat' split) <;> simp_all

/-- An input that decides nothing: a site's deadline, or an `Ask`. -/
def Undecided : Input α κ → Prop
  | .expired _ => True
  | .judged _ .ask => True
  | .prompted _ .ask => True
  | .stopJudged _ .ask => True
  | .stopCarried _ => True
  | .reask _ _ => True
  | _ => False

/-- An undecided answer never dispatches, releases, requests the model or
settles the turn. -/
theorem undecided_never_passes (t : State α κ) (i : Input α κ) (limit : Nat) (c : α)
    (hu : Undecided i) :
    (step t i limit).2 ≠ .dispatch c ∧ (step t i limit).2 ≠ .release c ∧
    (step t i limit).2 ≠ .request ∧ (step t i limit).2 ≠ .ended .settled := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> simp only [Undecided] at hu <;>
    turn_simp hu

/-- The token an answer or a deadline names. -/
def answers : Input α κ → Option κ
  | .prompted k _ | .judged k _ | .stopJudged k _ | .stopCarried k | .answered k _ | .expired k => some k
  | _ => none

/-- The token a phase waits on. -/
def awaited : Phase α κ → Option κ
  | .opening k | .judging _ k | .asking _ k | .settling _ k | .stopping k => some k
  | _ => none

/-- An answer or a deadline whose token is not the one the turn waits on
changes nothing: a verdict about a wait the turn has moved past (after an
interrupt, a new prompt or a refused stop) can neither open, pass nor end
the wait in progress. -/
theorem verdict_needs_token (t : State α κ) (i : Input α κ) (limit : Nat) (a : κ)
    (ha : answers i = some a) (hw : awaited t.phase ≠ some a) :
    step t i limit = (t, .reject) := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> simp_all [answers, awaited, step] <;>
    exact fun h => absurd h.symm hw

/-- A turn settles only when its stop site passed, under the token of its
own wait. -/
theorem end_needs_stop (t : State α κ) (i : Input α κ) (limit : Nat)
    (h : (step t i limit).2 = .ended .settled) :
    ∃ k, t.phase = .stopping k ∧ i = .stopJudged k .pass := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> turn_simp h

/-- A refusal is carried only when it names something, and the last turn
ended owing every part of it. -/
theorem carried_iff (known : List Bool) :
    carried known = true ↔ known ≠ [] ∧ ∀ b ∈ known, b = true := by
  cases known <;> simp [carried]

/-- A stop refused only for what the last turn already ended owing ends the
turn at once, unsettled: no further request, however much of the bound is
left. -/
theorem carried_ends_unsettled (b : Nat) (k : κ) (limit : Nat) :
    step (α := α) ⟨.stopping k, b⟩ (.stopCarried k) limit = (idle, .ended .unsettled) := by
  simp [step]

/-- Carrying is no way round a rule: such a stop settles no turn, and
continues none. -/
theorem carried_never_settles (t : State α κ) (k : κ) (limit : Nat) :
    (step t (.stopCarried k) limit).2 ≠ .ended .settled ∧
    (step t (.stopCarried k) limit).2 ≠ .resume := by
  rcases t with ⟨p, b⟩
  cases p <;> simp only [step] <;> (try split) <;> simp

/-- A refusal that is not carried keeps the bound it had: it continues the
turn while fewer than `limit` did, and then ends it unsettled. -/
theorem fresh_keeps_its_bound (b : Nat) (k : κ) (d : Decision) (limit : Nat) (h : d ≠ .pass) :
    step (α := α) ⟨.stopping k, b⟩ (.stopJudged k d) limit =
      if b < limit then (⟨.model, b + 1⟩, .resume) else (idle, .ended .unsettled) := by
  cases d <;> simp_all [step, stop]

/-- The operator's interrupt ends any turn in progress. -/
theorem interrupt_ends (t : State α κ) (limit : Nat) (h : t.phase ≠ .idle) :
    step t .interrupt limit = (idle, .ended .interrupted) := by
  rcases t with ⟨p, b⟩
  cases p <;> simp_all [step]

/-! ## The operator's question -/

/-- The phase `asking c k` is entered only by the pre-tool site's `ask`
while `c` is judged under `k`, or by `reask c k` while `c` is dispatched
and has not started (#1429). -/
theorem asking_needs_ask (t : State α κ) (i : Input α κ) (limit : Nat) (c : α) (k : κ)
    (h : (step t i limit).1.phase = .asking c k) :
    (t.phase = .judging c k ∧ i = .judged k .ask) ∨
    (t.phase = .running c ∧ i = .reask c k) ∨
    t.phase = .asking c k := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;> turn_simp h

/-- Asking the operator about a dispatched call that has not started
leaves `running` for `asking c k` under the fresh token `k`, and while
its box is open any return is rejected: a call is never both asked about
and running (#1429). -/
theorem reask_leaves_running (t : State α κ) (c : α) (k : κ) (limit : Nat)
    (h : (step t (.reask c k) limit).2 = .askOperator c k) :
    t.phase = .running c ∧
    (step t (.reask c k) limit).1.phase = .asking c k ∧
    ∀ a k', step (step t (.reask c k) limit).1 (.returned a k') limit =
      ((step t (.reask c k) limit).1, .reject) := by
  rcases t with ⟨p, b⟩
  cases p <;> simp only [step] at h ⊢ <;> (repeat' split at h) <;> simp_all

/-- While a call's box is open, no return is accepted: a call is never
both asked about and running (#1429). -/
theorem asking_never_returns (b : Nat) (c a : α) (k k' : κ) (limit : Nat) :
    step ⟨.asking c k, b⟩ (.returned a k') limit = (⟨.asking c k, b⟩, .reject) := by
  simp [step]

/-- An answer for another token, or in any phase but `asking _ k`, changes
nothing. -/
theorem approval_names_its_call (t : State α κ) (k : κ) (ok : Bool) (limit : Nat)
    (h : ∀ c, t.phase ≠ .asking c k) : step t (.answered k ok) limit = (t, .reject) := by
  rcases t with ⟨p, b⟩
  cases p <;> simp_all [step]
  rename_i c k'
  by_cases hk : k = k' <;> simp_all

/-- An approval is spent: the call it dispatches is running, and nothing
more dispatches from there, whatever comes next, nor does the same approval
dispatch again. -/
theorem approval_spent (t : State α κ) (k : κ) (limit : Nat) (c : α) (i : Input α κ)
    (h : (step t (.answered k true) limit).2 = .dispatch c) :
    (step t (.answered k true) limit).1.phase = .running c ∧
    (step (step t (.answered k true) limit).1 i limit).2 ≠ .dispatch c ∧
    step (step t (.answered k true) limit).1 (.answered k true) limit =
      ((step t (.answered k true) limit).1, .reject) := by
  obtain ⟨k', hk, -⟩ := dispatch_needs_pass t (.answered k true) limit c h
  rcases hk with ⟨-, hi⟩ | ⟨hp, hi⟩
  · cases hi
  · cases hi
    rcases t with ⟨p, b⟩
    simp only at hp
    subst hp
    have key : ∀ (k₀ : κ) (b₀ : Nat),
        step ⟨.asking c k₀, b₀⟩ (.answered k₀ true) limit = (⟨.running c, b₀⟩, .dispatch c) := by
      intro k₀ b₀
      simp [step]
    rw [key]
    refine ⟨rfl, ?_, by simp [step]⟩
    cases i <;> (try (rename_i d; cases d)) <;> simp [step] <;> (try split) <;> simp_all

/-- A refusal, the deadline and an interrupt each leave `asking c k` for
the model or the end, never by a dispatch. -/
theorem refused_answer_refuses (b : Nat) (c : α) (k : κ) (limit : Nat) :
    step ⟨.asking c k, b⟩ (.answered k false) limit = (⟨.model, b⟩, .refuse c) ∧
    step ⟨.asking c k, b⟩ (.expired k) limit = (⟨.model, b⟩, .refuse c) ∧
    step ⟨.asking c k, b⟩ .interrupt limit = (idle, .ended .interrupted) := by
  simp [step]

/-- An answer of the operator records nothing: it never records or
releases a result, never settles or ends a turn for the stop site, and
leaves the stop count alone. The rules read as met the same set of things
after it as before (`Calculus.Approval.met_after`). -/
theorem approval_meets_nothing (t : State α κ) (k : κ) (ok : Bool) (limit : Nat) :
    (step t (.answered k ok) limit).1.blocked = t.blocked ∧
    (∀ c k', (step t (.answered k ok) limit).2 ≠ .record c k') ∧
    (∀ c, (step t (.answered k ok) limit).2 ≠ .release c) ∧
    (step t (.answered k ok) limit).2 ≠ .ended .settled ∧
    (step t (.answered k ok) limit).2 ≠ .resume := by
  rcases t with ⟨p, b⟩
  cases p <;> simp [step] <;> (repeat' split) <;> simp

/-! ## Laws of every trace -/

/-- `Reach limit t h`: some inputs from `idle` reach `t`; `h` holds the
answers that were not `reject`, newest first. -/
inductive Reach (limit : Nat) : State α κ → List (Output α κ) → Prop where
  | start : Reach limit idle []
  | next {t : State α κ} {h : List (Output α κ)} (i : Input α κ) :
      Reach limit t h →
      Reach limit (step t i limit).1
        (if (step t i limit).2 = .reject then h else (step t i limit).2 :: h)

/-- How often the current turn continued past a blocked stop: the
`resume` answers since the last end. -/
def resumes : List (Output α κ) → Nat
  | [] => 0
  | .ended _ :: _ => 0
  | .resume :: h => resumes h + 1
  | _ :: h => resumes h

/-- What a reachable turn knows of its own history. -/
def Inv (limit : Nat) (t : State α κ) (h : List (Output α κ)) : Prop :=
  t.blocked = resumes h ∧ t.blocked ≤ limit ∧ (t.phase = .idle → t.blocked = 0) ∧
  match t.phase with
  | .asking c k => h.head? = some (.askOperator c k)
  | .running c => h.head? = some (.dispatch c)
  | .settling c k => h.take 2 = [.record c k, .dispatch c]
  | _ => True

/-- Every reachable turn keeps its invariant: the stop count is the
resumes since the last end and within the bound, and a running or settling
call was dispatched (and recorded) just before. -/
theorem reach_inv {limit : Nat} {t : State α κ} {h : List (Output α κ)}
    (r : Reach limit t h) : Inv limit t h := by
  induction r with
  | start => simp [Inv, idle, resumes]
  | @next t h i _ ih =>
    rcases t with ⟨p, b⟩
    obtain ⟨hb, hl, hi, hp⟩ := ih
    cases p <;> cases i <;> (try (rename_i d; cases d)) <;>
      simp only [step, prompted, judged, stop, idle] at hp ⊢ <;> (repeat' split) <;>
      (try simp_all [Inv, resumes]) <;> (try omega) <;> (cases h <;> simp_all)

/-- In every trace, a result released to the model was recorded just
before, and dispatched just before that: the last two answers before a
`release c` that were not rejections are `record c k` and `dispatch c`. -/
theorem release_needs_record {limit : Nat} {t : State α κ} {h : List (Output α κ)}
    (r : Reach limit t h) (i : Input α κ) (c : α) (hr : (step t i limit).2 = .release c) :
    ∃ k, h.take 2 = [.record c k, .dispatch c] := by
  obtain ⟨⟨k, hp⟩, -⟩ := release_needs_record_step t i limit c hr
  have := (reach_inv r).2.2.2
  rw [hp] at this
  exact ⟨k, this⟩

/-- Between a prompt and its turn's end the turn continues past a blocked
stop at most `limit` times, whatever calls happen between: so far, and a
next step continues only while fewer than `limit` happened. -/
theorem stop_bounded {limit : Nat} {t : State α κ} {h : List (Output α κ)}
    (r : Reach limit t h) (i : Input α κ) :
    resumes h ≤ limit ∧ ((step t i limit).2 = .resume → resumes h < limit) := by
  obtain ⟨hb, hl, -⟩ := reach_inv r
  refine ⟨by omega, fun hs => ?_⟩
  rcases t with ⟨p, b⟩
  simp only at hb
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;>
    simp only [step, prompted, judged, stop] at hs <;> (repeat' split at hs) <;> simp_all <;> omega

/-! ## First-order operation admission before any performer runs IO (#1744) -/

/-- The four first-order operations a pure tool function may request. -/
inductive OpKind where
  | look
  | change
  | start
  | tell
  deriving DecidableEq, Repr

/-- What the driver hands to `judgeOp` before invoking any performer. -/
structure OpRequest where
  kind : OpKind
  inScope : Bool
  withinBound : Bool
  verdictPassed : Bool
  stampFresh : Bool
  deriving DecidableEq, Repr

/-- Decision produced before any performer executes IO. -/
inductive OpStep where
  | perform (kind : OpKind)
  | refuse
  | rejudge
  | faultOutOfBound
  deriving DecidableEq, Repr

/-- Judge one tool operation before any performer runs IO: checks tool
bound, agent scope, judge verdict, and verdict-stamp freshness. -/
def judgeOp (req : OpRequest) : OpStep :=
  if !req.withinBound then .faultOutOfBound
  else if !req.inScope || !req.verdictPassed then .refuse
  else if !req.stampFresh then .rejudge
  else .perform req.kind

/-- Soundness: `judgeOp` dispatches a performer only when the operation is
within its declared bound, inside the agent's scope, passed by the judge,
and its verdict stamp still stands. -/
theorem step_sound (req : OpRequest) (k : OpKind) (h : judgeOp req = .perform k) :
    req.withinBound = true ∧ req.inScope = true ∧ req.verdictPassed = true ∧
      req.stampFresh = true ∧ req.kind = k := by
  rcases req with ⟨kind, s, b, v, f⟩
  cases b <;> cases s <;> cases v <;> cases f <;> simp [judgeOp] at h
  exact ⟨rfl, rfl, rfl, rfl, h⟩

/-- Nothing beyond scope: an operation outside the agent's scope never
reaches `perform`. -/
theorem nothing_beyond_scope (req : OpRequest) (h : req.inScope = false) (k : OpKind) :
    judgeOp req ≠ .perform k := by
  rcases req with ⟨kind, s, b, v, f⟩
  simp only at h; subst h
  cases b <;> cases v <;> cases f <;> simp [judgeOp]

/-- A tool asking for an operation outside its declared bound faults and
performs nothing. -/
theorem out_of_bound_faults (req : OpRequest) (h : req.withinBound = false) :
    judgeOp req = .faultOutOfBound := by
  rcases req with ⟨kind, s, b, v, f⟩
  simp only at h; subst h
  rfl

/-- An operation passed by the judge whose verdict stamp moved before start
is sent back for re-judgement rather than performed. -/
theorem stale_stamp_rejudges (req : OpRequest)
    (hb : req.withinBound = true) (hs : req.inScope = true)
    (hv : req.verdictPassed = true) (hf : req.stampFresh = false) :
    judgeOp req = .rejudge := by
  rcases req with ⟨kind, s, b, v, f⟩
  simp only at hb hs hv hf
  subst hb hs hv hf
  rfl

/-- Exact admission condition for `judgeOp`. -/
theorem judge_op_iff (req : OpRequest) :
    judgeOp req = .perform req.kind ↔
      req.withinBound = true ∧ req.inScope = true ∧ req.verdictPassed = true ∧
        req.stampFresh = true := by
  rcases req with ⟨kind, s, b, v, f⟩
  cases b <;> cases s <;> cases v <;> cases f <;> simp [judgeOp]

end Calculus.Turn
