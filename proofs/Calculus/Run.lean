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

/-- The project's policy when containment is unavailable. -/
inductive Uncontained where
  | refuse
  | grant (answered : Bool)
  deriving DecidableEq

inductive Barred where
  | readOnly | noShell | write | network | uncontained
  deriving DecidableEq

inductive Admission where
  | run (write network contained : Bool)
  | refused (why : Barred)
  deriving DecidableEq

/-- Whether a command may start and how. -/
def admit (worker : Worker) (held : Grants) (contained : Tri) (policy : Uncontained)
    (write network : Bool) : Admission :=
  if worker = .readOnly then .refused .readOnly
  else if held .shell = false then .refused .noShell
  else if write ∧ held .write = false then .refused .write
  else if network ∧ held .network = false then .refused .network
  else if contained = .yes then .run write network true
  else if policy = .grant true then .run write network false
  else .refused .uncontained

/-- A read-only worker never runs a command. -/
theorem readonly_never_runs (held : Grants) (c : Tri) (p : Uncontained) (w n : Bool) :
    admit .readOnly held c p w n = .refused .readOnly := by
  simp [admit]

/-- A command runs only with `shell` held, and with write or network access
exactly when it asked for it and holds it. -/
theorem run_within_grants (worker : Worker) (held : Grants) (c : Tri) (p : Uncontained)
    (w n w' n' k : Bool) (h : admit worker held c p w n = .run w' n' k) :
    worker = .writer ∧ held .shell = true ∧ w' = w ∧ n' = n ∧
      (w' = true → held .write = true) ∧ (n' = true → held .network = true) := by
  unfold admit at h
  repeat' split at h
  all_goals (try cases h)
  all_goals (cases worker <;> simp_all)

/-- A command runs uncontained only when containment is not met and the
policy is an explicit grant that was given; it runs contained exactly when
containment is met. -/
theorem contained_unless_granted (worker : Worker) (held : Grants) (c : Tri) (p : Uncontained)
    (w n w' n' k : Bool) (h : admit worker held c p w n = .run w' n' k) :
    (k = true ↔ c = .yes) ∧ (k = false → p = .grant true) := by
  unfold admit at h
  repeat' split at h
  all_goals (try cases h)
  all_goals simp_all

/-- Under the default policy a command never runs uncontained. -/
theorem refuse_mode_contained (worker : Worker) (held : Grants) (c : Tri) (w n w' n' k : Bool)
    (h : admit worker held c .refuse w n = .run w' n' k) : k = true ∧ c = .yes := by
  have ⟨hk, hp⟩ := contained_unless_granted worker held c .refuse w n w' n' k h
  cases k
  · exact absurd (hp rfl) (by simp)
  · exact ⟨rfl, hk.mp rfl⟩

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
