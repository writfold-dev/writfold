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

/-- Whether a command may start and how. `approved` is the operator's
approval of this exact call; it covers whatever reach is not held. -/
def admit (worker : Worker) (held : Grants) (contained : Tri)
    (write network folders outside approved : Bool) : Admission :=
  if worker = .readOnly then .refused .readOnly
  else if held .shell = false then .refused .noShell
  else if outside then (if approved then .run true true folders false else .refused .outside)
  else if write ∧ approved = false ∧ held .write = false then .refused .write
  else if network ∧ approved = false ∧ held .network = false then .refused .network
  else if folders ∧ approved = false then .refused .folder
  else if contained = .yes then .run write network folders true
  else .refused .uncontained

/-- A read-only worker never runs a command. -/
theorem readonly_never_runs (held : Grants) (c : Tri) (w n f o a : Bool) :
    admit .readOnly held c w n f o a = .refused .readOnly := by
  simp [admit]

/-- A command runs only for a writer holding `shell`. -/
theorem run_within_grants (worker : Worker) (held : Grants) (c : Tri)
    (w n f o a w' n' f' k : Bool) (h : admit worker held c w n f o a = .run w' n' f' k) :
    worker = .writer ∧ held .shell = true := by
  unfold admit at h
  repeat' split at h
  all_goals (try cases h)
  all_goals (cases worker <;> simp_all)

/-- Every part of the admitted reach is held or approved, and only what the
call asked for is admitted. -/
theorem reach_within_approval (worker : Worker) (held : Grants) (c : Tri)
    (w n f o a w' n' f' k : Bool) (h : admit worker held c w n f o a = .run w' n' f' k) :
    (w' = true → held .write = true ∨ a = true) ∧
    (n' = true → held .network = true ∨ a = true) ∧
    (f' = true → a = true) ∧
    (w' = true → w = true ∨ o = true) ∧
    (n' = true → n = true ∨ o = true) ∧
    (f' = true → f = true) := by
  unfold admit at h
  repeat' split at h
  all_goals (try cases h)
  all_goals (try simp_all)
  all_goals (refine ⟨fun hw => ?_, fun hn => ?_⟩ <;> cases a <;> simp_all)

/-- A command runs uncontained only when the call asked for `outside` and
the operator approved it. -/
theorem uncontained_needs_approval (worker : Worker) (held : Grants) (c : Tri)
    (w n f o a w' n' f' k : Bool) (h : admit worker held c w n f o a = .run w' n' f' k)
    (hk : k = false) : o = true ∧ a = true := by
  unfold admit at h
  repeat' split at h
  all_goals (try cases h)
  all_goals simp_all

/-- A call that did not ask for `outside` runs contained or not at all:
missing containment never becomes an open run by itself. -/
theorem contained_when_not_asked (worker : Worker) (held : Grants) (c : Tri)
    (w n f a w' n' f' k : Bool) (h : admit worker held c w n f false a = .run w' n' f' k) :
    k = true ∧ c = .yes := by
  unfold admit at h
  repeat' split at h
  all_goals (try cases h)
  all_goals simp_all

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
