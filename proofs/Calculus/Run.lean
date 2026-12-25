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

/-- What a call reaches, rung by rung. -/
structure Reach where
  write : Bool
  network : Bool
  folders : Bool
  outside : Bool
  deriving DecidableEq

/-- What a call reaches once the work folders are read as the tree: a
covered folder is no longer beyond it, and a write there is a write of the
tree. -/
def withWork (r : Reach) (covered writes : Bool) : Reach :=
  if covered then ⟨r.write || writes, r.network, false, r.outside⟩ else r

/-- A work folder clears the folders rung for what it covers and nothing
else: the network and `outside` are as asked, and a write is added only for
a write there. -/
theorem work_clears_its_rung (r : Reach) (covered writes : Bool) :
    (withWork r covered writes).network = r.network ∧
    (withWork r covered writes).outside = r.outside ∧
    ((withWork r covered writes).write = true → r.write = true ∨ writes = true) ∧
    (covered = false → withWork r covered writes = r) ∧
    (covered = true → (withWork r covered writes).folders = false) := by
  cases covered <;> cases writes <;> simp [withWork]

/-- An agent without write, and with no yes to the call, writes in no work
folder. -/
theorem child_work_narrows (worker : Worker) (held : Grants) (c : Tri) (r : Reach)
    (a : Approved) (w' n' f' k : Bool)
    (hw : held .write = false) (ha : a.write = false) (ho : r.outside = false) :
    admit worker held c (withWork r true true).write (withWork r true true).network
      (withWork r true true).folders (withWork r true true).outside a ≠ .run w' n' f' k := by
  simp only [withWork, ↓reduceIte, Bool.or_true, ho]
  unfold admit
  repeat' split
  all_goals simp_all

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

/-- Where one observed change landed. `unguarded`: a place the call may not
change that its sandbox left writable all the same. -/
inductive Landed where
  | granted | outside | reserved | unguarded
  deriving DecidableEq

inductive Attribution where
  | clean
  | changed (count : Nat)
  | violation
  | unknown
  /-- Changed beside a command that was not contained. -/
  | beside (count : Nat)
  deriving DecidableEq

/-- A change the command was not entitled to make. -/
def Violates (write : Bool) : Landed → Prop
  | .granted => write = false
  | .outside | .reserved | .unguarded => True

instance (write : Bool) (l : Landed) : Decidable (Violates write l) := by
  cases l <;> unfold Violates <;> infer_instance

/-- Attribute the observed changes: a violation wins, then a gap. -/
def attribution (changes : List Landed) (complete write : Bool) : Attribution :=
  if changes.any (fun l => decide (Violates write l)) then .violation
  else if complete = false then .unknown
  else if changes = [] then .clean
  else .changed changes.length

/-- What is said of the changes around a command that was not contained:
nothing tells its writes from another program's. -/
def besides (changes : List Landed) : Bool → Attribution
  | false => .unknown
  | true =>
    match changes with
    | [] => .clean
    | _ :: _ => .beside changes.length

/-- A contained command is judged; another is only told what changed. -/
def told (contained : Bool) (changes : List Landed) (complete write : Bool) : Attribution :=
  if contained then attribution changes complete write else besides changes complete

/-- Whether the command could have made a change there. Containment binds
read-only what a call may not change, `unguarded` apart. -/
def could (contained write : Bool) : Landed → Bool
  | .unguarded => true
  | .reserved => !contained
  | .granted | .outside => !contained || write

/-- A command could not have made a change exactly when it was contained,
its sandbox did guard the place, and it was read-only for it: the call did not
ask to write, or the place is reserved. -/
theorem could_not_exactly_when (contained write : Bool) (l : Landed) :
    could contained write l = false ↔
      contained = true ∧ l ≠ .unguarded ∧ (write = false ∨ l = .reserved) := by
  cases contained <;> cases write <;> cases l <;> simp [could]

/-- What the command is told of: its own changes judged, and how many were
made by someone else. -/
structure Attributed where
  own : Attribution
  elsewhere : Nat
  deriving DecidableEq

def attributed (changes : List Landed) (complete write contained : Bool) : Attributed :=
  ⟨told contained (changes.filter (could contained write)) complete write,
    (changes.filter (fun l => !could contained write l)).length⟩

/-- A violating change a contained command could have made is a violation
even if the inventory is incomplete. -/
theorem violation_survives_gap (changes : List Landed) (complete write : Bool)
    (l : Landed) (hl : l ∈ changes) (hc : could true write l = true)
    (hv : Violates write l) : (attributed changes complete write true).own = .violation := by
  have : (changes.filter (could true write)).any (fun l => decide (Violates write l)) = true :=
    List.any_eq_true.mpr ⟨l, List.mem_filter.mpr ⟨hl, hc⟩, decide_eq_true hv⟩
  simp [attributed, told, attribution, this]

/-- A reserved place, in a work folder as in the tree: a contained command
could not have changed it, and what an uncontained one changed there is told
as beside it, like any of its changes, never judged. -/
theorem work_reserved (r : Reach) (covered writes complete : Bool) :
    could true (withWork r covered writes).write .reserved = false ∧
    (attributed [.reserved] complete (withWork r covered writes).write false).own
      = (if complete then .beside 1 else .unknown) := by
  refine ⟨rfl, ?_⟩
  cases complete <;> simp [attributed, told, besides, could]

/-- A change where containment failed to guard is never set aside. -/
theorem unguarded_never_set_aside (changes : List Landed) (complete write : Bool)
    (h : Landed.unguarded ∈ changes) :
    (attributed changes complete write true).own = .violation :=
  violation_survives_gap changes complete write .unguarded h rfl (by simp [Violates])

/-- A declared tool root is bound read-only and is `Landed.outside` to the
call: for a contained call that may write, a change observed there is a
violation, whatever else was observed. -/
theorem readonly_root_never_written (changes : List Landed) (complete : Bool)
    (h : Landed.outside ∈ changes) :
    (attributed changes complete true true).own = .violation :=
  violation_survives_gap changes complete true .outside h rfl (by simp [Violates])

/-- A command is reported as having changed nothing only from a complete
inventory with no change it could have made in it. -/
theorem clean_needs_complete (changes : List Landed) (complete write contained : Bool)
    (h : (attributed changes complete write contained).own = .clean) :
    complete = true ∧ ∀ l ∈ changes, could contained write l = false := by
  have none : complete = true ∧ changes.filter (could contained write) = [] := by
    simp only [attributed, told] at h
    split at h
    · unfold attribution at h
      split at h; · cases h
      split at h; · cases h
      split at h
      · rename_i hc hn
        exact ⟨by simpa using hc, hn⟩
      · cases h
    · unfold besides at h
      split at h; · cases h
      split at h
      · rename_i hn
        exact ⟨rfl, hn⟩
      · cases h
  refine ⟨none.1, fun l hl => ?_⟩
  simpa using List.filter_eq_nil_iff.mp none.2 l hl

/-- A contained command that did not ask to write is blamed for nothing:
whatever changed meanwhile, it changed nothing, or what it did is unknown. -/
theorem contained_readonly_never_violates (changes : List Landed) (complete : Bool)
    (h : Landed.unguarded ∉ changes) :
    (attributed changes complete false true).own =
      if complete then .clean else .unknown := by
  have : changes.filter (could true false) = [] := by
    refine List.filter_eq_nil_iff.mpr fun l hl => ?_
    cases l
    case unguarded => exact absurd hl h
    all_goals simp [could]
  cases complete <;> simp [attributed, told, attribution, this]

/-- A change to a guarded reserved place is set aside for a contained
command, a writer included: it is nothing of the command's and is counted as
someone else's. -/
theorem contained_reserved_set_aside (changes : List Landed) (complete write : Bool)
    (h : ∀ l ∈ changes, l = .reserved) :
    (attributed changes complete write true).own ≠ .violation ∧
      (attributed changes complete write true).elsewhere = changes.length := by
  have no : ∀ l ∈ changes, could true write l = false := by
    intro l hl; rw [h l hl]; rfl
  have own : changes.filter (could true write) = [] :=
    List.filter_eq_nil_iff.mpr fun l hl => by simp [no l hl]
  have other : changes.filter (fun l => !could true write l) = changes :=
    List.filter_eq_self.mpr fun l hl => by simp [no l hl]
  cases complete <;> simp [attributed, told, attribution, own, other]

/-- Without containment the command could have made every change: each is
told, and none is set aside as another's. -/
theorem uncontained_sets_nothing_aside (changes : List Landed) (complete write : Bool) :
    attributed changes complete write false = ⟨besides changes complete, 0⟩ := by
  have all : ∀ l, could false write l = true := by intro l; cases l <;> rfl
  have own : changes.filter (could false write) = changes :=
    List.filter_eq_self.mpr fun l _ => all l
  have none : changes.filter (fun l => !could false write l) = [] :=
    List.filter_eq_nil_iff.mpr fun l _ => by simp [all]
  simp [attributed, told, own, none]

/-- A command that was not contained is never called a violator. -/
theorem uncontained_never_violates (changes : List Landed) (complete write : Bool) :
    (attributed changes complete write false).own ≠ .violation := by
  have own : changes.filter (could false write) = changes :=
    List.filter_eq_self.mpr fun l _ => by cases l <;> rfl
  cases complete <;> cases changes <;> simp [attributed, told, besides, own]

/-- Nothing is counted as its own: with a whole inventory it is nothing, or
every change, a reserved place's included, told as beside it. -/
theorem uncontained_never_owns (changes : List Landed) (complete write : Bool) :
    (∀ n, (attributed changes complete write false).own ≠ .changed n) ∧
    (complete = true → (attributed changes complete write false).own =
      if changes = [] then .clean else .beside changes.length) := by
  have own : changes.filter (could false write) = changes :=
    List.filter_eq_self.mpr fun l _ => by cases l <;> rfl
  cases complete <;> cases changes <;> simp [attributed, told, besides, own]

/-- A contained command is judged by the changes it could have made. -/
theorem contained_is_judged (changes : List Landed) (complete write : Bool) :
    attributed changes complete write true =
      ⟨attribution (changes.filter (could true write)) complete write,
        (changes.filter (fun l => !could true write l)).length⟩ := rfl

/-- What no writer may write is every place but the granted tree. It takes no
word about how anything ran: the file tools refuse by it. -/
theorem barred_for_every_writer (l : Landed) : Violates true l ↔ l ≠ .granted := by
  cases l <;> simp [Violates]

/-- A list splits into what a test keeps and what it does not, with nothing
lost. -/
theorem split_length {α : Type} (p : α → Bool) (l : List α) :
    (l.filter p).length + (l.filter (fun x => !p x)).length = l.length := by
  induction l with
  | nil => rfl
  | cons x rest ih => cases h : p x <;> simp [List.filter_cons, h] <;> omega

/-- What is set aside is never in the command's count: the two add up to
what was observed. -/
theorem elsewhere_never_counted (changes : List Landed) (complete write contained : Bool) (n : Nat)
    (h : (attributed changes complete write contained).own = .changed n) :
    n + (attributed changes complete write contained).elsewhere = changes.length := by
  have count : n = (changes.filter (could contained write)).length := by
    simp only [attributed, told] at h
    split at h
    · unfold attribution at h
      split at h; · cases h
      split at h; · cases h
      split at h; · cases h
      cases h
      rfl
    · unfold besides at h
      split at h; · cases h
      split at h <;> cases h
  rw [count]
  exact split_length (could contained write) changes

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
