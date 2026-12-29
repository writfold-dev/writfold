/-!
# One supervised command (#456, docs/rfcs/2026-12-18-harness-effect-kernels.md)

How what a command changed on disk is attributed to it, and that a
command's outcome is never gate credit. How a command starts from its held
effects is `Calculus.Authority.binds` (#1352). Containment itself is the
host's and is described as containment, not proof: these laws say what the
harness concludes from what it observed.
-/
namespace Calculus.Run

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

/-- A reserved place: a contained command could not have changed it, and
what an uncontained one changed there is told as beside it, like any of its
changes, never judged. -/
theorem work_reserved (write complete : Bool) :
    could true write .reserved = false ∧
    (attributed [.reserved] complete write false).own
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
