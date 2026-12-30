import Calculus.Authority
import Calculus.Cover
/-!
# Background tasks (#951, #1745, docs/rfcs/2026-12-23-background-tasks.md)

Whether a command may be left running and with what, how it ends, when its
end is said and when it may wake the model. Starting and killing the
process is the host's: these laws say what it decides and remembers.
The lifecycle carries a `Kind` parameter (#1745) that no law reads.
-/
namespace Calculus.Task

/-- The main agent. -/
def main : Nat := 0

/-- The most ignored folders a task may write. -/
def folders : Nat := 16

/-- What kind of started work a handle tracks (#1745). No lifecycle law reads it. -/
inductive Kind where
  | task | child | question
  deriving DecidableEq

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
  kind : Kind
  state : State
  told : Bool
  marked : Bool
  attended : Bool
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

structure Limits where
  session : Nat
  agent : Nat

structure Place where
  owner : Nat
  ownerLive : Bool
  sessionLive : Bool
  limits : Limits

inductive Refusal where
  | run (why : Authority.NoStart)
  | outside | writes | ownerEnded | sessionEnded | sessionFull | agentFull | noNumber
  deriving DecidableEq

inductive Start where
  | started (id : Nat) (contained : Bool) (writable : List Nat) (network : Bool)
  | refused (why : Refusal)
  deriving DecidableEq

/-- A limit a project file may lower and never raise. -/
def lower (project : Option Nat) (operator : Nat) : Nat :=
  match project with
  | some l => if l < operator then l else operator
  | none => operator

/-- Whether any bound folder asks for writing. -/
def writes (bs : List Authority.Bind) : Bool := bs.any (·.write)

def running (roster : List Task) : Nat := roster.countP takes

def runningFor (roster : List Task) (owner : Nat) : Nat :=
  roster.countP fun t => takes t && decide (t.owner = owner)

/-- The highest number the session has used. -/
def highest (roster : List Task) : Nat := roster.foldl (fun h t => max h t.id) 0

/-- The ignored folders a task may write. -/
def first (ignored : List Nat) : List Nat := ignored.take folders

/-- Place, limit and numbering checks shared by contained and open starts. -/
def admitPlace (top : Nat) (isContained write network : Bool) (ignored : List Nat)
    (roster : List Task) (p : Place) : Start :=
  if p.sessionLive = false then .refused .sessionEnded
  else if p.ownerLive = false then .refused .ownerEnded
  else if p.limits.session ≤ running roster then .refused .sessionFull
  else if p.limits.agent ≤ runningFor roster p.owner then .refused .agentFull
  else if highest roster = top then .refused .noNumber
  else .started (highest roster + 1) isContained
    (if isContained = true ∧ write = true then first ignored else []) network

/-- Whether a command may be left running, judged over the permit of #1352
(`Authority.binds`). `freeBy` is who granted a free run; only `open` mode
starts a task outside the sandbox. `top` is the last number there is. -/
def start (top : Nat) (held : List Authority.Effect) (freeBy : Option Authority.By)
    (contained : Tri) (ignored : List Nat) (roster : List Task) (p : Place) : Start :=
  match Authority.binds held contained with
  | .refused why => .refused (.run why)
  | .free =>
    if freeBy = some (.mode .open) then admitPlace top false false true ignored roster p
    else .refused .outside
  | .contained write network bs =>
    if writes bs = true then .refused .writes
    else admitPlace top true write network ignored roster p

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

/-- Whether a wake for this task counts against the wake limit: attended
waits (started in a turn the operator's prompt began) are free. -/
def countsWake (t : Task) : Bool := !t.attended

/-- Whether this task's end may wake the model. -/
def wakes (t : Task) (q : Quiet) : Bool :=
  q.on && decide (q.sitting = .terminal) && q.idle && decide (q.last = .byItself)
    && t.marked && (t.attended || decide (q.wakes < q.limit))
    && due t main && decide (t.state ≠ .ended .notStarted)
    && decide (t.state ≠ .ended (.stopped .operator))

/-- The count of wakes as a turn begins, up to the last number there is. -/
def counted (top wakes : Nat) (byOperator anyUnattended : Bool) : Nat :=
  if byOperator = true then 0
  else if anyUnattended = true ∧ wakes < top then wakes + 1
  else wakes

/-- Which non-person source tries to wake the main agent (#1840): all three
draw on the single wake counter (`wakeBound = 3`). -/
inductive WakeSource where
  | markedTask | handedOver | outsideMail
  deriving DecidableEq

/-- Whether any non-person wake source may start a turn of the main agent
under the single wake counter (#1840). -/
def canWakeAny (_source : WakeSource) (enabled idle : Bool) (last : Last)
    (wakes limit : Nat) : Bool :=
  enabled && idle && decide (last = .byItself) && decide (wakes < limit)

/-- Advance the single wake counter after a non-person wake, or reset it to 0
on the operator's next prompt (#1840). -/
def stepWake (top wakes : Nat) (byOperator woke : Bool) : Nat :=
  if byOperator = true then 0
  else if woke = true ∧ wakes < top then wakes + 1
  else wakes

/-- No non-person wake source wakes after the operator stopped the turn. -/
theorem unified_wake_never_after_stop (src : WakeSource) (enabled idle : Bool)
    (wakes limit : Nat) :
    canWakeAny src enabled idle .stopped wakes limit = false := by
  simp [canWakeAny]

/-- All three non-person wake sources obey the exact same gate. -/
theorem unified_wake_source_blind (s1 s2 : WakeSource) (enabled idle : Bool)
    (last : Last) (wakes limit : Nat) :
    canWakeAny s1 enabled idle last wakes limit =
      canWakeAny s2 enabled idle last wakes limit := rfl

/-- Only the operator's prompt resets the unified wake counter. -/
theorem unified_wake_reset_only_by_operator (top wakes : Nat) (woke : Bool) :
    stepWake top wakes true woke = 0 ∧ wakes ≤ stepWake top wakes false woke := by
  refine ⟨by simp [stepWake], ?_⟩
  unfold stepWake
  simp only [Bool.false_eq_true, ↓reduceIte]
  split <;> omega

/-- A step of the unified wake counter across all three non-person sources. -/
inductive AnyWakeTurn where
  | operator
  | nonPerson (src : WakeSource) (enabled idle : Bool) (last : Last)

def anyWakeStep (top limit count : Nat) : AnyWakeTurn → Nat
  | .operator => stepWake top count true false
  | .nonPerson src enabled idle last =>
    if canWakeAny src enabled idle last count limit = true then
      stepWake top count false true
    else count

/-- One step of any non-person wake source keeps the single counter within `limit`. -/
theorem unified_wake_step_bounded (top limit count : Nat) (src : WakeSource)
    (enabled idle : Bool) (last : Last) (h : count ≤ limit) :
    (if canWakeAny src enabled idle last count limit = true
     then stepWake top count false true else count) ≤ limit := by
  split
  · rename_i hw
    simp only [canWakeAny, Bool.and_eq_true, decide_eq_true_eq] at hw
    have hlt : count < limit := hw.2
    unfold stepWake
    simp only [Bool.false_eq_true, ↓reduceIte, true_and]
    split <;> omega
  · exact h

/-- Over any mixed sequence of marked-task, handed-over-turn, and outside-mail
wakes and operator prompts, the single counter never exceeds `limit` (3). -/
theorem unified_wake_bounded (top limit : Nat) (turns : List AnyWakeTurn) :
    turns.foldl (anyWakeStep top limit) 0 ≤ limit := by
  have step : ∀ (count : Nat) (x : AnyWakeTurn), count ≤ limit →
      anyWakeStep top limit count x ≤ limit := by
    intro count x h
    cases x with
    | operator => simp [anyWakeStep, stepWake]
    | nonPerson src enabled idle last =>
      exact unified_wake_step_bounded top limit count src enabled idle last h
  have all : ∀ count, count ≤ limit → turns.foldl (anyWakeStep top limit) count ≤ limit := by
    induction turns with
    | nil => intro count h; simpa using h
    | cons x xs ih => intro count h; exact ih _ (step count x h)
  exact all 0 (Nat.zero_le _)

/-! ## Starting -/

/-- A task's folders are some of the ignored ones, and at most sixteen. -/
theorem first_within (ignored : List Nat) :
    (∀ f ∈ first ignored, f ∈ ignored) ∧ (first ignored).length ≤ folders :=
  ⟨fun _ hf => List.mem_of_mem_take hf, List.length_take_le _ _⟩

/-- A task starts only where its foreground `run` permit (`Authority.binds`)
would: contained with no more write or network than the permit holds and no
written bound folder, or outside the sandbox only when `open` mode holds the
free run. -/
theorem task_within_run {top held freeBy contained ignored roster p id isContained writable network}
    (h : start top held freeBy contained ignored roster p =
      .started id isContained writable network) :
    (isContained = true →
      ∃ write bs, Authority.binds held contained = .contained write network bs ∧
        writes bs = false ∧ (writable ≠ [] → write = true)) ∧
    (isContained = false →
      Authority.binds held contained = .free ∧ freeBy = some (.mode .open) ∧
        writable = [] ∧ network = true) := by
  unfold start admitPlace at h
  generalize hb : Authority.binds held contained = b at h
  cases b with
  | refused why => cases h
  | free =>
    simp only at h
    split at h
    · rename_i hopen
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      cases h
      exact ⟨fun hc => (by cases hc), fun _ => ⟨rfl, hopen, rfl, rfl⟩⟩
    · cases h
  | contained write net bs =>
    simp only at h
    split at h
    · cases h
    · rename_i hnw
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      cases h
      have hwf : writes bs = false := by cases hw : writes bs <;> simp_all
      refine ⟨fun _ => ⟨write, bs, rfl, hwf, fun hne => ?_⟩, fun hc => by cases hc⟩
      cases hwr : write <;> simp_all

/-- A task starts contained (with containment met), or outside the sandbox
only where `open` mode holds the free run — never by an answer or a cover. -/
theorem task_contained_or_open
    {top held freeBy contained ignored roster p id isContained writable network}
    (h : start top held freeBy contained ignored roster p =
      .started id isContained writable network) :
    (isContained = true ∧ contained = .yes) ∨
    (isContained = false ∧ freeBy = some (.mode .open)) := by
  unfold start admitPlace at h
  generalize hb : Authority.binds held contained = b at h
  cases b with
  | refused why => cases h
  | free =>
    simp only at h
    split at h
    · rename_i hopen
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      cases h
      exact Or.inr ⟨rfl, hopen⟩
    · cases h
  | contained write net bs =>
    simp only at h
    split at h
    · cases h
    · split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      cases h
      exact Or.inl ⟨rfl, (Authority.binds_contained_needs_run_and_met held contained write network bs hb).2.1⟩

/-- A call whose permit binds a writable folder beyond the tree never starts a task. -/
theorem named_write_never_starts
    (top held freeBy contained ignored roster p id isContained writable network write net bs)
    (hb : Authority.binds held contained = .contained write net bs)
    (w : writes bs = true) :
    start top held freeBy contained ignored roster p ≠
      .started id isContained writable network := by
  intro h
  unfold start at h
  rw [hb] at h
  simp [w] at h

/-- A task writes only ignored folders, at most sixteen, and no named one.
The tree is in no start. -/
theorem task_tree_read_only
    {top held freeBy contained ignored roster p id isContained writable network}
    (h : start top held freeBy contained ignored roster p =
      .started id isContained writable network) :
    (∀ f ∈ writable, f ∈ ignored) ∧ writable.length ≤ folders := by
  unfold start admitPlace at h
  generalize hb : Authority.binds held contained = b at h
  cases b with
  | refused why => cases h
  | free =>
    simp only at h
    split at h
    · split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      cases h
      exact ⟨fun _ hf => absurd hf List.not_mem_nil, Nat.zero_le _⟩
    · cases h
  | contained write net bs =>
    simp only at h
    split at h
    · cases h
    · split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      cases h
      cases write
      · exact ⟨fun _ hf => absurd hf List.not_mem_nil, Nat.zero_le _⟩
      · exact ⟨fun _ hf => List.mem_of_mem_take (show _ ∈ ignored.take folders from hf),
          show (ignored.take folders).length ≤ folders from List.length_take_le _ _⟩

/-- A start is made only below both limits. -/
theorem limits_hold
    {top held freeBy contained ignored roster p id isContained writable network}
    (h : start top held freeBy contained ignored roster p =
      .started id isContained writable network) :
    running roster < p.limits.session ∧ runningFor roster p.owner < p.limits.agent := by
  unfold start admitPlace at h
  generalize hb : Authority.binds held contained = b at h
  cases b with
  | refused why => cases h
  | free =>
    simp only at h
    split at h
    · split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      cases h
      exact ⟨by omega, by omega⟩
    · cases h
  | contained write net bs =>
    simp only at h
    split at h
    · cases h
    · split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      cases h
      exact ⟨by omega, by omega⟩

/-- A project file only lowers a limit. -/
theorem lower_never_raises (project : Option Nat) (operator : Nat) :
    lower project operator ≤ operator := by
  unfold lower
  split
  · split <;> omega
  · omega

/-- No task starts for an agent or a session that has ended. -/
theorem no_start_after_end
    (top held freeBy contained ignored roster p id isContained writable network)
    (e : p.ownerLive = false ∨ p.sessionLive = false) :
    start top held freeBy contained ignored roster p ≠
      .started id isContained writable network := by
  intro h
  unfold start admitPlace at h
  generalize hb : Authority.binds held contained = b at h
  cases b with
  | refused why => cases h
  | free =>
    simp only at h
    split at h
    · split at h; · cases h
      split at h; · cases h
      rcases e with e | e <;> simp_all
    · cases h
  | contained write net bs =>
    simp only at h
    split at h
    · cases h
    · split at h; · cases h
      split at h; · cases h
      rcases e with e | e <;> simp_all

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
theorem number_fresh
    {top held freeBy contained ignored roster p id isContained writable network}
    (h : start top held freeBy contained ignored roster p =
      .started id isContained writable network) :
    ∀ t ∈ roster, t.id < id := by
  intro t ht
  have hle := (le_foldl_max roster 0).2 t ht
  unfold start admitPlace at h
  generalize hb : Authority.binds held contained = b at h
  cases b with
  | refused why => cases h
  | free =>
    simp only at h
    split at h
    · split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      cases h
      unfold highest; omega
    · cases h
  | contained write net bs =>
    simp only at h
    split at h
    · cases h
    · split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      cases h
      unfold highest; omega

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
  obtain ⟨tid, owner, kind, state, told, marked, attended⟩ := t
  cases state <;> simp_all [apply, after, takes]

/-- An exit that comes after a start failed changes nothing. -/
theorem exit_after_not_started_changes_nothing (t : Task) (h : takes t = true) (k : Nat)
    (code : Int) (whole : Bool) :
    apply (apply t (.notStarted t.id)) (.exit k code whole) = apply t (.notStarted t.id) := by
  obtain ⟨tid, owner, kind, state, told, marked, attended⟩ := t
  cases state
  · simp [apply, after]
  · simp [takes] at h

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

/-! ## Kind blindness (#1745) -/

/-- Replace a handle's `kind` while keeping every other field. -/
def withKind (t : Task) (k : Kind) : Task := { t with kind := k }

/-- No lifecycle operation reads `kind`: changing a handle's `kind` preserves
every judgment and commutes with every transition. -/
theorem kind_blind (t : Task) (k : Kind) :
    takes (withKind t k) = takes t ∧
    (∀ e, apply (withKind t k) e = withKind (apply t e) k) ∧
    (∀ reader, due (withKind t k) reader = due t reader) ∧
    (∀ reader, noted (withKind t k) reader = withKind (noted t reader) k) ∧
    (∀ live, resumed (withKind t k) live = withKind (resumed t live) k) ∧
    (∀ run, cover (withKind t k) run = cover t run) ∧
    countsWake (withKind t k) = countsWake t ∧
    (∀ q, wakes (withKind t k) q = wakes t q) := by
  refine ⟨rfl, fun e => ?_, fun _ => rfl, fun _ => rfl, fun live => ?_, fun _ => rfl, rfl,
    fun _ => rfl⟩
  · unfold apply withKind
    cases hs : t.state <;> cases e <;> simp [after, hs]
  · unfold resumed withKind
    cases live <;> cases t.state <;> simp

/-! ## Waking -/

/-- A wake needs waking on, a terminal, an idle session, a turn that ended
by itself, a marked task, either an attended start or room under the bound,
and an untold end of the main agent's. -/
theorem wake_only_when_due (t : Task) (q : Quiet) (h : wakes t q = true) :
    q.on = true ∧ q.sitting = .terminal ∧ q.idle = true ∧ q.last = .byItself ∧
    t.marked = true ∧ (t.attended = true ∨ q.wakes < q.limit) ∧
    takes t = false ∧ t.told = false ∧ t.owner = main := by
  simp only [wakes, Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_eq] at h
  obtain ⟨⟨⟨⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h5⟩, h6⟩, h7⟩, _⟩, _⟩ := h
  have := told_only_own t main h7
  exact ⟨h1, h2, h3, h4, h5, h6, this⟩

/-- Never a wake for a task started without `wake`. -/
theorem wake_only_marked (t : Task) (q : Quiet) (h : wakes t q = true) :
    t.marked = true := by
  simp only [wakes, Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_eq] at h
  exact h.1.1.1.1.2

/-- A wake that is not counted is for an attended task (started in a turn the
operator's prompt began). -/
theorem free_wake_was_attended (t : Task) (q : Quiet)
    (_hw : wakes t q = true) (hfree : countsWake t = false) :
    t.attended = true := by
  unfold countsWake at hfree
  cases ha : t.attended <;> simp_all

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
theorem woken_turn_keeps_count (top n : Nat) (anyUnattended : Bool) :
    n ≤ counted top n false anyUnattended := by
  unfold counted
  simp only [Bool.false_eq_true, ↓reduceIte]
  split <;> omega

/-- A turn: the operator's, or one a task's end woke. -/
inductive Turn where
  | operator
  | woken (t : Task) (q : Quiet)

/-- The count after a turn. A wake that is refused starts none; an attended
wake leaves the count unchanged; an unattended wake raises it by one. -/
def turn (top limit count : Nat) : Turn → Nat
  | .operator => counted top count true false
  | .woken t q =>
    if wakes t { q with wakes := count, limit } = true then
      counted top count false (countsWake t)
    else count

/-- Over any run of turns the counted wakes (for tasks started in woken turns)
since the operator's last prompt stay within the limit. -/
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
        simp only [wakes, Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_eq] at hw
        have hroom := hw.1.1.1.2
        cases ha : t.attended
        · have hlt : count < limit := by simp [ha] at hroom; exact hroom
          simp only [countsWake, ha, Bool.not_false, counted, Bool.false_eq_true, ↓reduceIte,
            true_and]
          split <;> omega
        · simp [countsWake, ha, counted, h]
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
  | start (held : List Authority.Effect) (freeBy : Option Authority.By) (contained : Tri)
      (ignored : List Nat) (owner : Nat) (kind : Kind) (marked attended : Bool)
  | ends (e : Event)
  | note (reader : Nat)

/-- The agents an event ends. -/
def goneBy : Event → List Nat
  | .ownerEnded a => [a]
  | _ => []

/-- One step of a session. The live flags of a start are read from what has
ended. -/
def move (top : Nat) (limits : Limits) (w : World) : Move → World
  | .start held freeBy contained ignored owner kind marked attended =>
    match start top held freeBy contained ignored w.roster
        ⟨owner, decide (owner ∉ w.gone), !w.over, limits⟩ with
    | .started id _ _ _ =>
      { w with roster := w.roster ++ [⟨id, owner, kind, .running, false, marked, attended⟩] }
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
    | start held freeBy contained ignored owner kind marked attended =>
      simp only [move]
      split
      · rename_i id isContained writable network hs
        have room := limits_hold hs
        have fresh := number_fresh hs
        have live : owner ∉ w.gone ∧ w.over = false := by
          have refused := no_start_after_end top held freeBy contained ignored w.roster
            ⟨owner, decide (owner ∉ w.gone), !w.over, limits⟩ id isContained writable network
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
