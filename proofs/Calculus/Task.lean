import Calculus.Approval
import Calculus.Cover
/-!
# Background tasks (#951, docs/rfcs/2026-12-23-background-tasks.md)

Whether a command may be left running and with what, how it ends, when its
end is said and when it may wake the model. Starting and killing the
process is the host's: these laws say what it decides and remembers.
-/
namespace Calculus.Task

open Calculus.Grants (Grants)

/-- The main agent. -/
def main : Nat := 0

/-- The most ignored folders a task may write. -/
def folders : Nat := 16

inductive Stopper where
  | agent (name : Nat)
  | operator
  deriving DecidableEq

inductive How where
  | exit (code : Int) (whole : Bool)
  | stopped (by_ : Stopper)
  | ownerEnded
  | sessionEnded
  | limit
  | lost
  | notStarted
  deriving DecidableEq

inductive State where
  | running
  | ended (how : How)
  deriving DecidableEq

structure Task where
  id : Nat
  owner : Nat
  state : State
  told : Bool
  deriving DecidableEq

inductive Event where
  | exit (id : Nat) (code : Int) (whole : Bool)
  | stop (id : Nat) (by_ : Stopper)
  | ownerEnded (owner : Nat)
  | sessionEnded
  | notStarted (id : Nat)
  | clock (id ran limit : Nat)

/-- The state an event gives a running task. -/
def after (t : Task) : Event → State
  | .exit id code whole => if id = t.id then .ended (.exit code whole) else .running
  | .stop id who => if id = t.id then .ended (.stopped who) else .running
  | .ownerEnded owner => if owner = t.owner then .ended .ownerEnded else .running
  | .sessionEnded => .ended .sessionEnded
  | .notStarted id => if id = t.id then .ended .notStarted else .running
  | .clock id ran limit => if id = t.id ∧ limit ≤ ran then .ended .limit else .running

/-- A stop or an exit of another number gives a task nothing. -/
theorem after_names_identity (t : Task) (k : Nat) (h : k ≠ t.id) (who : Stopper) (code : Int)
    (whole : Bool) : after t (.stop k who) = .running ∧ after t (.exit k code whole) = .running := by
  simp [after, h]

/-- The task after an event: an ended one keeps its end. -/
def apply (t : Task) (e : Event) : Task :=
  match t.state with
  | .ended _ => t
  | .running => { t with state := after t e }

/-- Whether output is still taken from the task. -/
def takes (t : Task) : Bool := decide (t.state = .running)

/-- Whether an agent may read, wait for or stop a task of `owner`, whose
ancestors are `above`. -/
def may (actor owner : Nat) (above : List Nat) : Bool :=
  decide (actor = owner) || decide (actor ∈ above)

structure Asked where
  worker : Run.Worker
  held : Grants
  contained : Tri
  write : Bool
  network : Bool
  folders : Bool
  outside : Bool
  approved : Run.Approved

structure Limits where
  session : Nat
  agent : Nat

structure Place where
  owner : Nat
  ownerLive : Bool
  sessionLive : Bool
  limits : Limits

inductive Refusal where
  | run (why : Run.Barred)
  | outside | writes | ownerEnded | sessionEnded | sessionFull | agentFull | noNumber
  deriving DecidableEq

inductive Start where
  | started (id : Nat) (writable : List Nat) (network : Bool)
  | refused (why : Refusal)
  deriving DecidableEq

/-- A limit a project file may lower and never raise. -/
def lower (project : Option Nat) (operator : Nat) : Nat :=
  match project with
  | some l => if l < operator then l else operator
  | none => operator

def writes (named : List Approval.Folder) : Bool := named.any (·.write)

def running (roster : List Task) : Nat := roster.countP takes

def runningFor (roster : List Task) (owner : Nat) : Nat :=
  roster.countP fun t => takes t && decide (t.owner = owner)

/-- The highest number the session has used. -/
def highest (roster : List Task) : Nat := roster.foldl (fun h t => max h t.id) 0

/-- The ignored folders a task may write. -/
def first (ignored : List Nat) : List Nat := ignored.take folders

/-- Whether a command may be left running. `top` is the last number there is. -/
def start (top : Nat) (a : Asked) (named : List Approval.Folder) (ignored : List Nat)
    (roster : List Task) (p : Place) : Start :=
  if a.outside = true then .refused .outside
  else match Run.admit a.worker a.held a.contained a.write a.network a.folders a.outside a.approved with
  | .refused why => .refused (.run why)
  | .run write network _ _ =>
    if writes named = true then .refused .writes
    else if p.sessionLive = false then .refused .sessionEnded
    else if p.ownerLive = false then .refused .ownerEnded
    else if p.limits.session ≤ running roster then .refused .sessionFull
    else if p.limits.agent ≤ runningFor roster p.owner then .refused .agentFull
    else if highest roster = top then .refused .noNumber
    else .started (highest roster + 1) (if write = true then first ignored else []) network

/-- Whether the task's end is to be said to `reader`. -/
def due (t : Task) (reader : Nat) : Bool :=
  !takes t && !t.told && decide (t.owner = reader)

/-- The task after `reader` was told of it. -/
def noted (t : Task) (reader : Nat) : Task := { t with told := t.told || due t reader }

/-- The task as a resumed session finds it. -/
def resumed (t : Task) (ownerLive : Bool) : Task :=
  { t with
    owner := if ownerLive = true then t.owner else main
    state := match t.state with
      | .ended how => .ended how
      | .running => .ended .lost }

/-- What is read of a task covers. -/
def cover (t : Task) (run : Cover.Cover) : Cover.Cover := if takes t = true then .unknown else run

inductive Sitting where
  | terminal | driven | headless
  deriving DecidableEq

inductive Last where
  | byItself | stopped | failed
  deriving DecidableEq

structure Quiet where
  sitting : Sitting
  idle : Bool
  last : Last
  wakes : Nat
  limit : Nat
  on : Bool

/-- A project file can turn waking off and not on. -/
def waking (project operator : Bool) : Bool := project && operator

/-- Whether this task's end may wake the model. -/
def wakes (t : Task) (q : Quiet) : Bool :=
  q.on && decide (q.sitting = .terminal) && q.idle && decide (q.last = .byItself)
    && decide (q.wakes < q.limit) && due t main && decide (t.state ≠ .ended .notStarted)
    && decide (t.state ≠ .ended (.stopped .operator))

/-- The count of wakes as a turn begins, up to the last number there is. -/
def counted (top wakes : Nat) (byOperator : Bool) : Nat :=
  if byOperator = true then 0 else if wakes < top then wakes + 1 else wakes

/-! ## Starting -/

/-- A task's folders are some of the ignored ones, and at most sixteen. -/
theorem first_within (ignored : List Nat) :
    (∀ f ∈ first ignored, f ∈ ignored) ∧ (first ignored).length ≤ folders :=
  ⟨fun _ hf => List.mem_of_mem_take hf, List.length_take_le _ _⟩

/-- A task starts only where its foreground `run` would, contained, with no
more network than that run has. -/
theorem task_within_run {top a named ignored roster p id writable network}
    (h : start top a named ignored roster p = .started id writable network) :
    ∃ write folders', Run.admit a.worker a.held a.contained a.write a.network a.folders a.outside
      a.approved = .run write network folders' true ∧ (writable ≠ [] → write = true) := by
  unfold start at h
  split at h
  · cases h
  rename_i ho
  generalize hr : Run.admit a.worker a.held a.contained a.write a.network a.folders a.outside
    a.approved = r at h
  cases r with
  | refused why => cases h
  | run write network' folders' contained =>
    simp only at h
    repeat' split at h
    all_goals (try cases h)
    all_goals
      have o : a.outside = false := by simpa using ho
      have k := (Run.contained_when_not_asked a.worker a.held a.contained a.write a.network a.folders
        a.approved _ _ _ _ (o ▸ hr)).1
      refine ⟨write, folders', k ▸ rfl, fun hne => ?_⟩
      cases hw : write
      · simp_all
      · rfl

/-- Never a task for a call that asked to leave the sandbox, or where
containment is not available. -/
theorem task_always_contained {top a named ignored roster p id writable network}
    (h : start top a named ignored roster p = .started id writable network) :
    a.outside = false ∧ a.contained = .yes := by
  unfold start at h
  split at h
  · cases h
  rename_i ho
  generalize hr : Run.admit a.worker a.held a.contained a.write a.network a.folders a.outside
    a.approved = r at h
  cases r with
  | refused why => cases h
  | run write network' folders' contained =>
    simp only at h
    repeat' split at h
    all_goals (try cases h)
    all_goals
      have o : a.outside = false := by simpa using ho
      exact ⟨o, (Run.contained_when_not_asked a.worker a.held a.contained a.write a.network
        a.folders a.approved _ _ _ _ (o ▸ hr)).2⟩

/-- A call that asks to write a named folder never starts a task. -/
theorem named_write_never_starts (top a named ignored roster p id writable network)
    (w : writes named = true) : start top a named ignored roster p ≠ .started id writable network := by
  intro h
  unfold start at h
  split at h
  · cases h
  rename_i ho
  generalize hr : Run.admit a.worker a.held a.contained a.write a.network a.folders a.outside
    a.approved = r at h
  cases r with
  | refused why => cases h
  | run write network' folders' contained =>
    simp only at h
    repeat' split at h
    all_goals (try cases h)
    all_goals simp_all

/-- A task writes only ignored folders, at most sixteen, and no named one.
The tree is in no start. -/
theorem task_tree_read_only {top a named ignored roster p id writable network}
    (h : start top a named ignored roster p = .started id writable network) :
    (∀ f ∈ writable, f ∈ ignored) ∧ writable.length ≤ folders := by
  unfold start at h
  split at h
  · cases h
  rename_i ho
  generalize hr : Run.admit a.worker a.held a.contained a.write a.network a.folders a.outside
    a.approved = r at h
  cases r with
  | refused why => cases h
  | run write network' folders' contained =>
    simp only at h
    repeat' split at h
    all_goals (try cases h)
    all_goals first
      | exact ⟨fun f hf => List.mem_of_mem_take (show f ∈ ignored.take folders from hf),
          show (ignored.take folders).length ≤ folders from List.length_take_le _ _⟩
      | exact ⟨fun f hf => absurd hf List.not_mem_nil, Nat.zero_le _⟩

/-- A start is made only below both limits. -/
theorem limits_hold {top a named ignored roster p id writable network}
    (h : start top a named ignored roster p = .started id writable network) :
    running roster < p.limits.session ∧ runningFor roster p.owner < p.limits.agent := by
  unfold start at h
  split at h
  · cases h
  rename_i ho
  generalize hr : Run.admit a.worker a.held a.contained a.write a.network a.folders a.outside
    a.approved = r at h
  cases r with
  | refused why => cases h
  | run write network' folders' contained =>
    simp only at h
    repeat' split at h
    all_goals (try cases h)
    all_goals exact ⟨by omega, by omega⟩

/-- A project file only lowers a limit. -/
theorem lower_never_raises (project : Option Nat) (operator : Nat) :
    lower project operator ≤ operator := by
  unfold lower
  split
  · split <;> omega
  · omega

/-- No task starts for an agent or a session that has ended. -/
theorem no_start_after_end (top a named ignored roster p id writable network)
    (e : p.ownerLive = false ∨ p.sessionLive = false) :
    start top a named ignored roster p ≠ .started id writable network := by
  intro h
  unfold start at h
  split at h
  · cases h
  rename_i ho
  generalize hr : Run.admit a.worker a.held a.contained a.write a.network a.folders a.outside
    a.approved = r at h
  cases r with
  | refused why => cases h
  | run write network' folders' contained =>
    simp only at h
    repeat' split at h
    all_goals (try cases h)
    all_goals (rcases e with e | e <;> simp_all)

/-- The highest number is at least the seed and every number taken in. -/
theorem le_foldl_max (roster : List Task) (seed : Nat) :
    seed ≤ roster.foldl (fun h t => max h t.id) seed ∧
    ∀ t ∈ roster, t.id ≤ roster.foldl (fun h t => max h t.id) seed := by
  induction roster generalizing seed with
  | nil => simp
  | cons x xs ih =>
    have := ih (max seed x.id)
    refine ⟨by simp only [List.foldl_cons]; omega, fun t ht => ?_⟩
    simp only [List.foldl_cons]
    rcases List.mem_cons.mp ht with rfl | ht
    · omega
    · exact this.2 t ht

/-- No number the session has used is above the highest. -/
theorem highest_bounds (roster : List Task) : ∀ t ∈ roster, t.id ≤ highest roster :=
  (le_foldl_max roster 0).2

/-- A new task's number is above every number the session has used. -/
theorem number_fresh {top a named ignored roster p id writable network}
    (h : start top a named ignored roster p = .started id writable network) :
    ∀ t ∈ roster, t.id < id := by
  intro t ht
  have := (le_foldl_max roster 0).2 t ht
  unfold start at h
  split at h
  · cases h
  rename_i ho
  generalize hr : Run.admit a.worker a.held a.contained a.write a.network a.folders a.outside
    a.approved = r at h
  cases r with
  | refused why => cases h
  | run write network' folders' contained =>
    simp only at h
    repeat' split at h
    all_goals (try cases h)
    all_goals (unfold highest; omega)

/-! ## Ending -/

/-- An ended task keeps its end under every later event. -/
theorem ends_once (t : Task) (e : Event) (h : takes t = false) : apply t e = t := by
  unfold apply
  split
  · rfl
  · rename_i hs; simp [takes, hs] at h

/-- So under any number of them: two ends that arrive together leave the
first. -/
theorem first_end_stands (t : Task) (e : Event) (es : List Event) (h : takes (apply t e) = false) :
    (e :: es).foldl apply t = apply t e := by
  have still : ∀ x, apply (apply t e) x = apply t e := by
    intro x
    generalize apply t e = u at h ⊢
    cases hs : u.state with
    | running => simp [takes, hs] at h
    | ended how => simp [apply, hs]
  have keeps : ∀ es : List Event, es.foldl apply (apply t e) = apply t e := by
    intro es
    induction es with
    | nil => rfl
    | cons x xs ih => rw [List.foldl_cons, still x]; exact ih
  rw [List.foldl_cons]
  exact keeps es

/-- A stop ends the task it names and no other. -/
theorem stop_names_identity (t : Task) (k : Nat) (who : Stopper) (h : k ≠ t.id) :
    apply t (.stop k who) = t := by
  unfold apply
  split
  · rfl
  · rename_i hs; cases t; simp_all [after]

/-- An agent handles its own tasks and its descendants' and no others. -/
theorem only_own_or_below (actor owner : Nat) (above : List Nat) :
    may actor owner above = true ↔ actor = owner ∨ actor ∈ above := by
  simp [may]

/-- The clock ends a task only at its limit. -/
theorem limit_ends_at_limit (t : Task) (id ran limit : Nat)
    (h : apply t (.clock id ran limit) ≠ t) : id = t.id ∧ limit ≤ ran := by
  unfold apply at h
  split at h
  · exact absurd rfl h
  · rename_i hs
    by_cases hc : id = t.id ∧ limit ≤ ran
    · exact hc
    · cases t; simp_all [after]

/-- An agent's end ends every task it owns. -/
theorem owner_end_ends (t : Task) : takes (apply t (.ownerEnded t.owner)) = false := by
  unfold apply
  split
  · rename_i hs; simp [takes, hs]
  · simp [takes, after]

/-- The session's end ends every task. -/
theorem session_end_ends (t : Task) : takes (apply t .sessionEnded) = false := by
  unfold apply
  split
  · rename_i hs; simp [takes, hs]
  · simp [takes, after]

/-- No output is taken once a task has ended. -/
theorem no_output_after_end (t : Task) (e : Event) (h : takes t = false) :
    takes (apply t e) = false := by
  cases hs : t.state with
  | running => simp [takes, hs] at h
  | ended how => simp [apply, takes, hs]

/-! ## Saying it -/

/-- A start that failed is heard only by a running task of that number: it
ends it and frees its place. -/
theorem not_started_only_from_running (t : Task) (id : Nat) :
    (takes t = true → id = t.id →
      (apply t (.notStarted id)).state = .ended .notStarted ∧
      takes (apply t (.notStarted id)) = false) ∧
    (takes t = false → apply t (.notStarted id) = t) ∧
    (id ≠ t.id → apply t (.notStarted id) = t) := by
  obtain ⟨tid, owner, state, told⟩ := t
  cases state <;> simp_all [apply, after, takes]

/-- An exit that comes after a start failed changes nothing. -/
theorem exit_after_not_started_changes_nothing (t : Task) (h : takes t = true) (k : Nat)
    (code : Int) (whole : Bool) :
    apply (apply t (.notStarted t.id)) (.exit k code whole) = apply t (.notStarted t.id) :=
  ends_once _ _ ((not_started_only_from_running t t.id).1 h rfl).2

/-- A note is owed for an ended, untold task of the reader's and no other. -/
theorem told_only_own (t : Task) (reader : Nat) (h : due t reader = true) :
    takes t = false ∧ t.told = false ∧ t.owner = reader := by
  simpa [due, and_assoc] using h

/-- A task that was said is never owed again. -/
theorem told_once (t : Task) (reader : Nat) (h : due t reader = true) :
    ∀ other, due (noted t reader) other = false := by
  intro other
  simp [due, noted] at h ⊢
  simp [h]

/-- What is said stays said: no event and no later telling unsays it. -/
theorem told_stays (t : Task) (e : Event) (reader : Nat) (h : t.told = true) :
    (apply t e).told = true ∧ (noted t reader).told = true := by
  refine ⟨?_, by simp [noted, h]⟩
  unfold apply
  split <;> simp [h]

/-- When an agent ends, each task of its not yet said is owed to that
ending, ended now or before: the spawn result carries it. -/
theorem orphan_told_to_parent (t : Task) (h : t.told = false) :
    due (apply t (.ownerEnded t.owner)) t.owner = true := by
  cases hs : t.state <;> simp [apply, after, due, takes, hs, h]

/-- A resumed session shows no task as running, keeps an end it had, shows
what was lost as lost and remembers what was said. -/
theorem resumed_never_live (t : Task) (live : Bool) :
    takes (resumed t live) = false ∧ (resumed t live).told = t.told ∧
    (t.state = .running → (resumed t live).state = .ended .lost) ∧
    (∀ how, t.state = .ended how → (resumed t live).state = .ended how) := by
  cases h : t.state <;> simp [resumed, takes, h]

/-- An agent that is gone leaves its untold ends to the main agent. -/
theorem gone_owner_leaves_main (t : Task) : (resumed t false).owner = main := by
  simp [resumed]

/-- What is read of a running task witnesses no `saw:` requirement. -/
theorem running_never_saw (t : Task) (run : Cover.Cover) (recorded whole : Bool)
    (h : takes t = true) : Cover.saw (cover t run) recorded whole = false := by
  simp [cover, h, Cover.unknown_never_saw]

/-! ## Waking -/

/-- A wake needs waking on, a terminal, an idle session, a turn that ended
by itself, room under the bound, and an untold end of the main agent's. -/
theorem wake_only_when_due (t : Task) (q : Quiet) (h : wakes t q = true) :
    q.on = true ∧ q.sitting = .terminal ∧ q.idle = true ∧ q.last = .byItself ∧ q.wakes < q.limit ∧
    takes t = false ∧ t.told = false ∧ t.owner = main := by
  simp only [wakes, Bool.and_eq_true, decide_eq_true_eq] at h
  obtain ⟨⟨⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h5⟩, h6⟩, _⟩, _⟩ := h
  have := told_only_own t main h6
  exact ⟨h1, h2, h3, h4, h5, this⟩

/-- Never a wake with waking off, and a project file cannot turn it on. -/
theorem wake_off (t : Task) (q : Quiet) (project operator : Bool) :
    (q.on = false → wakes t q = false) ∧ (waking project operator = true → operator = true) := by
  refine ⟨fun h => by simp [wakes, h], fun h => ?_⟩
  simp only [waking, Bool.and_eq_true] at h
  exact h.2

/-- The end of a start that failed wakes nobody. -/
theorem not_started_never_wakes (t : Task) (q : Quiet) (h : t.state = .ended .notStarted) :
    wakes t q = false := by
  simp [wakes, h]

/-- A task the operator stopped wakes nobody: they know it ended. -/
theorem operator_stop_never_wakes (t : Task) (q : Quiet)
    (h : t.state = .ended (.stopped .operator)) : wakes t q = false := by
  simp [wakes, h]

/-- A woken turn never starts the count again. -/
theorem woken_turn_keeps_count (top n : Nat) : n ≤ counted top n false := by
  unfold counted
  simp only [Bool.false_eq_true, ↓reduceIte]
  split <;> omega

/-- A turn: the operator's, or one a task's end woke. -/
inductive Turn where
  | operator
  | woken (t : Task) (q : Quiet)

/-- The count after a turn. A wake that is refused starts none. -/
def turn (top limit count : Nat) : Turn → Nat
  | .operator => counted top count true
  | .woken t q => if wakes t { q with wakes := count, limit } = true then counted top count false else count

/-- Over any run of turns the wakes since the operator's last prompt stay
within the limit. -/
theorem wake_bounded (top limit : Nat) (turns : List Turn) :
    turns.foldl (turn top limit) 0 ≤ limit := by
  have step : ∀ (count : Nat) (x : Turn), count ≤ limit → turn top limit count x ≤ limit := by
    intro count x h
    cases x with
    | operator => simp [turn, counted]
    | woken t q =>
      simp only [turn]
      split
      · rename_i hw
        have := (wake_only_when_due _ _ hw).2.2.2.2.1
        simp only [counted, Bool.false_eq_true, ↓reduceIte] at this ⊢
        split <;> omega
      · exact h
  have all : ∀ count, count ≤ limit → turns.foldl (turn top limit) count ≤ limit := by
    induction turns with
    | nil => intro count h; simpa using h
    | cons x xs ih => intro count h; exact ih _ (step count x h)
  exact all 0 (Nat.zero_le _)

/-! ## Over a session -/

/-- What a session holds of its tasks: every one it has had, the agents that
have ended and whether it has. -/
structure World where
  roster : List Task
  gone : List Nat
  over : Bool

inductive Move where
  | start (a : Asked) (named : List Approval.Folder) (ignored : List Nat) (owner : Nat)
  | ends (e : Event)
  | note (reader : Nat)

/-- The agents an event ends. -/
def goneBy : Event → List Nat
  | .ownerEnded a => [a]
  | _ => []

/-- One step of a session. The live flags of a start are read from what has
ended. -/
def move (top : Nat) (limits : Limits) (w : World) : Move → World
  | .start a named ignored owner =>
    match start top a named ignored w.roster ⟨owner, decide (owner ∉ w.gone), !w.over, limits⟩ with
    | .started id _ _ => { w with roster := w.roster ++ [⟨id, owner, .running, false⟩] }
    | .refused _ => w
  | .ends e =>
    { roster := w.roster.map (apply · e)
      gone := goneBy e ++ w.gone
      over := w.over || (match e with | .sessionEnded => true | _ => false) }
  | .note reader => { w with roster := w.roster.map (noted · reader) }

/-- What holds of every session. -/
structure Sound (limits : Limits) (w : World) : Prop where
  session : running w.roster ≤ limits.session
  agent : ∀ a, runningFor w.roster a ≤ limits.agent
  owned : ∀ t ∈ w.roster, takes t = true → t.owner ∉ w.gone ∧ w.over = false
  numbers : (w.roster.map (·.id)).Nodup

/-- A task that still takes output after an event took it before. -/
theorem takes_apply (t : Task) (e : Event) (h : takes (apply t e) = true) :
    takes t = true ∧ (apply t e).owner = t.owner := by
  refine ⟨?_, by unfold apply; split <;> rfl⟩
  cases ht : takes t
  · rw [ends_once t e ht, ht] at h; cases h
  · rfl

/-- Changing tasks never raises a count they can only leave. -/
theorem countP_map_le (f : Task → Task) (p : Task → Bool) (l : List Task)
    (h : ∀ t, p (f t) = true → p t = true) : (l.map f).countP p ≤ l.countP p := by
  rw [List.countP_map]
  exact List.countP_mono_left fun t _ => h t

/-- Over any run of a session: never more running than the limits, none
whose owner or session has ended, and no number used twice. -/
theorem session_sound (top : Nat) (limits : Limits) (moves : List Move) :
    Sound limits (moves.foldl (move top limits) ⟨[], [], false⟩) := by
  have step : ∀ (w : World) (m : Move), Sound limits w → Sound limits (move top limits w m) := by
    intro w m h
    cases m with
    | start a named ignored owner =>
      simp only [move]
      split
      · rename_i id writable network hs
        have room := limits_hold hs
        have fresh := number_fresh hs
        have live : owner ∉ w.gone ∧ w.over = false := by
          have refused := no_start_after_end top a named ignored w.roster
            ⟨owner, decide (owner ∉ w.gone), !w.over, limits⟩ id writable network
          refine ⟨fun gone => refused (Or.inl (by simp [gone])) hs, ?_⟩
          cases over : w.over
          · rfl
          · exact absurd hs (refused (Or.inr (by simp [over])))
        refine ⟨?_, fun x => ?_, fun t ht htk => ?_, ?_⟩
        · have := room.1
          simp only [running, List.countP_append, List.countP_cons, List.countP_nil] at this ⊢
          split <;> omega
        · have := h.agent x
          have new := room.2
          simp only [runningFor, List.countP_append, List.countP_cons, List.countP_nil] at this new ⊢
          by_cases hx : owner = x
          · subst hx; split <;> omega
          · simp [hx]; omega
        · rcases List.mem_append.mp ht with ht | ht
          · exact h.owned t ht htk
          · simp only [List.mem_singleton] at ht
            subst ht; exact live
        · simp only [List.map_append, List.map_cons, List.map_nil]
          refine List.nodup_append.mpr ⟨h.numbers, by simp, fun x hx y hy => ?_⟩
          obtain ⟨t, ht, rfl⟩ := List.mem_map.mp hx
          simp only [List.mem_singleton] at hy
          subst hy
          exact Nat.ne_of_lt (fresh t ht)
      · exact h
    | ends e =>
      refine ⟨?_, fun x => ?_, fun t ht htk => ?_, ?_⟩
      · exact Nat.le_trans (countP_map_le _ _ _ fun t ht => (takes_apply t e ht).1) h.session
      · refine Nat.le_trans (countP_map_le _ _ _ fun t ht => ?_) (h.agent x)
        simp only [Bool.and_eq_true, decide_eq_true_eq] at ht ⊢
        have := takes_apply t e ht.1
        exact ⟨this.1, this.2 ▸ ht.2⟩
      · obtain ⟨old, hold, rfl⟩ := List.mem_map.mp ht
        have was := takes_apply old e htk
        have owned := h.owned old hold was.1
        rw [was.2]
        refine ⟨?_, ?_⟩
        · simp only [move, List.mem_append, not_or]
          refine ⟨?_, owned.1⟩
          cases e <;> simp only [goneBy, List.mem_singleton, List.not_mem_nil, not_false_eq_true]
          rename_i a
          intro hx
          have ended := owner_end_ends old
          rw [hx] at ended
          rw [ended] at htk
          cases htk
        · cases e <;> simp only [move, owned.2, Bool.or_false]
          rw [session_end_ends old] at htk
          cases htk
      · have same : (w.roster.map (apply · e)).map (·.id) = w.roster.map (·.id) := by
          rw [List.map_map]
          refine List.map_congr_left fun t _ => ?_
          simp only [Function.comp, apply]
          split <;> rfl
        simpa [move, same] using h.numbers
    | note reader =>
      have keeps : ∀ t : Task, takes (noted t reader) = takes t ∧ (noted t reader).owner = t.owner ∧
          (noted t reader).id = t.id := fun t => ⟨rfl, rfl, rfl⟩
      refine ⟨?_, fun x => ?_, fun t ht htk => ?_, ?_⟩
      · exact Nat.le_trans (countP_map_le _ _ _ fun t ht => ht) h.session
      · exact Nat.le_trans (countP_map_le _ _ _ fun t ht => ht) (h.agent x)
      · obtain ⟨old, hold, rfl⟩ := List.mem_map.mp ht
        exact h.owned old hold htk
      · have same : (w.roster.map (noted · reader)).map (·.id) = w.roster.map (·.id) := by
          rw [List.map_map]; rfl
        simpa [move, same] using h.numbers
  have all : ∀ w, Sound limits w → Sound limits (moves.foldl (move top limits) w) := by
    induction moves with
    | nil => intro w h; simpa using h
    | cons m ms ih => intro w h; exact ih _ (step w m h)
  exact all _ ⟨by simp [running], by simp [runningFor], by simp, by simp⟩

end Calculus.Task
