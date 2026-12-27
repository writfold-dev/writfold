import Writfold.Guard

/-!
# A run without a plan: the draft laws of `plan.set`
(docs/rfcs/2026-12-26-a-run-without-a-plan.md)

A draft, checked inside the proof project: it imports the theorems over the
Aeneas translation of `writfold_core::guard` and states what `plan.set` says
beside `step.met` over the extracted `guard::require::step_fact`. Nothing of
the existing kernel is restated by hand. (The first draft restated
`step_fact` and judged a plan by its template's name; the second reading
found both.)

What is new, and so has no Rust to link yet, is defined here as the kernel
will be written: the fold itself.

1. `holds`: what one splice of the run says about the templates a rule
   names. It goes by where the template's bytes came from and by the digest
   of the snapshot the run holds, never by the name alone.
2. `planSet`: the fold over the run's splices, three-valued: one witness is
   enough, and without one a record that did not read is a doubt.

The facts are inputs: whether there is a current run, whether its plan
folder was listed, and for each splice whether its record read, where it
says its template came from, whether the run recorded that the project's
required file named the template, and whether the snapshot it names was read and hashes to the
digest it names.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Draft.PlanSet

open Writfold.Core.Guard

/-! ## 1. One splice -/

/-- Where a template's bytes came from. -/
inductive Origin where
  /-- A template of the project's plan folder. -/
  | project
  /-- Anything else: bytes handed to the verb (`--from`), and a skill's own
  plan spliced when the skill loads. -/
  | given
  deriving DecidableEq

/-- One splice of the run, as it was read: at the root or under a step,
written by `plan set` or by `plan use`. -/
structure Splice where
  /-- The template's name. -/
  template : Nat
  origin : Origin
  /-- The run recorded the template as a required one when it was spliced
  (its pin of the project's required file in force then): it came with the
  plan, whichever plan that was. What the project's file says now is not
  asked. -/
  required : Bool
  /-- The record read, and the digest it ends with holds. -/
  reads : Bool
  /-- The snapshot the record names was read and hashes to the digest the
  record names. -/
  snapshot : Bool

def isMet : guard.Fact → Bool
  | .Met => true
  | _ => false

def isUnknown : guard.Fact → Bool
  | .Unknown => true
  | _ => false

/-- The splice is of a template the rule names, from the project, and not
one that comes with every plan. -/
def names (want : List Nat) (s : Splice) : Bool :=
  decide (s.origin = .project) && !s.required && want.contains s.template

/-- What one splice says about the templates asked for. -/
def holds (want : List Nat) (s : Splice) : guard.Fact :=
  if !s.reads then .Unknown
  else if names want s then (if s.snapshot then .Met else .Unknown)
  else .Unmet

/-- One witness is enough; without one, a doubt is a doubt. -/
def anyFact (fs : List guard.Fact) : guard.Fact :=
  if fs.any isMet then .Met else if fs.any isUnknown then .Unknown else .Unmet

/-- `plan.set:<template>[,<template>…]`. -/
def planSet (looked : guard.require.Looked) (want : List Nat) (splices : List Splice) :
    guard.Fact :=
  match looked with
  | .No => .Unmet
  | .Failed => .Unknown
  | .Read => anyFact (splices.map (holds want))

/-- A witness: a record that read, of a template the rule names, from the
project, whose snapshot is the bytes it names. -/
def Witness (want : List Nat) (s : Splice) : Prop :=
  s.reads = true ∧ s.origin = .project ∧ s.required = false ∧ s.template ∈ want ∧
    s.snapshot = true

/-- A doubt: a record that did not read, or one that names a wanted
template and whose snapshot did not read or is other bytes. -/
def Doubt (want : List Nat) (s : Splice) : Prop :=
  s.reads = false ∨ (names want s = true ∧ s.snapshot = false)

theorem holds_met_iff (want : List Nat) (s : Splice) :
    isMet (holds want s) = true ↔ Witness want s := by
  rcases s with ⟨t, o, r, rd, sn⟩
  cases o <;> cases r <;> cases rd <;> cases sn <;> by_cases h : t ∈ want <;>
    simp [holds, names, isMet, Witness, h]

theorem holds_unknown_iff (want : List Nat) (s : Splice) :
    isUnknown (holds want s) = true ↔ Doubt want s := by
  rcases s with ⟨t, o, r, rd, sn⟩
  cases o <;> cases r <;> cases rd <;> cases sn <;> by_cases h : t ∈ want <;>
    simp [holds, names, isUnknown, Doubt, h]

/-! ## 2. The fold -/

/-- `plan.set` is met exactly when the plan folder was listed and some
splice is a witness. -/
theorem plan_set_met_iff (l : guard.require.Looked) (want : List Nat) (ss : List Splice) :
    planSet l want ss = .Met ↔ l = .Read ∧ ∃ s ∈ ss, Witness want s := by
  cases l
  · simp [planSet]
  · simp [planSet]
  · simp only [planSet, anyFact, true_and]
    by_cases h : (ss.map (holds want)).any isMet = true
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

/-- It is unknown exactly when the folder could not be listed, or no splice
is a witness and some record is a doubt. -/
theorem plan_set_unknown_iff (l : guard.require.Looked) (want : List Nat) (ss : List Splice) :
    planSet l want ss = .Unknown ↔
      l = .Failed ∨ (l = .Read ∧ (¬ ∃ s ∈ ss, Witness want s) ∧ ∃ s ∈ ss, Doubt want s) := by
  cases l
  · simp [planSet]
  · simp [planSet]
  · simp only [planSet, anyFact, reduceCtorEq, false_or, true_and]
    by_cases h : (ss.map (holds want)).any isMet = true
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

/-- So an unmet answer was read whole: every record of the run read, and
none is a witness. Coverage comes from what was read, not from a name in a
listing. -/
theorem unmet_was_read_whole (want : List Nat) (ss : List Splice)
    (h : planSet .Read want ss = .Unmet) :
    (∀ s ∈ ss, s.reads = true) ∧ ¬ ∃ s ∈ ss, Witness want s := by
  have hm : planSet .Read want ss ≠ .Met := by rw [h]; simp
  have hu : planSet .Read want ss ≠ .Unknown := by rw [h]; simp
  have hnw : ¬ ∃ s ∈ ss, Witness want s := fun hw =>
    hm ((plan_set_met_iff .Read want ss).mpr ⟨rfl, hw⟩)
  refine ⟨fun s hs => ?_, hnw⟩
  cases hr : s.reads
  · exact absurd ((plan_set_unknown_iff .Read want ss).mpr
      (Or.inr ⟨rfl, hnw, s, hs, Or.inl hr⟩)) hu
  · rfl

/-- No run is never a plan. -/
theorem no_run_never_set (want : List Nat) (ss : List Splice) : planSet .No want ss = .Unmet :=
  rfl

/-- A plan folder that could not be listed is unknown. -/
theorem unlisted_is_unknown (want : List Nat) (ss : List Splice) :
    planSet .Failed want ss = .Unknown :=
  rfl

/-- A run without a splice is never set. -/
theorem no_splice_never_set (l : guard.require.Looked) (want : List Nat) :
    planSet l want [] ≠ .Met := by
  intro h
  obtain ⟨_, s, hs, _⟩ := (plan_set_met_iff l want []).mp h
  simp at hs

/-- A rule that names no template is never met: there is no plain word. -/
theorem nothing_asked_never_set (l : guard.require.Looked) (ss : List Splice) :
    planSet l [] ss ≠ .Met := by
  intro h
  obtain ⟨_, s, _, _, _, _, hw, _⟩ := (plan_set_met_iff l [] ss).mp h
  simp at hw

/-- Never by the name alone: bytes handed to the verb under a wanted name
are not the project's plan. -/
theorem given_never_names (l : guard.require.Looked) (want : List Nat) (ss : List Splice)
    (h : ∀ s ∈ ss, s.origin = .given) : planSet l want ss ≠ .Met := by
  intro hm
  obtain ⟨_, s, hs, _, ho, _⟩ := (plan_set_met_iff l want ss).mp hm
  rw [h s hs] at ho
  exact absurd ho (by decide)

/-- A template that comes with every plan names none. -/
theorem required_never_names (l : guard.require.Looked) (want : List Nat) (ss : List Splice)
    (h : ∀ s ∈ ss, s.required = true) : planSet l want ss ≠ .Met := by
  intro hm
  obtain ⟨_, s, hs, _, _, hr, _⟩ := (plan_set_met_iff l want ss).mp hm
  rw [h s hs] at hr
  exact absurd hr (by decide)

/-- A record whose snapshot is other bytes, or did not read, is no witness. -/
theorem other_bytes_never_name (l : guard.require.Looked) (want : List Nat) (ss : List Splice)
    (h : ∀ s ∈ ss, s.snapshot = false) : planSet l want ss ≠ .Met := by
  intro hm
  obtain ⟨_, s, hs, _, _, _, _, hsn⟩ := (plan_set_met_iff l want ss).mp hm
  rw [h s hs] at hsn
  exact absurd hsn (by decide)

/-- The order in which two clones' records are read does not matter. -/
theorem plan_set_any_order (l : guard.require.Looked) (want : List Nat) (a b : List Splice) :
    planSet l want (a ++ b) = planSet l want (b ++ a) := by
  cases l <;> simp [planSet, anyFact, List.any_append, Bool.or_comm]

/-- A run's records only grow (Core's verbs create plan records and
snapshots and never change or remove one), and one witness is enough: what
was met for a run stays met for that run, whatever is added. -/
theorem met_stays_met (want : List Nat) (ss more : List Splice)
    (h : planSet .Read want ss = .Met) : planSet .Read want (ss ++ more) = .Met := by
  obtain ⟨_, s, hs, hw⟩ := (plan_set_met_iff .Read want ss).mp h
  exact (plan_set_met_iff .Read want (ss ++ more)).mpr
    ⟨rfl, s, List.mem_append.mpr (Or.inl hs), hw⟩

/-- Naming one more template never unsets a plan. -/
theorem more_asked_keeps_met (l : guard.require.Looked) (want : List Nat) (t : Nat)
    (ss : List Splice) (h : planSet l want ss = .Met) : planSet l (t :: want) ss = .Met := by
  obtain ⟨hl, s, hs, h1, h2, h3, h4, h5⟩ := (plan_set_met_iff l want ss).mp h
  exact (plan_set_met_iff l (t :: want) ss).mpr
    ⟨hl, s, hs, h1, h2, h3, List.mem_cons_of_mem t h4, h5⟩

/-! ## 3. Beside `step.met`, over the extracted kernel -/

/-- The run has a plan, as `step.met` is given it: some splice read. -/
def planned (ss : List Splice) : Bool := ss.any (·.reads)

/-- Where `plan.set` is met the run has a plan. -/
theorem set_is_planned (l : guard.require.Looked) (want : List Nat) (ss : List Splice)
    (h : planSet l want ss = .Met) : planned ss = true := by
  obtain ⟨_, s, hs, hr, _⟩ := (plan_set_met_iff l want ss).mp h
  exact List.any_eq_true.mpr ⟨s, hs, hr⟩

/-- The fact the RFC starts from, of the extracted `step_fact`: a run
without a plan meets `step.met`, whatever it did. -/
theorem step_met_without_plan (cur : Bool) (owed : Usize) :
    guard.require.step_fact .Read false cur owed ⦃ f => f = .Met ⦄ := by
  apply WP.spec_mono (step_fact_met_iff .Read false cur owed)
  intro f hf
  exact hf.mpr ⟨rfl, Or.inl rfl⟩

/-- Beside a met `plan.set`, `step.met` is met only when the plan has no
current step or the step owes nothing: never for want of a plan. Over the
extracted `step_fact`, given the same look and the same splices. In a run
the two words take different looks (the folder listed; the plan read
whole), so the law says what `step.met` means where both read, not that
the two agree. -/
theorem planned_step_met (l : guard.require.Looked) (want : List Nat) (ss : List Splice)
    (cur : Bool) (owed : Usize) (h : planSet l want ss = .Met) :
    guard.require.step_fact l (planned ss) cur owed ⦃ f =>
      f = .Met ↔ (cur = false ∨ owed.val = 0) ⦄ := by
  have hl : l = .Read := ((plan_set_met_iff l want ss).mp h).1
  have hp := set_is_planned l want ss h
  apply WP.spec_mono (step_fact_met_iff l (planned ss) cur owed)
  intro f hf
  rw [hf, hp, hl]
  simp

/-! ## Instances: ground cases, so that a changed definition fails here too -/

def ok (t : Nat) : Splice := ⟨t, .project, false, true, true⟩

example : planSet .Read [1] [ok 1] = .Met := by rfl
example : planSet .Read [1, 2] [ok 2] = .Met := by rfl
example : planSet .Read [1] [ok 2] = .Unmet := by rfl
example : planSet .Read [1] [] = .Unmet := by rfl
example : planSet .Read [] [ok 1] = .Unmet := by rfl
example : planSet .No [1] [ok 1] = .Unmet := by rfl
example : planSet .Failed [1] [ok 1] = .Unknown := by rfl
example : planSet .Read [1] [{ ok 1 with origin := .given }] = .Unmet := by rfl
-- A skill's own plan, spliced on load under a name the rule asks for.
example : planSet .Read [1] [⟨1, .given, false, true, true⟩] = .Unmet := by rfl
-- The same run after `plan use` of the project's template.
example : planSet .Read [1] [⟨1, .given, false, true, true⟩, ok 1] = .Met := by rfl
example : planSet .Read [1] [{ ok 1 with required := true }] = .Unmet := by rfl
example : planSet .Read [1] [{ ok 1 with snapshot := false }] = .Unknown := by rfl
example : planSet .Read [1] [{ ok 1 with reads := false }] = .Unknown := by rfl
example : planSet .Read [1] [{ ok 2 with reads := false }] = .Unknown := by rfl
example : planSet .Read [1] [{ ok 2 with reads := false }, ok 1] = .Met := by rfl
example : planSet .Read [1] [{ ok 1 with origin := .given }, { ok 9 with required := true }, ok 3]
    = .Unmet := by rfl
example : planSet .Read [1] [ok 3, ok 1] = .Met := by rfl
example : planned [] = false := by rfl
example : planned [{ ok 1 with origin := .given }] = true := by rfl
example : planned [{ ok 1 with reads := false }] = false := by rfl

end Writfold.Draft.PlanSet
