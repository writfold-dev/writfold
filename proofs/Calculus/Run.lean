import Calculus.Grants
/-!
# One supervised command (#456, docs/rfcs/2026-12-18-harness-effect-kernels.md)

Whether a command may start and under what containment, and how what it
changed on disk is attributed to it. Containment itself is the host's and
is described as containment, not proof: these laws say when the harness
asks for it and what it concludes from what it observed.
-/
namespace Calculus.Run

open Calculus.Grants (Effect Grants)

inductive Worker where
  | readOnly | writer
  deriving DecidableEq

inductive Barred where
  | readOnly | noShell | write | network | folder | outside | uncontained
  deriving DecidableEq

inductive Admission where
  | run (write network folders contained : Bool)
  | refused (why : Barred)
  deriving DecidableEq

/-- What the operator approved, rung by rung. -/
structure Approved where
  write : Bool
  network : Bool
  folders : Bool
  outside : Bool
  deriving DecidableEq

/-- Whether a command may start and how. `a` says for each rung whether the
operator approved it for this call. -/
def admit (worker : Worker) (held : Grants) (contained : Tri)
    (write network folders outside : Bool) (a : Approved) : Admission :=
  if worker = .readOnly then .refused .readOnly
  else if held .shell = false then .refused .noShell
  else if outside then (if a.outside then .run true true folders false else .refused .outside)
  else if write ∧ a.write = false ∧ held .write = false then .refused .write
  else if network ∧ a.network = false ∧ held .network = false then .refused .network
  else if folders ∧ a.folders = false then .refused .folder
  else if contained = .yes then .run write network folders true
  else .refused .uncontained

/-- A read-only worker never runs a command. -/
theorem readonly_never_runs (held : Grants) (c : Tri) (w n f o : Bool) (a : Approved) :
    admit .readOnly held c w n f o a = .refused .readOnly := by
  simp [admit]

/-- A command runs only for a writer holding `shell`. -/
theorem run_within_grants (worker : Worker) (held : Grants) (c : Tri)
    (w n f o : Bool) (a : Approved) (w' n' f' k : Bool)
    (h : admit worker held c w n f o a = .run w' n' f' k) :
    worker = .writer ∧ held .shell = true := by
  unfold admit at h
  repeat' split at h
  all_goals (try cases h)
  all_goals (cases worker <;> simp_all)

/-- Every part of the admitted reach is held or approved for that rung, and
only what the call asked for is admitted. -/
theorem reach_within_approval (worker : Worker) (held : Grants) (c : Tri)
    (w n f o : Bool) (a : Approved) (w' n' f' k : Bool)
    (h : admit worker held c w n f o a = .run w' n' f' k) :
    (w' = true → held .write = true ∨ a.write = true ∨ (o = true ∧ a.outside = true)) ∧
    (n' = true → held .network = true ∨ a.network = true ∨ (o = true ∧ a.outside = true)) ∧
    (f' = true → a.folders = true ∨ (o = true ∧ a.outside = true)) ∧
    (w' = true → w = true ∨ o = true) ∧
    (n' = true → n = true ∨ o = true) ∧
    (f' = true → f = true) := by
  rcases a with ⟨aw, an, af, ao⟩
  unfold admit at h
  repeat' split at h
  all_goals (try cases h)
  all_goals (try simp_all)
  all_goals (refine ⟨fun hw => ?_, fun hn => ?_⟩ <;> cases aw <;> cases an <;> simp_all)

/-- A command runs uncontained only when the call asked for `outside` and
the operator approved `outside`. -/
theorem uncontained_needs_approval (worker : Worker) (held : Grants) (c : Tri)
    (w n f o : Bool) (a : Approved) (w' n' f' k : Bool)
    (h : admit worker held c w n f o a = .run w' n' f' k)
    (hk : k = false) : o = true ∧ a.outside = true := by
  unfold admit at h
  repeat' split at h
  all_goals (try cases h)
  all_goals simp_all

/-- A call that did not ask for `outside` runs contained or not at all:
missing containment never becomes an open run by itself. -/
theorem contained_when_not_asked (worker : Worker) (held : Grants) (c : Tri)
    (w n f : Bool) (a : Approved) (w' n' f' k : Bool)
    (h : admit worker held c w n f false a = .run w' n' f' k) :
    k = true ∧ c = .yes := by
  unfold admit at h
  repeat' split at h
  all_goals (try cases h)
  all_goals simp_all

/-- A cover of the folders clears the folders rung and no other: a call that
runs on it alone holds its write and its network itself, and stays inside. -/
theorem reach_cover_is_partial (worker : Worker) (held : Grants) (c : Tri)
    (w n f o cover : Bool) (w' n' f' k : Bool)
    (h : admit worker held c w n f o ⟨false, false, cover, false⟩ = .run w' n' f' k) :
    (w' = true → held .write = true) ∧ (n' = true → held .network = true) ∧
    o = false ∧ (f = true → cover = true) := by
  unfold admit at h
  repeat' split at h
  all_goals (try cases h)
  all_goals (try simp_all)
  all_goals (refine ⟨fun hw => ?_, fun hn => ?_⟩ <;> simp_all)

/-- Where one observed change landed. -/
inductive Landed where
  | granted | outside | reserved
  deriving DecidableEq

inductive Attribution where
  | clean
  | changed (count : Nat)
  | violation
  | unknown
  deriving DecidableEq

/-- A change the command was not entitled to make. -/
def Violates (write : Bool) : Landed → Prop
  | .granted => write = false
  | .outside | .reserved => True

instance (write : Bool) (l : Landed) : Decidable (Violates write l) := by
  cases l <;> unfold Violates <;> infer_instance

/-- Attribute the observed changes: a violation wins, then a gap. -/
def attribution (changes : List Landed) (complete write : Bool) : Attribution :=
  if changes.any (fun l => decide (Violates write l)) then .violation
  else if complete = false then .unknown
  else if changes = [] then .clean
  else .changed changes.length

/-- A violating change is a violation even if the inventory is incomplete. -/
theorem violation_survives_gap (changes : List Landed) (complete write : Bool) (l : Landed)
    (hl : l ∈ changes) (hv : Violates write l) : attribution changes complete write = .violation := by
  have : changes.any (fun l => decide (Violates write l)) = true :=
    List.any_eq_true.mpr ⟨l, hl, decide_eq_true hv⟩
  simp [attribution, this]

/-- A declared tool root is bound read-only and is `Landed.outside` to the
call: a change observed there is a violation, whatever else was observed. -/
theorem readonly_root_never_written (changes : List Landed) (complete write : Bool)
    (h : Landed.outside ∈ changes) : attribution changes complete write = .violation :=
  violation_survives_gap changes complete write .outside h (by simp [Violates])

/-- A command is reported as having changed nothing only from a complete
inventory with no change in it. -/
theorem clean_needs_complete (changes : List Landed) (complete write : Bool)
    (h : attribution changes complete write = .clean) : complete = true ∧ changes = [] := by
  unfold attribution at h
  split at h; · cases h
  split at h; · cases h
  split at h
  · rename_i _ hc hn; exact ⟨by simpa using hc, hn⟩
  · cases h

/-- Which door a gate's command is started from. -/
inductive Door where
  | agent | cli
  deriving DecidableEq

inductive Shut where
  | undeclared | unavailable | network
  deriving DecidableEq

inductive Plan where
  | contained (network : Bool)
  | open
  | refused (why : Shut)
  deriving DecidableEq

/-- How a gate's command starts. -/
def gatePlan (door : Door) (available declared network approved : Bool) : Plan :=
  match door with
  | .agent =>
    if declared = false then .refused .undeclared
    else if available = false then .refused .unavailable
    else if network ∧ approved = false then .refused .network
    else .contained network
  | .cli => if declared ∧ available then .contained network else .open

/-- The agent's door never starts a command uncontained. -/
theorem agent_never_open (available declared network approved : Bool) :
    gatePlan .agent available declared network approved ≠ .open := by
  cases available <;> cases declared <;> cases network <;> cases approved <;> simp [gatePlan]

/-- A command starts uncontained only through the command line, and only
when the gate declares no outputs or containment is not available. -/
theorem open_only_for_the_command_line (door : Door) (available declared network approved : Bool)
    (h : gatePlan door available declared network approved = .open) :
    door = .cli ∧ (declared = false ∨ available = false) := by
  cases door <;> cases available <;> cases declared <;> cases network <;> cases approved <;>
    simp_all [gatePlan]

/-- A contained command has declared outputs and containment that works. -/
theorem contained_needs_cover (door : Door) (available declared network approved : Bool) (n : Bool)
    (h : gatePlan door available declared network approved = .contained n) :
    declared = true ∧ available = true ∧ n = network := by
  cases door <;> cases available <;> cases declared <;> cases network <;> cases approved <;>
    simp_all [gatePlan]

/-- The network is on only when the gate declares it, and, through the
agent's door, the operator approved it. -/
theorem network_needs_approval (door : Door) (available declared network approved : Bool)
    (h : gatePlan door available declared network approved = .contained true) :
    network = true ∧ (door = .cli ∨ approved = true) := by
  cases door <;> cases available <;> cases declared <;> cases network <;> cases approved <;>
    simp_all [gatePlan]

/-- A refusal is the agent's door. -/
theorem refused_only_for_the_agent (door : Door) (available declared network approved : Bool) (w : Shut)
    (h : gatePlan door available declared network approved = .refused w) : door = .agent := by
  cases door <;> cases available <;> cases declared <;> cases network <;> cases approved <;>
    simp_all [gatePlan]

/-- The command line contains whenever it can. -/
theorem command_line_contains_when_it_can (available declared network approved : Bool)
    (hd : declared = true) (ha : available = true) :
    gatePlan .cli available declared network approved = .contained network := by
  simp [gatePlan, hd, ha]

/-- Who produced an outcome. -/
inductive Producer where
  | gate | command | tool
  deriving DecidableEq

/-- Only Core's own gate path can be gate credit. -/
def credits : Producer → Bool
  | .gate => true
  | .command | .tool => false

/-- A command's outcome is never gate credit, whatever it printed or exited. -/
theorem run_never_credits : credits .command = false := rfl

/-- Gate credit comes only from Core's gate path. -/
theorem credit_is_gate (p : Producer) (h : credits p = true) : p = .gate := by
  cases p <;> simp_all [credits]

end Calculus.Run
