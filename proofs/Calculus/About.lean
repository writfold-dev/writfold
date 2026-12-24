import Calculus.Gated

/-!
# What a gate run is about (#1214)

`docs/rfcs/2026-12-24-gate-about.md`: a gate may declare values the caller
gives at each run. The text values of a receipt are its subject; the files
are the state it was judged in. Two laws:

- `aboutBound`: a receipt binds the subject it recorded and no other. It is
  `recordBound` over one digest where a record has an id and a digest
  (`about_bound_is_record_bound`).
- `everySubject`: a question that names no subject is answered yes only
  when it holds of each. A withdrawn subject is not asked about, and
  withdrawing one never makes a yes by itself.

A withdrawal (`aboutWithdrawn`) covers its subject only while it saw every
receipt about it, told apart by their digests and never by their numbers.
-/

namespace Calculus

variable {α : Type} [DecidableEq α]

/-! ## One subject -/

/-- Whether two subjects are one: both read, and the same. -/
def sameAbout (recorded wanted : List α) : Bool :=
  !recorded.isEmpty && !wanted.isEmpty && decide (recorded = wanted)

/-- Whether a receipt or a waiver is bound under what the definition
declares. One that declares names binds only the subject recorded; one that
declares none binds only what recorded none. -/
def aboutBound (sameRun sameSubject declared : Bool) (recorded wanted : List α)
    (intact : Bool) : Bool :=
  sameRun && (sameSubject && (if declared then sameAbout recorded wanted else recorded.isEmpty))
    && intact

/-- Two subjects are one exactly when both are read and they are equal. -/
theorem same_about_iff (recorded wanted : List α) :
    sameAbout recorded wanted = true ↔ recorded ≠ [] ∧ recorded = wanted := by
  cases recorded <;> cases wanted <;> simp [sameAbout]

/-- Bound: this run, this subject, intact, and about what is asked. -/
theorem about_bound_iff (sameRun sameSubject declared intact : Bool) (recorded wanted : List α) :
    aboutBound sameRun sameSubject declared recorded wanted intact = true ↔
      sameRun = true ∧ sameSubject = true ∧ intact = true ∧
        (if declared then recorded ≠ [] ∧ recorded = wanted else recorded = []) := by
  cases declared <;>
    simp [aboutBound, same_about_iff, List.isEmpty_iff, and_assoc, and_comm, and_left_comm]

/-- The second instance of a record's binding: over one digest, `aboutBound`
is `recordBound`. -/
theorem about_bound_is_record_bound (sameRun intact : Bool) (recorded wanted : List α) :
    aboutBound sameRun true true recorded wanted intact
      = recordBound sameRun recorded recorded wanted wanted intact := by
  cases recorded <;> cases wanted <;> simp [aboutBound, sameAbout, recordBound, sameRecord]

/-- A receipt about one subject is never bound for another. -/
theorem other_subject_never_about_bound (sameRun sameSubject intact : Bool)
    {recorded wanted : List α} (h : recorded ≠ wanted) :
    aboutBound sameRun sameSubject true recorded wanted intact = false := by
  simp [aboutBound, sameAbout, h]

/-- No receipt is bound to two subjects. -/
theorem two_subjects_never_share (sameRun sameSubject intact : Bool)
    {recorded one two : List α}
    (h₁ : aboutBound sameRun sameSubject true recorded one intact = true)
    (h₂ : aboutBound sameRun sameSubject true recorded two intact = true) : one = two := by
  rw [about_bound_iff] at h₁ h₂
  simp only [if_true] at h₁ h₂
  exact h₁.2.2.2.2.symm.trans h₂.2.2.2.2

/-- A definition that declares names binds nothing that recorded none. -/
theorem about_record_required (sameRun sameSubject intact : Bool) (wanted : List α) :
    aboutBound sameRun sameSubject true [] wanted intact = false := by
  simp [aboutBound, sameAbout]

/-- A definition that declares no names binds nothing that recorded one. -/
theorem about_record_refused (sameRun sameSubject intact : Bool) {recorded : List α}
    (wanted : List α) (h : recorded ≠ []) :
    aboutBound sameRun sameSubject false recorded wanted intact = false := by
  simp [aboutBound, h]

/-- The condition only withholds: whatever it binds is bound without it. -/
theorem about_only_withholds (sameRun sameSubject declared intact : Bool)
    (recorded wanted : List α)
    (h : aboutBound sameRun sameSubject declared recorded wanted intact = true) :
    (sameRun && sameSubject && intact) = true := by
  revert h
  cases sameRun <;> cases sameSubject <;> cases intact <;> simp [aboutBound]

/-- With no names declared and none recorded, nothing changes. -/
theorem no_about_unchanged (sameRun sameSubject intact : Bool) (wanted : List α) :
    aboutBound sameRun sameSubject false [] wanted intact
      = (sameRun && sameSubject && intact) := by
  simp [aboutBound]

/-! ## The files are state -/

/-- Whether every file a reader gave has the digest recorded for its name.
A file is a name and a digest. -/
def aboutFresh (recorded offered : List (List α × List α)) : Bool :=
  offered.all fun g =>
    recorded.any (fun r => decide (r.1 = g.1))
      && recorded.all (fun r => !decide (r.1 = g.1) || decide (r.2 = g.2))
      && !g.2.isEmpty

/-- A reader that gives no file takes the recorded state: files never make a
reader's question another one. -/
theorem file_is_state (recorded : List (List α × List α)) : aboutFresh recorded [] = true := by
  simp [aboutFresh]

/-- A offered file whose digest is not the one recorded for its name is never
fresh. -/
theorem other_file_never_fresh {recorded offered : List (List α × List α)}
    {name was is : List α} (hr : (name, was) ∈ recorded) (hg : (name, is) ∈ offered)
    (h : was ≠ is) : aboutFresh recorded offered = false := by
  rw [Bool.eq_false_iff]
  intro hf
  simp only [aboutFresh, List.all_eq_true, Bool.and_eq_true] at hf
  have := (hf _ hg).1.2 _ hr
  simp [h] at this

/-! ## A withdrawal -/

/-- Whether a withdrawal covers its subject: it is bound, and every receipt
there is about the subject was read and is among those it saw. -/
def aboutWithdrawn (bound : Bool) (seen receipts : List (List α)) : Bool :=
  bound && receipts.all (fun r => !r.isEmpty && decide (r ∈ seen))

/-- A receipt the withdrawal did not see spends it. -/
theorem unseen_receipt_spends_withdrawal (bound : Bool) {seen receipts : List (List α)}
    {r : List α} (hr : r ∈ receipts) (h : r ∉ seen) :
    aboutWithdrawn bound seen receipts = false := by
  rw [Bool.eq_false_iff]
  intro hw
  simp only [aboutWithdrawn, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at hw
  exact h (hw.2 r hr).2

/-- A receipt whose digest could not be read spends it too. -/
theorem unread_receipt_spends_withdrawal (bound : Bool) {seen receipts : List (List α)}
    (h : [] ∈ receipts) : aboutWithdrawn bound seen receipts = false := by
  rw [Bool.eq_false_iff]
  intro hw
  simp only [aboutWithdrawn, Bool.and_eq_true, List.all_eq_true] at hw
  simpa using (hw.2 [] h).1

/-- A withdrawal that is not bound covers nothing. -/
theorem unbound_withdrawal_covers_nothing (seen receipts : List (List α)) :
    aboutWithdrawn false seen receipts = false := by
  simp [aboutWithdrawn]

/-! ## Every subject -/

/-- One subject as it stands: met under the gate's policy, and withdrawn. -/
structure AboutStanding where
  met : Bool
  withdrawn : Bool

/-- What a gate answers. -/
inductive AboutAnswer where
  | met
  | unmet (i : Nat)
  | noneYet
  | allWithdrawn
  deriving DecidableEq

/-- The place of the newest subject that is asked about and not met, in a
list offered oldest first. -/
def newestOwed : List AboutStanding → Option Nat
  | [] => none
  | s :: rest =>
    match newestOwed rest with
    | some i => some (i + 1)
    | none => if !s.withdrawn && !s.met then some 0 else none

/-- The answer over a gate's subjects, to a reader that names the one at
`named`, or none. -/
def everySubject (named : Option Nat) (subjects : List AboutStanding) : AboutAnswer :=
  match named with
  | some i =>
    match subjects[i]? with
    | none => .noneYet
    | some s => if s.met then .met else .unmet i
  | none =>
    match newestOwed subjects with
    | some i => .unmet i
    | none =>
      if subjects.any (fun s => !s.withdrawn) then .met
      else if subjects.isEmpty then .noneYet else .allWithdrawn

/-- No subject is owed exactly when each one asked about is met. -/
theorem newestOwed_none (subjects : List AboutStanding) :
    newestOwed subjects = none ↔ ∀ s ∈ subjects, s.withdrawn = false → s.met = true := by
  induction subjects with
  | nil => simp [newestOwed]
  | cons a rest ih =>
    rw [List.forall_mem_cons]
    cases h : newestOwed rest with
    | some i =>
      have hno : ¬ ∀ s ∈ rest, s.withdrawn = false → s.met = true := by
        rw [← ih, h]; simp
      simp [newestOwed, h, hno]
    | none =>
      have hall := ih.mp h
      obtain ⟨m, w⟩ := a
      cases m <;> cases w <;> simp [newestOwed, h] <;> exact hall

/-- The one owed is asked about, not met, and the newest such. -/
theorem newestOwed_some {subjects : List AboutStanding} {i : Nat}
    (h : newestOwed subjects = some i) :
    ∃ s, subjects[i]? = some s ∧ s.withdrawn = false ∧ s.met = false ∧
      ∀ j t, i < j → subjects[j]? = some t → t.withdrawn = false → t.met = true := by
  induction subjects generalizing i with
  | nil => simp [newestOwed] at h
  | cons a rest ih =>
    cases hr : newestOwed rest with
    | some k =>
      simp only [newestOwed, hr, Option.some.injEq] at h
      subst h
      obtain ⟨s, hs, hw, hm, hn⟩ := ih hr
      refine ⟨s, by simpa using hs, hw, hm, ?_⟩
      intro j t hj ht htw
      cases j with
      | zero => omega
      | succ j => exact hn j t (by omega) (by simpa using ht) htw
    | none =>
      simp only [newestOwed, hr] at h
      split at h
      · rename_i hc
        simp only [Option.some.injEq] at h
        subst h
        simp only [Bool.and_eq_true, Bool.not_eq_true'] at hc
        refine ⟨a, by simp, hc.1, hc.2, ?_⟩
        intro j t hj ht htw
        cases j with
        | zero => omega
        | succ j =>
          exact (newestOwed_none rest).mp hr t (List.mem_of_getElem? (by simpa using ht)) htw
      · simp at h

/-- A reader that names no subject is answered yes exactly when a subject is
asked about and each one asked about is met. -/
theorem every_subject_met_iff (subjects : List AboutStanding) :
    everySubject none subjects = .met ↔
      (∃ s ∈ subjects, s.withdrawn = false) ∧
        ∀ s ∈ subjects, s.withdrawn = false → s.met = true := by
  cases h : newestOwed subjects with
  | some i =>
    obtain ⟨s, hs, hw, hm, _⟩ := newestOwed_some h
    simp only [everySubject, h, reduceCtorEq, false_iff]
    rintro ⟨_, hall⟩
    have := hall s (List.mem_of_getElem? hs) hw
    simp [hm] at this
  | none =>
    have hall := (newestOwed_none subjects).mp h
    simp only [everySubject, h]
    constructor
    · intro hm
      split at hm
      · rename_i hany
        obtain ⟨s, hs, hw⟩ := List.any_eq_true.mp hany
        exact ⟨⟨s, hs, by simpa using hw⟩, hall⟩
      · split at hm <;> cases hm
    · rintro ⟨⟨s, hs, hw⟩, _⟩
      rw [if_pos (List.any_eq_true.mpr ⟨s, hs, by simp [hw]⟩)]

/-- "All withdrawn" is said exactly when there is a subject and none is
asked about. -/
theorem every_subject_all_withdrawn_iff (subjects : List AboutStanding) :
    everySubject none subjects = .allWithdrawn ↔
      subjects ≠ [] ∧ ∀ s ∈ subjects, s.withdrawn = true := by
  cases h : newestOwed subjects with
  | some i =>
    obtain ⟨s, hs, hw, _, _⟩ := newestOwed_some h
    simp only [everySubject, h, reduceCtorEq, false_iff, not_and]
    intro _ hall
    have := hall s (List.mem_of_getElem? hs)
    simp [hw] at this
  | none =>
    simp only [everySubject, h]
    constructor
    · intro ha
      split at ha
      · cases ha
      · rename_i hany
        split at ha
        · cases ha
        · rename_i he
          refine ⟨by simpa using he, fun s hs => ?_⟩
          cases hw : s.withdrawn
          · exact absurd (List.any_eq_true.mpr ⟨s, hs, by simp [hw]⟩) hany
          · rfl
    · rintro ⟨hne, hall⟩
      have hany : ¬ subjects.any (fun s => !s.withdrawn) = true := by
        rw [List.any_eq_true]
        rintro ⟨s, hs, hw⟩
        simp [hall s hs] at hw
      rw [if_neg hany, if_neg (by simpa using hne)]

/-- "None yet" is said exactly when nothing was judged. -/
theorem every_subject_none_yet_iff (subjects : List AboutStanding) :
    everySubject none subjects = .noneYet ↔ subjects = [] := by
  constructor
  · intro ha
    cases h : newestOwed subjects with
    | some i => simp [everySubject, h] at ha
    | none =>
      simp only [everySubject, h] at ha
      split at ha
      · cases ha
      · split at ha
        · rename_i he; simpa using he
        · cases ha
  · rintro rfl; rfl

/-- With nothing withdrawn, a yes is a yes of every subject. -/
theorem every_subject_met_of_none_withdrawn {subjects : List AboutStanding}
    (hw : ∀ s ∈ subjects, s.withdrawn = false) (h : everySubject none subjects = .met) :
    ∀ s ∈ subjects, s.met = true :=
  fun s hs => ((every_subject_met_iff subjects).mp h).2 s hs (hw s hs)

/-- The subject an unnamed answer names is asked about, not met, and the
newest such one. -/
theorem every_subject_unmet_named {subjects : List AboutStanding} {i : Nat}
    (h : everySubject none subjects = .unmet i) :
    ∃ s, subjects[i]? = some s ∧ s.withdrawn = false ∧ s.met = false ∧
      ∀ j t, i < j → subjects[j]? = some t → t.withdrawn = false → t.met = true := by
  cases hn : newestOwed subjects with
  | some k =>
    simp only [everySubject, hn, AboutAnswer.unmet.injEq] at h
    subst h
    exact newestOwed_some hn
  | none =>
    simp only [everySubject, hn] at h
    split at h
    · cases h
    · split at h <;> cases h

/-- A named subject is judged alone. -/
theorem every_subject_named_iff (i : Nat) (subjects : List AboutStanding) :
    everySubject (some i) subjects = .met ↔ ∃ s, subjects[i]? = some s ∧ s.met = true := by
  cases h : subjects[i]? with
  | none => simp [everySubject, h]
  | some s => cases hm : s.met <;> simp [everySubject, h, hm]

/-- Withdrawals meet nothing: with every subject withdrawn there is no
yes. -/
theorem withdrawal_never_meets {subjects : List AboutStanding}
    (h : ∀ s ∈ subjects, s.withdrawn = true) : everySubject none subjects ≠ .met := by
  intro hm
  obtain ⟨⟨s, hs, hw⟩, _⟩ := (every_subject_met_iff subjects).mp hm
  simp [h s hs] at hw

/-- A yes after a subject is withdrawn rests on another subject that is met
on its own. -/
theorem withdrawal_needs_another_met {subjects : List AboutStanding} {i : Nat}
    {s : AboutStanding} (hi : subjects[i]? = some s)
    (h : everySubject none (subjects.set i { s with withdrawn := true }) = .met) :
    ∃ j t, j ≠ i ∧ subjects[j]? = some t ∧ t.withdrawn = false ∧ t.met = true := by
  obtain ⟨⟨u, hu, huw⟩, hall⟩ := (every_subject_met_iff _).mp h
  obtain ⟨j, hj⟩ := List.getElem?_of_mem hu
  have hlt : i < subjects.length := (List.getElem?_eq_some_iff.mp hi).1
  have hne : j ≠ i := by
    intro e
    subst e
    rw [List.getElem?_set_self hlt] at hj
    cases hj
    simp at huw
  rw [List.getElem?_set_ne (Ne.symm hne)] at hj
  exact ⟨j, u, hne, hj, huw, hall u hu huw⟩

end Calculus
