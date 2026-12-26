/-!
# A goal holds the session: the draft laws
(docs/rfcs/2026-12-26-a-goal-holds-the-session.md)

A draft. It checks alone, with Lean's core and nothing else, so that the
statements can be seen to be true before any kernel is written. When the
kernel lands this becomes `proofs/Calculus/Goal.lean` over
`crates/writfold-core/src/native/goal.rs`.

Six decisions, each one total function:

1. `step`: what a goal is and who changes it. Only the operator sets a
   goal, adds to its allowance or ends it by word; the host only lowers
   what is left and ends it on a receipt; a model, a child and a file
   change nothing.
2. `fuel`, `settle` (inside `step`), `turn`: one allowance for the whole
   goal. A turn's requests come out of it, and a turn never adds to it.
3. `owes`, `stop`: what the stop site owes while the goal is open. The goal
   can only refuse an end, never pass one.
4. `wake`: whether the host may start a turn. The goal starts none; it only
   forbids one at zero and after its end.
5. `said`: the one word, and the reason of a session that stands still
   with its goal open.
6. `stops`: the bound of the one stop rule there is, as a number of the
   goal while one is open.

Assumed, and said in the RFC: `Evidence` is what Core's stop consult
answers for the goal's requirement; `fresh` is read from the receipts'
own record; `Who` is given by the entrance an event came through, never
by anything in the event.
-/
namespace Calculus.Goal

/-! ## 1. What a goal is, and who changes it -/

/-- Who is behind an event, by the entrance it came through. Only
`operator` is the person at the keys (or their own command line). -/
inductive Who where
  | operator
  | model
  | child
  | host
  | file
  deriving DecidableEq

/-- What Core's stop consult says of one requirement. -/
inductive Fact where
  | met
  | unmet
  | unknown
  deriving DecidableEq

/-- The evidence for a goal's check at one moment. -/
structure Evidence where
  fact : Fact
  /-- Every receipt the fact rests on was filed after the goal's approval. -/
  fresh : Bool
  deriving DecidableEq

/-- A goal as the operator approved it. `check` names the requirement (a
gate, or every gate the run owes); the kernel never looks into it. -/
structure Goal where
  check : Nat
  /-- Model requests granted so far: the first approval and what was added. -/
  granted : Nat
  /-- Model requests left. -/
  left : Nat
  deriving DecidableEq

/-- How a goal ended. -/
inductive How where
  /-- A receipt of its check, filed after its approval. -/
  | reached
  /-- The operator said that it is reached. -/
  | said
  /-- The operator dropped it. -/
  | dropped
  deriving DecidableEq

inductive State where
  | none
  | open (g : Goal)
  | ended (h : How)
  deriving DecidableEq

inductive Event where
  /-- The goal's box was approved: a check and an allowance of requests. -/
  | set (check : Nat) (requests : Nat)
  /-- More requests for the open goal. -/
  | more (requests : Nat)
  /-- The goal is ended by word: reached, or dropped. -/
  | finish (reached : Bool)
  /-- A prompt was sent. -/
  | prompt
  /-- A turn ended; its root has this many requests left. -/
  | settle (rootLeft : Nat)
  /-- The stop site read the evidence for the check. -/
  | witness (e : Evidence)
  /-- The model said that the end is reached. -/
  | claim
  deriving DecidableEq

/-- Every case is written out: no arm stands for "the rest". -/
def byOperator : Who → Bool
  | .operator => true
  | .model => false
  | .child => false
  | .host => false
  | .file => false

def byHost : Who → Bool
  | .host => true
  | .operator => false
  | .model => false
  | .child => false
  | .file => false

/-- Whether the evidence shows the end reached: the requirement is met, on
receipts filed after the approval. -/
def proves (e : Evidence) : Bool := decide (e.fact = .met) && e.fresh

/-- The goal after one event. -/
def step (s : State) (w : Who) (ev : Event) : State :=
  match ev with
  | .set c n => if byOperator w && decide (0 < n) then .open ⟨c, n, n⟩ else s
  | .more n =>
    match s with
    | .open g =>
      if byOperator w then .open { g with granted := g.granted + n, left := g.left + n } else s
    | .none => s
    | .ended _ => s
  | .finish r =>
    match s with
    | .open _ => if byOperator w then .ended (if r then .said else .dropped) else s
    | .none => s
    | .ended _ => s
  | .prompt =>
    match s with
    | .ended _ => if byOperator w then .none else s
    | .none => s
    | .open _ => s
  | .settle n =>
    match s with
    | .open g => if byHost w then .open { g with left := if n ≤ g.left then n else g.left } else s
    | .none => s
    | .ended _ => s
  | .witness e =>
    match s with
    | .open _ => if byHost w && proves e then .ended .reached else s
    | .none => s
    | .ended _ => s
  | .claim => s

def isOpen : State → Bool
  | .open _ => true
  | .none => false
  | .ended _ => false

/-- The requests left to a goal; none where no goal is open. -/
def leftOf : State → Nat
  | .open g => g.left
  | .none => 0
  | .ended _ => 0

set_option linter.unusedSimpArgs false in
/-- A goal exists only by the operator's approval, of an allowance above
zero. -/
theorem opened_by_operator (s : State) (w : Who) (ev : Event) (h0 : isOpen s = false)
    (h1 : isOpen (step s w ev) = true) :
    w = .operator ∧ ∃ c n, ev = .set c n ∧ 0 < n := by
  cases ev with
  | set c n =>
    simp only [step] at h1
    split at h1
    · rename_i hc
      simp only [Bool.and_eq_true, decide_eq_true_eq] at hc
      refine ⟨?_, c, n, rfl, hc.2⟩
      cases w <;> simp_all [byOperator]
    · rw [h0] at h1; cases h1
  | more n => cases s <;> cases w <;> simp_all [step, isOpen, byOperator, byHost]
  | finish r => cases s <;> cases w <;> simp_all [step, isOpen, byOperator, byHost]
  | prompt => cases s <;> cases w <;> simp_all [step, isOpen, byOperator, byHost]
  | settle n => cases s <;> cases w <;> simp_all [step, isOpen, byOperator, byHost]
  | witness e => cases s <;> cases w <;> simp_all [step, isOpen, byOperator, byHost]
  | claim => simp_all [step]

/-- A model, a child and a file change nothing of a goal, whatever they
send. -/
theorem others_change_nothing (s : State) (w : Who) (ev : Event)
    (hw : w = .model ∨ w = .child ∨ w = .file) : step s w ev = s := by
  rcases hw with h | h | h <;> subst h <;> cases ev <;> cases s <;>
    simp [step, byOperator, byHost]

/-- The model's own claim that the end is reached changes nothing, from
whoever it comes. -/
theorem claim_changes_nothing (s : State) (w : Who) : step s w .claim = s := rfl

/-- The host never changes what was approved: the check and the grant
stand, and what is left can only fall. -/
theorem host_keeps_the_terms (g g' : Goal) (ev : Event)
    (h : step (.open g) .host ev = .open g') :
    g'.check = g.check ∧ g'.granted = g.granted ∧ g'.left ≤ g.left := by
  cases ev with
  | set c n => simp [step, byOperator] at h; subst h; simp
  | more n => simp [step, byOperator] at h; subst h; simp
  | finish r => simp [step, byOperator] at h; subst h; simp
  | prompt => simp [step] at h; subst h; simp
  | settle n =>
    simp only [step, byHost, ite_true, State.open.injEq] at h
    subst h
    refine ⟨rfl, rfl, ?_⟩
    show (if n ≤ g.left then n else g.left) ≤ g.left
    split <;> omega
  | witness e =>
    simp only [step, byHost, Bool.true_and] at h
    split at h
    · cases h
    · simp at h; subst h; simp
  | claim => simp [step] at h; subst h; simp

/-- A goal is reached only by the host, on evidence that is met and
fresh: a receipt of its check filed after its approval. -/
theorem reached_needs_receipt (s : State) (w : Who) (ev : Event)
    (hs : s ≠ .ended .reached) (h : step s w ev = .ended .reached) :
    w = .host ∧ isOpen s = true ∧ ∃ e, ev = .witness e ∧ e.fact = .met ∧ e.fresh = true := by
  cases ev with
  | set c n =>
    simp only [step] at h
    split at h
    · cases h
    · exact absurd h hs
  | more n =>
    cases s with
    | none => simp [step] at h
    | ended k => simp [step] at h; subst h; exact absurd rfl hs
    | «open» g => simp only [step] at h; split at h <;> cases h
  | finish r =>
    cases s with
    | none => simp [step] at h
    | ended k => simp [step] at h; subst h; exact absurd rfl hs
    | «open» g =>
      simp only [step] at h
      split at h
      · cases r <;> simp at h
      · cases h
  | prompt =>
    cases s with
    | none => simp [step] at h
    | ended k =>
      simp only [step] at h
      split at h
      · cases h
      · simp at h; subst h; exact absurd rfl hs
    | «open» g => simp [step] at h
  | settle n =>
    cases s with
    | none => simp [step] at h
    | ended k => simp [step] at h; subst h; exact absurd rfl hs
    | «open» g => simp only [step] at h; split at h <;> cases h
  | witness e =>
    cases s with
    | none => simp [step] at h
    | ended k => simp [step] at h; subst h; exact absurd rfl hs
    | «open» g =>
      simp only [step] at h
      split at h
      · rename_i hc
        simp only [Bool.and_eq_true, proves, decide_eq_true_eq] at hc
        refine ⟨?_, rfl, e, rfl, hc.2.1, hc.2.2⟩
        cases w <;> simp_all [byHost]
      · cases h
  | claim => exact absurd h hs

/-- An open goal ends by word only by the operator. -/
theorem word_ends_by_operator (g : Goal) (w : Who) (ev : Event) (k : How)
    (hk : k ≠ .reached) (h : step (.open g) w ev = .ended k) : w = .operator := by
  cases ev with
  | set c n => simp only [step] at h; split at h <;> cases h
  | more n => simp only [step] at h; split at h <;> cases h
  | finish r =>
    simp only [step] at h
    split at h
    · cases w <;> simp_all [byOperator]
    · cases h
  | prompt => simp [step] at h
  | settle n => simp only [step] at h; split at h <;> cases h
  | witness e =>
    simp only [step] at h
    split at h
    · simp at h; exact absurd h.symm hk
    · cases h
  | claim => simp [step] at h

/-- The allowance grows only by the operator. -/
theorem allowance_grows_by_operator (s : State) (w : Who) (ev : Event)
    (h : leftOf s < leftOf (step s w ev)) : w = .operator := by
  cases w with
  | operator => rfl
  | model => rw [others_change_nothing s .model ev (Or.inl rfl)] at h; omega
  | child => rw [others_change_nothing s .child ev (Or.inr (Or.inl rfl))] at h; omega
  | file => rw [others_change_nothing s .file ev (Or.inr (Or.inr rfl))] at h; omega
  | host =>
    exfalso
    cases s with
    | none => cases ev <;> simp [step, byOperator, leftOf] at h
    | ended k => cases ev <;> simp [step, byOperator, leftOf] at h
    | «open» g =>
      cases hn : step (.open g) .host ev with
      | none => rw [hn] at h; simp [leftOf] at h
      | ended k => rw [hn] at h; simp [leftOf] at h
      | «open» g' =>
        have := (host_keeps_the_terms g g' ev hn).2.2
        rw [hn] at h
        simp only [leftOf] at h
        omega

/-- An ended goal stays ended until the operator acts. -/
theorem ended_until_operator (k : How) (w : Who) (ev : Event) (hw : w ≠ .operator) :
    step (.ended k) w ev = .ended k := by
  cases w with
  | operator => exact absurd rfl hw
  | model => exact others_change_nothing _ _ _ (Or.inl rfl)
  | child => exact others_change_nothing _ _ _ (Or.inr (Or.inl rfl))
  | file => exact others_change_nothing _ _ _ (Or.inr (Or.inr rfl))
  | host => cases ev <;> simp [step, byOperator]

/-! ## 2. One allowance for the whole goal -/

/-- The requests the root of a turn starts with: what the goal has left
while one is open, and the turn's own allowance otherwise. -/
def fuel (s : State) (turn : Nat) : Nat :=
  match s with
  | .open g => g.left
  | .none => turn
  | .ended _ => turn

/-- With no goal a turn has its own allowance, as today. -/
theorem no_goal_fuel_as_today (turn : Nat) (k : How) :
    fuel .none turn = turn ∧ fuel (.ended k) turn = turn := ⟨rfl, rfl⟩

/-- Under a goal a turn starts with what the goal has left, whoever
started it: a prompt, a wake and a refused stop do not start it again. -/
theorem goal_fuel_is_left (g : Goal) (turn : Nat) : fuel (.open g) turn = g.left := rfl

/-- One turn under a goal: it wants `want` requests, makes as many as the
goal has left, and settles with the rest. The state after, and the requests
made. -/
def turn (s : State) (want : Nat) : State × Nat :=
  match s with
  | .open g =>
    (step s .host (.settle (g.left - (if want ≤ g.left then want else g.left))),
      if want ≤ g.left then want else g.left)
  | .none => (s, 0)
  | .ended _ => (s, 0)

/-- Turns one after another, with no word of the operator between. -/
def turns : State → List Nat → State × Nat
  | s, [] => (s, 0)
  | s, w :: ws => ((turns (turn s w).1 ws).1, (turn s w).2 + (turns (turn s w).1 ws).2)

theorem turn_open (g : Goal) (want : Nat) :
    ∃ g', (turn (.open g) want).1 = .open g' ∧
      g'.left + (turn (.open g) want).2 = g.left := by
  refine ⟨{ g with left := g.left - (if want ≤ g.left then want else g.left) }, ?_, ?_⟩
  · simp only [turn, step, byHost, ite_true]
    congr 2
    split <;> split <;> omega
  · show g.left - (if want ≤ g.left then want else g.left) +
      (if want ≤ g.left then want else g.left) = g.left
    split <;> omega

/-- Requests are conserved: what the turns made and what is left are what
the goal had. No turn adds a request. -/
theorem turns_conserve (g : Goal) (ws : List Nat) :
    leftOf (turns (.open g) ws).1 + (turns (.open g) ws).2 = g.left := by
  induction ws generalizing g with
  | nil => simp [turns, leftOf]
  | cons w ws ih =>
    obtain ⟨g', hg, hsum⟩ := turn_open g w
    simp only [turns, hg]
    have := ih g'
    omega

/-- So every request of every turn under a goal is counted, and together
they stay within what the goal had. -/
theorem spent_within_left (g : Goal) (ws : List Nat) : (turns (.open g) ws).2 ≤ g.left := by
  have := turns_conserve g ws
  omega

/-- None at zero: a goal with nothing left gives no request. -/
theorem none_at_zero (g : Goal) (hz : g.left = 0) (ws : List Nat) :
    (turns (.open g) ws).2 = 0 := by
  have := spent_within_left g ws
  omega

/-! ## 3. What the stop site owes -/

/-- As `guard::Decision`. -/
inductive Decision where
  | pass
  | deny
  | ask
  deriving DecidableEq

/-- Whether the goal refuses a turn's end. `waiting`: the turn ends to wait
for something whose arrival starts a turn: a marked task of the main agent
runs, or a question to the operator is open. -/
def owes (s : State) (e : Evidence) (waiting : Bool) : Bool :=
  match s with
  | .open _ => !proves e && !waiting
  | .none => false
  | .ended _ => false

/-- The stop site's answer with the goal's word added. -/
def stop (site : Decision) (owed : Bool) : Decision :=
  match site, owed with
  | .pass, true => .deny
  | .pass, false => .pass
  | .deny, true => .deny
  | .deny, false => .deny
  | .ask, true => .ask
  | .ask, false => .ask

/-- A goal only refuses: it never turns a refusal of the stop site into a
pass. -/
theorem goal_only_refuses (site : Decision) (owed : Bool) (h : stop site owed = .pass) :
    site = .pass ∧ owed = false := by
  cases site <;> cases owed <;> simp_all [stop]

/-- With no goal the stop site answers as today. -/
theorem no_goal_same_stop (site : Decision) (e : Evidence) (waiting : Bool) (k : How) :
    stop site (owes .none e waiting) = site ∧ stop site (owes (.ended k) e waiting) = site := by
  cases site <;> simp [stop, owes]

/-- While the goal is open, not reached and nothing is waited for, no
turn settles, whatever the model said. -/
theorem open_unreached_never_settles (g : Goal) (e : Evidence) (site : Decision)
    (h : proves e = false) : stop site (owes (.open g) e false) ≠ .pass := by
  cases site <;> simp [stop, owes, h]

/-- A turn that waits is not held open: the goal does not make the model
spend requests while there is nothing to do. -/
theorem waiting_is_not_owed (s : State) (e : Evidence) : owes s e true = false := by
  cases s <;> simp [owes]

/-- A turn settles under an open goal only when it waits, or together
with the goal's end on a receipt. -/
theorem settles_only_reached_or_waiting (g : Goal) (e : Evidence) (waiting : Bool)
    (site : Decision) (h : stop site (owes (.open g) e waiting) = .pass) :
    waiting = true ∨ step (.open g) .host (.witness e) = .ended .reached := by
  have ho := (goal_only_refuses site _ h).2
  cases waiting with
  | true => exact Or.inl rfl
  | false =>
    right
    simp only [owes, Bool.not_false, Bool.and_true, Bool.not_eq_false'] at ho
    simp [step, byHost, ho]

/-- The bound of the one stop rule: the goal's number while one is open,
the plain one otherwise. `Calculus.Turn.stop_bounded` is over any bound. -/
def stops (s : State) (plain goal : Nat) : Nat :=
  match s with
  | .open _ => goal
  | .none => plain
  | .ended _ => plain

theorem no_goal_stop_bound_as_today (plain goal : Nat) (k : How) :
    stops .none plain goal = plain ∧ stops (.ended k) plain goal = plain := ⟨rfl, rfl⟩

/-- Under a goal the bound is the goal's. -/
theorem goal_sets_stop_bound (g : Goal) (plain goal : Nat) :
    stops (.open g) plain goal = goal := rfl

/-! ## 4. Whether the host may start a turn -/

/-- What the goal says of a turn the host would start. -/
def mayStart (s : State) : Bool :=
  match s with
  | .open g => decide (0 < g.left)
  | .none => true
  | .ended _ => false

/-- Whether a turn is started by the host: the task kernel
(`Calculus.Task.wakes`) decides, and the goal can only forbid. -/
def wake (task : Bool) (s : State) : Bool := task && mayStart s

/-- The goal starts nothing by itself. -/
theorem goal_starts_nothing (task : Bool) (s : State) (h : wake task s = true) :
    task = true := by
  cases task <;> simp_all [wake]

/-- No turn is started at zero. -/
theorem no_start_at_zero (g : Goal) (hz : g.left = 0) (task : Bool) :
    wake task (.open g) = false := by
  simp [wake, mayStart, hz]

/-- No turn is started after the goal's end, however it ended, until the
operator sends a prompt. -/
theorem no_start_after_end (k : How) (task : Bool) : wake task (.ended k) = false := by
  simp [wake, mayStart]

/-- The operator's prompt clears an ended goal, and only then may a wake
start a turn again. -/
theorem prompt_clears_the_end (k : How) :
    step (.ended k) .operator .prompt = .none ∧ mayStart .none = true := ⟨rfl, rfl⟩

/-- With no goal the task kernel alone decides, as today. -/
theorem no_goal_same_wake (task : Bool) : wake task .none = task := by
  cases task <;> rfl

/-! ## 5. The word, and the reason of a session that stands still -/

/-- How the main agent's last turn ended, or that none has run since the
session was opened. -/
inductive Ended where
  | settled
  | unsettled
  | declined
  | withheld
  | interrupted
  | failed
  | spent
  | none
  deriving DecidableEq

/-- Why a session with an open goal stands still. -/
inductive Reason where
  /-- The goal's requests are spent. -/
  | allowance
  /-- The model ended its turn with the goal open as often as the stop's
  bound allows. -/
  | endedEarly
  /-- The prompt site refused the prompt. -/
  | declined
  /-- A result could not be recorded. -/
  | withheld
  /-- The operator stopped the last turn. -/
  | stopped
  /-- The last request failed for good. -/
  | failed
  /-- Nothing has run since the session was opened again. -/
  | resumed
  /-- What was waited for ended, and nothing may wake. -/
  | unwoken
  deriving DecidableEq

inductive Word where
  | working
  | asking
  | waiting
  | held (r : Reason)
  | idle
  deriving DecidableEq

def reason (g : Goal) (last : Ended) : Reason :=
  if g.left = 0 then .allowance
  else match last with
    | .settled => .unwoken
    | .unsettled => .endedEarly
    | .declined => .declined
    | .withheld => .withheld
    | .interrupted => .stopped
    | .failed => .failed
    | .spent => .allowance
    | .none => .resumed

/-- The word of a session whose goal is open. `wakes`: a marked task runs
whose end the task kernel would let start a turn. -/
def said (g : Goal) (running asking wakes : Bool) (last : Ended) : Word :=
  if running then .working
  else if asking then .asking
  else if wakes && decide (0 < g.left) then .waiting
  else .held (reason g last)

/-- A session with an open goal is never idle. -/
theorem open_never_idle (g : Goal) (running asking wakes : Bool) (last : Ended) :
    said g running asking wakes last ≠ .idle := by
  unfold said
  split; · simp
  split; · simp
  split <;> simp

/-- A goal that is not worked on, not asked about and not waited for says
why. -/
theorem stopped_says_why (g : Goal) (wakes : Bool) (last : Ended)
    (h : wakes = false ∨ g.left = 0) :
    said g false false wakes last = .held (reason g last) := by
  rcases h with h | h <;> simp [said, h]

/-- At zero the reason is the allowance, whatever ended the last turn. -/
theorem spent_says_allowance (g : Goal) (wakes : Bool) (last : Ended) (hz : g.left = 0) :
    said g false false wakes last = .held .allowance := by
  simp [said, reason, hz]

/-- `waiting` is said only when the end of what is waited for can start a
turn. -/
theorem waiting_can_start (g : Goal) (running asking wakes : Bool) (last : Ended)
    (h : said g running asking wakes last = .waiting) : wake wakes (.open g) = true := by
  unfold said at h
  split at h; · cases h
  split at h; · cases h
  split at h
  · rename_i hw
    simpa [wake, mayStart] using hw
  · cases h

/-! ## Instances

Ground cases, each decided by evaluation. They show that no law above holds
only because its premise is never true, and they are what a mutant of a
definition breaks first. -/

section Instances

def g5 : Goal := ⟨7, 5, 5⟩
def met : Evidence := ⟨.met, true⟩
def stale : Evidence := ⟨.met, false⟩
def unmet : Evidence := ⟨.unmet, true⟩
def unknown : Evidence := ⟨.unknown, true⟩

example : step .none .operator (.set 7 5) = .open g5 := by decide
example : step .none .model (.set 7 5) = .none := by decide
example : step .none .host (.set 7 5) = .none := by decide
example : step .none .file (.set 7 5) = .none := by decide
example : step .none .operator (.set 7 0) = .none := by decide
example : step (.open g5) .operator (.more 3) = .open ⟨7, 8, 8⟩ := by decide
example : step (.open g5) .child (.more 3) = .open g5 := by decide
example : step (.open g5) .host (.more 3) = .open g5 := by decide
example : step (.open g5) .operator (.finish true) = .ended .said := by decide
example : step (.open g5) .operator (.finish false) = .ended .dropped := by decide
example : step (.open g5) .host (.finish true) = .open g5 := by decide
example : step (.open g5) .model .claim = .open g5 := by decide
example : step (.open g5) .host (.witness met) = .ended .reached := by decide
example : step (.open g5) .host (.witness stale) = .open g5 := by decide
example : step (.open g5) .host (.witness unmet) = .open g5 := by decide
example : step (.open g5) .host (.witness unknown) = .open g5 := by decide
example : step (.open g5) .model (.witness met) = .open g5 := by decide
example : step (.open g5) .host (.settle 2) = .open ⟨7, 5, 2⟩ := by decide
example : step (.open g5) .host (.settle 9) = .open g5 := by decide
example : step (.ended .reached) .operator .prompt = .none := by decide
example : step (.ended .reached) .host .prompt = .ended .reached := by decide

example : fuel (.open g5) 100 = 5 := by decide
example : fuel .none 100 = 100 := by decide
example : turn (.open g5) 2 = (.open ⟨7, 5, 3⟩, 2) := by decide
example : turn (.open g5) 9 = (.open ⟨7, 5, 0⟩, 5) := by decide
example : turns (.open g5) [2, 2, 2] = (.open ⟨7, 5, 0⟩, 5) := by decide

example : owes (.open g5) unmet false = true := by decide
example : owes (.open g5) stale false = true := by decide
example : owes (.open g5) unknown false = true := by decide
example : owes (.open g5) met false = false := by decide
example : owes (.open g5) unmet true = false := by decide
example : owes .none unmet false = false := by decide
example : stop .pass true = .deny := by decide
example : stop .pass false = .pass := by decide
example : stop .deny false = .deny := by decide
example : stop .ask false = .ask := by decide
example : stops (.open g5) 2 16 = 16 := by decide
example : stops .none 2 16 = 2 := by decide

example : wake true (.open g5) = true := by decide
example : wake false (.open g5) = false := by decide
example : wake true (.open ⟨7, 5, 0⟩) = false := by decide
example : wake true (.ended .dropped) = false := by decide
example : wake true .none = true := by decide

example : said g5 true false false .none = .working := by decide
example : said g5 false true false .settled = .asking := by decide
example : said g5 false false true .settled = .waiting := by decide
example : said g5 false false false .settled = .held .unwoken := by decide
example : said g5 false false false .unsettled = .held .endedEarly := by decide
example : said g5 false false false .interrupted = .held .stopped := by decide
example : said g5 false false false .failed = .held .failed := by decide
example : said g5 false false false .none = .held .resumed := by decide
example : said ⟨7, 5, 0⟩ false false true .settled = .held .allowance := by decide

end Instances

end Calculus.Goal
