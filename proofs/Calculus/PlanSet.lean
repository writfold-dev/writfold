import Calculus.Word

/-!
# `plan.set`, the requirement that a run has a plan (#1722,
docs/rfcs/2026-12-26-a-run-without-a-plan.md)

Pure calculus over `plan.set:<template>[,<template>…]`:

1. `holds`: what one splice of the run says about the templates a rule names.
   It goes by where the template's bytes came from (`project` vs `given`),
   whether the template was recorded as a required one, and whether the
   snapshot hashes to the digest named — never by the name alone.
2. `planSet`: the three-valued fold over the run's splices: one witness is
   enough, and without one a record that did not read (or whose snapshot
   differs) is a doubt.
-/
namespace Calculus.PlanSet

/-- Whether the run's plan folder was looked at, and could be listed. -/
inductive Looked where
  | no | failed | read
  deriving DecidableEq

/-- Where a template's bytes came from. -/
inductive Origin where
  | project | given
  deriving DecidableEq

/-- One splice of the run, as it was read: at the root or under a step. -/
structure Splice where
  template : Nat
  origin : Origin
  required : Bool
  reads : Bool
  snapshot : Bool

def isYes : Calculus.Tri → Bool
  | .yes => true
  | _ => false

def isUnknown : Calculus.Tri → Bool
  | .unknown => true
  | _ => false

/-- The splice is of a template the rule names, from the project, and not
one that comes with every plan. -/
def names (want : List Nat) (s : Splice) : Bool :=
  decide (s.origin = .project) && !s.required && want.contains s.template

/-- What one splice says about the templates asked for. -/
def holds (want : List Nat) (s : Splice) : Calculus.Tri :=
  if !s.reads then .unknown
  else if names want s then (if s.snapshot then .yes else .unknown)
  else .no

/-- One witness is enough; without one, a doubt is a doubt. -/
def anyFact (fs : List Calculus.Tri) : Calculus.Tri :=
  if fs.any isYes then .yes else if fs.any isUnknown then .unknown else .no

/-- `plan.set:<template>[,<template>…]`. -/
def planSet (looked : Looked) (want : List Nat) (splices : List Splice) : Calculus.Tri :=
  match looked with
  | .no => .no
  | .failed => .unknown
  | .read => anyFact (splices.map (holds want))

/-- A witness: a record that read, of a template the rule names, from the
project, whose snapshot is the bytes it names. -/
def Witness (want : List Nat) (s : Splice) : Prop :=
  s.reads = true ∧ s.origin = .project ∧ s.required = false ∧ s.template ∈ want ∧
    s.snapshot = true

/-- A doubt: a record that did not read, or one that names a wanted
template and whose snapshot did not read or is other bytes. -/
def Doubt (want : List Nat) (s : Splice) : Prop :=
  s.reads = false ∨ (names want s = true ∧ s.snapshot = false)

/-- One splice holds as met exactly when it is a witness. -/
theorem holds_met_iff (want : List Nat) (s : Splice) :
    isYes (holds want s) = true ↔ Witness want s := by
  rcases s with ⟨t, o, r, rd, sn⟩
  cases o <;> cases r <;> cases rd <;> cases sn <;> by_cases h : t ∈ want <;>
    simp [holds, names, isYes, Witness, h]

/-- One splice holds as unknown exactly when it is a doubt. -/
theorem holds_unknown_iff (want : List Nat) (s : Splice) :
    isUnknown (holds want s) = true ↔ Doubt want s := by
  rcases s with ⟨t, o, r, rd, sn⟩
  cases o <;> cases r <;> cases rd <;> cases sn <;> by_cases h : t ∈ want <;>
    simp [holds, names, isUnknown, Doubt, h]

/-- `plan.set` is met exactly when the plan folder was listed and some
splice is a witness. -/
theorem plan_set_met_iff (l : Looked) (want : List Nat) (ss : List Splice) :
    planSet l want ss = .yes ↔ l = .read ∧ ∃ s ∈ ss, Witness want s := by
  cases l
  · simp [planSet]
  · simp [planSet]
  · simp only [planSet, anyFact, true_and]
    by_cases h : (ss.map (holds want)).any isYes = true
    · simp only [h, ↓reduceIte, true_iff]
      obtain ⟨f, hf, hm⟩ := List.any_eq_true.mp h
      obtain ⟨s, hs, rfl⟩ := List.mem_map.mp hf
      exact ⟨s, hs, (holds_met_iff want s).mp hm⟩
    · have hne : ¬ ∃ s ∈ ss, Witness want s := by
        rintro ⟨s, hs, hw⟩
        exact h (List.any_eq_true.mpr
          ⟨holds want s, List.mem_map.mpr ⟨s, hs, rfl⟩, (holds_met_iff want s).mpr hw⟩)
      simp only [h, Bool.false_eq_true, ↓reduceIte, hne, iff_false]
      split <;> simp

/-- `plan.set` is unknown exactly when the folder could not be listed, or no
splice is a witness and some record is a doubt. -/
theorem plan_set_unknown_iff (l : Looked) (want : List Nat) (ss : List Splice) :
    planSet l want ss = .unknown ↔
      l = .failed ∨ (l = .read ∧ (¬ ∃ s ∈ ss, Witness want s) ∧ ∃ s ∈ ss, Doubt want s) := by
  cases l
  · simp [planSet]
  · simp [planSet]
  · simp only [planSet, anyFact, reduceCtorEq, false_or, true_and]
    by_cases h : (ss.map (holds want)).any isYes = true
    · have hw : ∃ s ∈ ss, Witness want s := by
        obtain ⟨f, hf, hm⟩ := List.any_eq_true.mp h
        obtain ⟨s, hs, rfl⟩ := List.mem_map.mp hf
        exact ⟨s, hs, (holds_met_iff want s).mp hm⟩
      simp [h, hw]
    · have hne : ¬ ∃ s ∈ ss, Witness want s := by
        rintro ⟨s, hs, hw⟩
        exact h (List.any_eq_true.mpr
          ⟨holds want s, List.mem_map.mpr ⟨s, hs, rfl⟩, (holds_met_iff want s).mpr hw⟩)
      simp only [h, Bool.false_eq_true, ↓reduceIte, hne, not_false_eq_true, true_and]
      by_cases hu : (ss.map (holds want)).any isUnknown = true
      · simp only [hu, ↓reduceIte, true_iff]
        obtain ⟨f, hf, hm⟩ := List.any_eq_true.mp hu
        obtain ⟨s, hs, rfl⟩ := List.mem_map.mp hf
        exact ⟨s, hs, (holds_unknown_iff want s).mp hm⟩
      · have hnd : ¬ ∃ s ∈ ss, Doubt want s := by
          rintro ⟨s, hs, hd⟩
          exact hu (List.any_eq_true.mpr
            ⟨holds want s, List.mem_map.mpr ⟨s, hs, rfl⟩, (holds_unknown_iff want s).mpr hd⟩)
        simp [hu, hnd]

/-- An unmet answer was read whole: every record read, and none is a witness. -/
theorem unmet_was_read_whole (want : List Nat) (ss : List Splice)
    (h : planSet .read want ss = .no) :
    (∀ s ∈ ss, s.reads = true) ∧ ¬ ∃ s ∈ ss, Witness want s := by
  have hm : planSet .read want ss ≠ .yes := by rw [h]; simp
  have hu : planSet .read want ss ≠ .unknown := by rw [h]; simp
  have hnw : ¬ ∃ s ∈ ss, Witness want s := fun hw =>
    hm ((plan_set_met_iff .read want ss).mpr ⟨rfl, hw⟩)
  refine ⟨fun s hs => ?_, hnw⟩
  cases hr : s.reads
  · exact absurd ((plan_set_unknown_iff .read want ss).mpr
      (Or.inr ⟨rfl, hnw, s, hs, Or.inl hr⟩)) hu
  · rfl

/-- No run is never a plan. -/
theorem no_run_never_set (want : List Nat) (ss : List Splice) : planSet .no want ss = .no :=
  rfl

/-- A plan folder that could not be listed is unknown. -/
theorem unlisted_is_unknown (want : List Nat) (ss : List Splice) :
    planSet .failed want ss = .unknown :=
  rfl

/-- A run without a splice is never set. -/
theorem no_splice_never_set (l : Looked) (want : List Nat) :
    planSet l want [] ≠ .yes := by
  intro h
  obtain ⟨_, s, hs, _⟩ := (plan_set_met_iff l want []).mp h
  simp at hs

/-- A rule that names no template is never met. -/
theorem nothing_asked_never_set (l : Looked) (ss : List Splice) :
    planSet l [] ss ≠ .yes := by
  intro h
  obtain ⟨_, s, _, _, _, _, hw, _⟩ := (plan_set_met_iff l [] ss).mp h
  simp at hw

/-- Bytes handed to the verb under a wanted name are not the project's plan. -/
theorem given_never_names (l : Looked) (want : List Nat) (ss : List Splice)
    (h : ∀ s ∈ ss, s.origin = .given) : planSet l want ss ≠ .yes := by
  intro hm
  obtain ⟨_, s, hs, _, ho, _⟩ := (plan_set_met_iff l want ss).mp hm
  rw [h s hs] at ho
  exact absurd ho (by decide)

/-- A template that comes with every plan names none. -/
theorem required_never_names (l : Looked) (want : List Nat) (ss : List Splice)
    (h : ∀ s ∈ ss, s.required = true) : planSet l want ss ≠ .yes := by
  intro hm
  obtain ⟨_, s, hs, _, _, hr, _⟩ := (plan_set_met_iff l want ss).mp hm
  rw [h s hs] at hr
  exact absurd hr (by decide)

/-- A record whose snapshot is other bytes, or did not read, is no witness. -/
theorem other_bytes_never_name (l : Looked) (want : List Nat) (ss : List Splice)
    (h : ∀ s ∈ ss, s.snapshot = false) : planSet l want ss ≠ .yes := by
  intro hm
  obtain ⟨_, s, hs, _, _, _, _, hsn⟩ := (plan_set_met_iff l want ss).mp hm
  rw [h s hs] at hsn
  exact absurd hsn (by decide)

/-- The order in which two clones' records are read does not matter. -/
theorem plan_set_any_order (l : Looked) (want : List Nat) (a b : List Splice) :
    planSet l want (a ++ b) = planSet l want (b ++ a) := by
  cases l <;> simp [planSet, anyFact, List.any_append, Bool.or_comm]

/-- A run's records only grow, and one witness is enough: what was met stays met. -/
theorem met_stays_met (want : List Nat) (ss more : List Splice)
    (h : planSet .read want ss = .yes) : planSet .read want (ss ++ more) = .yes := by
  obtain ⟨_, s, hs, hw⟩ := (plan_set_met_iff .read want ss).mp h
  exact (plan_set_met_iff .read want (ss ++ more)).mpr
    ⟨rfl, s, List.mem_append.mpr (Or.inl hs), hw⟩

/-- Naming one more template never unsets a plan. -/
theorem more_asked_keeps_met (l : Looked) (want : List Nat) (t : Nat)
    (ss : List Splice) (h : planSet l want ss = .yes) : planSet l (t :: want) ss = .yes := by
  obtain ⟨hl, s, hs, h1, h2, h3, h4, h5⟩ := (plan_set_met_iff l want ss).mp h
  exact (plan_set_met_iff l (t :: want) ss).mpr
    ⟨hl, s, hs, h1, h2, h3, List.mem_cons_of_mem t h4, h5⟩

/-- The run has a plan, as `step.met` is given it: some splice read. -/
def planned (ss : List Splice) : Bool := ss.any (·.reads)

/-- Where `plan.set` is met the run has a plan. -/
theorem set_is_planned (l : Looked) (want : List Nat) (ss : List Splice)
    (h : planSet l want ss = .yes) : planned ss = true := by
  obtain ⟨_, s, hs, hr, _⟩ := (plan_set_met_iff l want ss).mp h
  exact List.any_eq_true.mpr ⟨s, hs, hr⟩

end Calculus.PlanSet
