import Calculus.Gated

/-!
# What a gate run is about (#1214, docs/rfcs/2026-12-24-gate-about.md)

The text values of a receipt are its **subject**; the files are the **state**
in which that subject was judged.

- `aboutBound`: second instance of `Calculus.recordBound` — a receipt is bound
  only to the `about` subject it names; when declared it must match byte for
  byte and be non-empty; when undeclared it must be empty.
- `everySubject` (`answer`): a question that names no subject is answered met
  only when at least one non-withdrawn subject exists and every non-withdrawn
  subject is met.
-/
namespace Calculus.GateAbout

/-- One named file digest recorded on a receipt or given by a reader. -/
structure FileDigest (α : Type) where
  name : Nat
  digest : List α
  deriving DecidableEq

/-- One subject's standing under the gate's `accept` policy, and whether an
active withdrawal covers it. -/
structure Subject where
  met : Bool
  withdrawn : Bool
  deriving DecidableEq

/-- What a gate that declares `about` answers for a named or unnamed reader. -/
inductive Answer where
  | met
  | unmet (i : Nat)
  | noneYet
  | allWithdrawn
  deriving DecidableEq

/-- Both canonical subject digests are present (non-empty) and equal. -/
def same [DecidableEq α] (recorded wanted : List α) : Bool :=
  !recorded.isEmpty && !wanted.isEmpty && decide (recorded = wanted)

/-- `gate::bound` with the `about` subject condition (`Calculus.aboutBound`). -/
def aboutBound [DecidableEq α] (sameRun sameSubject declared : Bool)
    (recorded wanted : List α) (intact : Bool) : Bool :=
  (sameRun && sameSubject && intact) &&
    (if declared then same recorded wanted else recorded.isEmpty)

/-- Whether `recorded` holds a file entry with `name` and non-empty `digest`. -/
def hasFile [DecidableEq α] (recorded : List (FileDigest α)) (name : Nat) (digest : List α) : Bool :=
  !digest.isEmpty && recorded.any (fun r => decide (r.name = name) && decide (r.digest = digest))

/-- Every file a reader gave has the digest the receipt recorded for that name. -/
def fresh [DecidableEq α] (recorded asked : List (FileDigest α)) : Bool :=
  asked.all (fun g => hasFile recorded g.name g.digest)

/-- Whether `digest` appears in `seen`. -/
def hasDigest [DecidableEq α] (seen : List (List α)) (digest : List α) : Bool :=
  seen.any (fun s => decide (s = digest))

/-- Whether a withdrawal statement is in force: bound to the run and subject,
and `seen` holds the digest of every valid receipt about the subject now. -/
def withdrawn [DecidableEq α] (sameRun sameSubject : Bool) (recorded wanted : List α)
    (intact : Bool) (seen receipts : List (List α)) : Bool :=
  aboutBound sameRun sameSubject true recorded wanted intact &&
    receipts.all (fun r => hasDigest seen r)

/-- Find the newest (highest-index) non-withdrawn unmet subject in `subjects`. -/
def newestUnmet (subjects : List Subject) : Option Nat :=
  let rec go : Nat → Option Nat
    | 0 => none
    | n + 1 =>
      match subjects[n]? with
      | some s => if !s.withdrawn && !s.met then some n else go n
      | none => go n
  go subjects.length

/-- Answer for a named or unnamed reader over `subjects` (`Calculus.everySubject`). -/
def answer (named : Option Nat) (subjects : List Subject) : Answer :=
  match named with
  | some i =>
    match subjects[i]? with
    | none => .noneYet
    | some s => if s.met then .met else .unmet i
  | none =>
    if subjects.isEmpty then .noneYet
    else match newestUnmet subjects with
      | some i => .unmet i
      | none => if subjects.any (fun s => !s.withdrawn) then .met else .allWithdrawn

/-! ## Bound theorems -/

/-- The definition of `aboutBound`, both ways. -/
theorem about_bound_iff [DecidableEq α] (sameRun sameSubject declared : Bool)
    (recorded wanted : List α) (intact : Bool) :
    aboutBound sameRun sameSubject declared recorded wanted intact = true ↔
      sameRun = true ∧ sameSubject = true ∧ intact = true ∧
        (if declared = true then recorded ≠ [] ∧ wanted ≠ [] ∧ recorded = wanted
         else recorded = []) := by
  unfold aboutBound same
  cases sameRun <;> cases sameSubject <;> cases intact <;> cases declared <;>
    simp [and_assoc]

/-- A receipt about another subject is never bound. -/
theorem other_subject_never_bound [DecidableEq α] (sameRun sameSubject : Bool)
    (recorded wanted : List α) (intact : Bool) (h : recorded ≠ wanted) :
    aboutBound sameRun sameSubject true recorded wanted intact = false := by
  simp [aboutBound, same, h]

/-- For one wanted subject, two receipts about different subjects are never both bound. -/
theorem two_subjects_never_share [DecidableEq α] (sameRun sameSubject : Bool)
    (r1 r2 wanted : List α) (intact : Bool) (hne : r1 ≠ r2) :
    !(aboutBound sameRun sameSubject true r1 wanted intact &&
      aboutBound sameRun sameSubject true r2 wanted intact) = true := by
  by_cases h1 : r1 = wanted
  · subst h1
    have h2 : r2 ≠ r1 := fun e => hne e.symm
    simp [other_subject_never_bound _ _ _ _ _ h2]
  · simp [other_subject_never_bound _ _ _ _ _ h1]

/-- Under a definition that declares `about`, a receipt that recorded none is not bound. -/
theorem declared_about_requires_record [DecidableEq α] (sameRun sameSubject : Bool)
    (wanted : List α) (intact : Bool) :
    aboutBound sameRun sameSubject true ([] : List α) wanted intact = false := by
  simp [aboutBound, same]

/-- Under a definition that declares no `about`, a receipt that recorded one is not bound. -/
theorem undeclared_about_refuses_record [DecidableEq α] (sameRun sameSubject : Bool)
    (recorded wanted : List α) (intact : Bool) (h : recorded ≠ []) :
    aboutBound sameRun sameSubject false recorded wanted intact = false := by
  cases recorded with
  | nil => exact absurd rfl h
  | cons _ _ => simp [aboutBound]

/-- `aboutBound` only withholds: it implies `gate::bound` with the same facts. -/
theorem about_only_withholds [DecidableEq α] (sameRun sameSubject declared : Bool)
    (recorded wanted : List α) (intact : Bool)
    (h : aboutBound sameRun sameSubject declared recorded wanted intact = true) :
    sameRun = true ∧ sameSubject = true ∧ intact = true := by
  have := (about_bound_iff sameRun sameSubject declared recorded wanted intact).mp h
  exact ⟨this.1, this.2.1, this.2.2.1⟩

/-- With none declared and none recorded, `aboutBound` is `gate::bound`, and
`answer` over one non-withdrawn subject is its standing. -/
theorem no_about_unchanged [DecidableEq α] (sameRun sameSubject : Bool)
    (wanted : List α) (intact : Bool) (m : Bool) :
    aboutBound sameRun sameSubject false ([] : List α) wanted intact =
      (sameRun && sameSubject && intact) ∧
    (answer none [⟨m, false⟩] = .met ↔ m = true) := by
  constructor
  · simp [aboutBound]
  · cases m <;> simp [answer, newestUnmet, newestUnmet.go]

/-- For a record subject, bound needs both `recordBound` and the `about` subject. -/
theorem record_and_about [DecidableEq α] (sameRun : Bool)
    (recId recDigest id digest recorded wanted : List α) (intact : Bool) :
    aboutBound sameRun (Calculus.sameRecord recId recDigest id digest) true recorded wanted intact = true ↔
      Calculus.recordBound sameRun recId recDigest id digest intact = true ∧
        recorded ≠ [] ∧ wanted ≠ [] ∧ recorded = wanted := by
  rw [about_bound_iff]
  simp [Calculus.recordBound, and_assoc]

/-! ## File-state theorems -/

/-- A reader that gives no file takes any recorded state. -/
theorem file_is_state [DecidableEq α] (recorded : List (FileDigest α)) :
    fresh recorded ([] : List (FileDigest α)) = true := rfl

/-- A reader that gives a file whose digest differs from every recorded entry
for that name never reads the receipt as fresh. -/
theorem other_file_never_fresh [DecidableEq α] (recorded asked : List (FileDigest α))
    (g : FileDigest α) (hg : g ∈ asked)
    (hdiff : ∀ r ∈ recorded, r.name = g.name → r.digest ≠ g.digest) :
    fresh recorded asked = false := by
  unfold fresh
  cases hf : asked.all (fun x => hasFile recorded x.name x.digest)
  · rfl
  · rw [List.all_eq_true] at hf
    have h1 := hf g hg
    unfold hasFile at h1
    rw [Bool.and_eq_true, List.any_eq_true] at h1
    obtain ⟨_, r, hr, hmatch⟩ := h1
    rw [Bool.and_eq_true] at hmatch
    exact absurd (of_decide_eq_true hmatch.2) (hdiff r hr (of_decide_eq_true hmatch.1))

/-! ## Withdrawal theorems -/

/-- A valid receipt whose digest `seen` does not name spends the withdrawal. -/
theorem unseen_receipt_spends_withdrawal [DecidableEq α] (sameRun sameSubject : Bool)
    (recorded wanted : List α) (intact : Bool)
    (seen receipts : List (List α)) (r : List α) (hr : r ∈ receipts) (hn : r ∉ seen) :
    withdrawn sameRun sameSubject recorded wanted intact seen receipts = false := by
  unfold withdrawn
  cases hw : receipts.all (fun x => hasDigest seen x)
  · simp [hw]
  · rw [List.all_eq_true] at hw
    have h1 := hw r hr
    unfold hasDigest at h1
    rw [List.any_eq_true] at h1
    obtain ⟨s, hs, heq⟩ := h1
    have : s = r := of_decide_eq_true heq
    subst this
    exact absurd hs hn

/-- A statement that is not intact, or of another run or subject, covers nothing. -/
theorem unbound_withdrawal_covers_nothing [DecidableEq α] (sameRun sameSubject : Bool)
    (recorded wanted : List α) (intact : Bool) (seen receipts : List (List α))
    (h : aboutBound sameRun sameSubject true recorded wanted intact = false) :
    withdrawn sameRun sameSubject recorded wanted intact seen receipts = false := by
  simp [withdrawn, h]

/-! ## Answer theorems (`Calculus.everySubject`) -/

private theorem newestUnmet_go_none (subjects : List Subject) (n : Nat) (hn : n ≤ subjects.length) :
    newestUnmet.go subjects n = none ↔
      ∀ j (hj : j < n), subjects[j].withdrawn = true ∨ subjects[j].met = true := by
  induction n with
  | zero => simp [newestUnmet.go]
  | succ k ih =>
    have hkl : k < subjects.length := by omega
    have hget : subjects[k]? = some subjects[k] := List.getElem?_eq_getElem hkl
    simp only [newestUnmet.go, hget]
    by_cases hu : (!subjects[k].withdrawn && !subjects[k].met) = true
    · simp only [hu, ↓reduceIte, reduceCtorEq, false_iff]
      intro hall
      have hk := hall k (by omega)
      cases hw : subjects[k].withdrawn <;> cases hm : subjects[k].met <;> simp [hw, hm] at hu hk
    · simp only [hu, Bool.false_eq_true, ↓reduceIte]
      rw [ih (by omega)]
      have hkt : subjects[k].withdrawn = true ∨ subjects[k].met = true := by
        cases hw : subjects[k].withdrawn <;> cases hm : subjects[k].met <;> simp [hw, hm] at hu ⊢
      constructor
      · intro h j hj
        by_cases hjk : j < k
        · exact h j hjk
        · have : j = k := by omega
          subst this; exact hkt
      · intro h j hj
        exact h j (by omega)

private theorem newestUnmet_go_some (subjects : List Subject) (n i : Nat) (hn : n ≤ subjects.length) :
    newestUnmet.go subjects n = some i ↔
      ∃ hi : i < n, (subjects[i]'(by omega)).withdrawn = false ∧
        (subjects[i]'(by omega)).met = false ∧
        ∀ j (hj1 : i < j) (hj2 : j < n),
          (subjects[j]'(by omega)).withdrawn = true ∨ (subjects[j]'(by omega)).met = true := by
  induction n with
  | zero => simp [newestUnmet.go]
  | succ k ih =>
    have hkl : k < subjects.length := by omega
    have hget : subjects[k]? = some subjects[k] := List.getElem?_eq_getElem hkl
    simp only [newestUnmet.go, hget]
    by_cases hu : (!subjects[k].withdrawn && !subjects[k].met) = true
    · have hwk : subjects[k].withdrawn = false := by
        cases hw : subjects[k].withdrawn <;> simp [hw] at hu ⊢
      have hmk : subjects[k].met = false := by
        cases hm : subjects[k].met <;> simp [hm] at hu ⊢
      simp only [hu, ↓reduceIte, Option.some.injEq]
      constructor
      · intro heq; subst heq
        exact ⟨by omega, hwk, hmk, fun j hj1 hj2 => by omega⟩
      · rintro ⟨hi, _, _, hgt⟩
        by_cases hik : i = k
        · exact hik.symm
        · have := hgt k (by omega) (by omega)
          simp [hwk, hmk] at this
    · simp only [hu, Bool.false_eq_true, ↓reduceIte]
      rw [ih (by omega)]
      have hkt : subjects[k].withdrawn = true ∨ subjects[k].met = true := by
        cases hw : subjects[k].withdrawn <;> cases hm : subjects[k].met <;> simp [hw, hm] at hu ⊢
      constructor
      · rintro ⟨hi, hw, hm, hgt⟩
        refine ⟨by omega, hw, hm, fun j hj1 hj2 => ?_⟩
        by_cases hjk : j < k
        · exact hgt j hj1 hjk
        · have : j = k := by omega
          subst this; exact hkt
      · rintro ⟨hi, hw, hm, hgt⟩
        have hik : i ≠ k := by
          intro e; subst e; simp [hw, hm] at hkt
        exact ⟨by omega, hw, hm, fun j hj1 hj2 => hgt j hj1 (by omega)⟩

/-- Unnamed `Met` needs every non-withdrawn subject met, and at least one exists. -/
theorem unnamed_met_needs_every_subject (subjects : List Subject) :
    answer none subjects = .met ↔
      (∃ s ∈ subjects, s.withdrawn = false) ∧
        ∀ s ∈ subjects, s.withdrawn = false → s.met = true := by
  unfold answer newestUnmet
  cases hs : subjects with
  | nil => simp [newestUnmet, newestUnmet.go]
  | cons x xs =>
    simp only [List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte]
    cases hnu : newestUnmet.go (x :: xs) (x :: xs).length with
    | some i =>
      simp only [reduceCtorEq, false_iff]
      rintro ⟨_, hall⟩
      obtain ⟨hi, hwi, hmi, _⟩ := (newestUnmet_go_some (x :: xs) (x :: xs).length i (Nat.le_refl _)).mp hnu
      have hmem : (x :: xs)[i] ∈ (x :: xs) := List.getElem_mem hi
      have := hall _ hmem hwi
      simp [hmi] at this
    | none =>
      have hnone := (newestUnmet_go_none (x :: xs) (x :: xs).length (Nat.le_refl _)).mp hnu
      have hall : ∀ s ∈ (x :: xs), s.withdrawn = false → s.met = true := by
        intro s hs hnw
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hs
        cases hnone j hj with
        | inl hw => simp [hnw] at hw
        | inr hm => exact hm
      by_cases hany : (x :: xs).any (fun s => !s.withdrawn) = true
      · simp only [hany, ↓reduceIte, true_iff]
        rw [List.any_eq_true] at hany
        obtain ⟨s, hs, hnw⟩ := hany
        exact ⟨⟨s, hs, by simpa using hnw⟩, hall⟩
      · simp only [hany, Bool.false_eq_true, ↓reduceIte, reduceCtorEq, false_iff]
        rintro ⟨⟨s, hs, hnw⟩, _⟩
        exact hany (List.any_eq_true.mpr ⟨s, hs, by simp [hnw]⟩)

/-- Unnamed `Unmet(i)` names the newest non-withdrawn unmet subject. -/
theorem unmet_is_named (subjects : List Subject) (i : Nat) :
    answer none subjects = .unmet i ↔
      ∃ hi : i < subjects.length, subjects[i].withdrawn = false ∧ subjects[i].met = false ∧
        ∀ j (hj1 : i < j) (hj2 : j < subjects.length),
          subjects[j].withdrawn = true ∨ subjects[j].met = true := by
  unfold answer newestUnmet
  cases hs : subjects with
  | nil => simp
  | cons x xs =>
    simp only [List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte]
    cases hnu : newestUnmet.go (x :: xs) (x :: xs).length with
    | some k =>
      simp only [Answer.unmet.injEq]
      obtain ⟨hk, hwk, hmk, hgt⟩ := (newestUnmet_go_some (x :: xs) (x :: xs).length k (Nat.le_refl _)).mp hnu
      constructor
      · intro hki; subst hki; exact ⟨hk, hwk, hmk, hgt⟩
      · rintro ⟨hi, hw, hm, hgt'⟩
        have h' := (newestUnmet_go_some (x :: xs) (x :: xs).length i (Nat.le_refl _)).mpr
          ⟨hi, hw, hm, hgt'⟩
        rw [hnu] at h'; simpa using h'
    | none =>
      have hnone := (newestUnmet_go_none (x :: xs) (x :: xs).length (Nat.le_refl _)).mp hnu
      constructor
      · intro h
        by_cases ha : (x :: xs).any (fun s => !s.withdrawn) = true
        · simp [ha] at h
        · simp [ha] at h
      · rintro ⟨hi, hw, hm, _⟩
        cases hnone i hi with
        | inl h => simp [hw] at h
        | inr h => simp [hm] at h

/-- A named reader judges that subject alone. -/
theorem named_judges_one (subjects : List Subject) (i : Nat) :
    answer (some i) subjects = .met ↔ ∃ hi : i < subjects.length, subjects[i].met = true := by
  unfold answer
  dsimp only
  by_cases hi : i < subjects.length
  · have hget : subjects[i]? = some subjects[i] := List.getElem?_eq_getElem hi
    rw [hget]
    cases hm : subjects[i].met <;> simp [hi, hm]
  · have hget : subjects[i]? = none := List.getElem?_eq_none (by omega)
    rw [hget]
    simp [hi]

/-- When every subject is withdrawn, the unnamed answer is never `Met`. -/
theorem withdrawal_never_meets (subjects : List Subject)
    (h : ∀ s ∈ subjects, s.withdrawn = true) :
    answer none subjects ≠ .met := by
  intro hm
  obtain ⟨⟨s, hs, hnw⟩, _⟩ := (unnamed_met_needs_every_subject subjects).mp hm
  rw [h s hs] at hnw
  simp at hnw

/-- If the unnamed answer is `Met` while subject `i` is withdrawn, some other
subject is not withdrawn and is met on its own. -/
theorem withdrawal_needs_another_met (subjects : List Subject) (i : Nat)
    (hi : i < subjects.length) (hw : subjects[i].withdrawn = true)
    (hmet : answer none subjects = .met) :
    ∃ j, ∃ hj : j < subjects.length, j ≠ i ∧
      subjects[j].withdrawn = false ∧ subjects[j].met = true := by
  obtain ⟨⟨s, hs, hnw⟩, hall⟩ := (unnamed_met_needs_every_subject subjects).mp hmet
  obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hs
  have hne : j ≠ i := by intro e; subst e; simp [hw] at hnw
  exact ⟨j, hj, hne, hnw, hall _ (List.getElem_mem hj) hnw⟩

/-- With every subject withdrawn, the answer is `NoneYet` when empty and
`AllWithdrawn` when non-empty. -/
theorem nothing_asked_says_why (subjects : List Subject)
    (h : ∀ s ∈ subjects, s.withdrawn = true) :
    (subjects = [] → answer none subjects = .noneYet) ∧
    (subjects ≠ [] → answer none subjects = .allWithdrawn) := by
  constructor
  · intro he; subst he; rfl
  · intro hne
    unfold answer newestUnmet
    cases hs : subjects with
    | nil => exact absurd hs hne
    | cons x xs =>
      simp only [List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte]
      have hnone : newestUnmet.go (x :: xs) (x :: xs).length = none :=
        (newestUnmet_go_none (x :: xs) (x :: xs).length (Nat.le_refl _)).mpr
          fun j hj => Or.inl (h _ (by rw [hs]; exact List.getElem_mem hj))
      have hnoany : (x :: xs).any (fun s => !s.withdrawn) = false := by
        cases ha : (x :: xs).any (fun s => !s.withdrawn)
        · rfl
        · rw [List.any_eq_true] at ha
          obtain ⟨s, hsm, hnw⟩ := ha
          have := h s (by rw [hs]; exact hsm)
          simp [this] at hnw
      rw [hnone]
      simp [hnoany]

end Calculus.GateAbout
