/-!
# Waiting on a set of owned handles and continuing after told (#1839)

`wait(handles, deadline)` answers from the stages of its set, the deadline
and whether mail arrived in the caller's own queue:
- Only the owner may wait for or stop a handle (`only_owner_controls`,
  `not_owner_refused`).
- An empty set is allowed only with a deadline (`empty_needs_deadline`).
- An already-ended untold handle answers at once (`ended_answers_at_once`,
  `ended_is_member_untold`).
- When no handle in a non-empty owned set is live or untold, `wait` answers
  `nothingToWaitFor` (`nothing_to_wait_for_iff`).
- `due` is answered only when a deadline was given and passed (`due_needs_deadline`).
- A message from the owner continues a resting child only after the child's
  last result was told (`may_continue_requires_told`).
-/
namespace Calculus.Wait

/-- Lifecycle stage of a waited-for handle. -/
inductive Stage where
  | live | endedUntold | told
  deriving DecidableEq

/-- One handle named in a `wait` call. -/
structure Target where
  id : Nat
  owner : Nat
  stage : Stage
  deriving DecidableEq

/-- Why a `wait` call is refused before waiting. -/
inductive Refusal where
  | emptyWithoutDeadline | notOwner
  deriving DecidableEq

/-- What `wait(targets, hasDeadline)` answers. -/
inductive Answer where
  | ended (id : Nat)
  | due
  | woken
  | nothingToWaitFor
  | waiting
  | refused (why : Refusal)
  deriving DecidableEq

/-- Only the owner may wait for or stop a handle. -/
def mayControl (actor owner : Nat) : Bool := decide (actor = owner)

/-- Only the owner may wait for or stop a handle. -/
theorem only_owner_controls (actor owner : Nat) :
    mayControl actor owner = true ↔ actor = owner := by
  simp [mayControl]

/-- Whether a `mail` call from request `mailFrom` may continue a resting
child whose last result was told in request `toldAt`: only after told. -/
def mayContinue (toldAt : Option Nat) (mailFrom : Nat) : Bool :=
  match toldAt with
  | none => false
  | some told => decide (told ≤ mailFrom)

/-- Continuing a resting child requires its last result to have been told
at or before the request whose answer carries the `mail`. -/
theorem may_continue_requires_told (toldAt : Option Nat) (mailFrom : Nat) :
    mayContinue toldAt mailFrom = true ↔ ∃ t, toldAt = some t ∧ t ≤ mailFrom := by
  cases toldAt with
  | none => simp [mayContinue]
  | some t => simp [mayContinue]

/-- Fold targets to `(allOwned, firstEnded, anyLive)`. -/
def scan (actor : Nat) : List Target → Bool × Option Nat × Bool
  | [] => (true, none, false)
  | t :: rest =>
    let r := scan actor rest
    let allOwned := mayControl actor t.owner && r.1
    let firstEnded := match t.stage with
      | .endedUntold => some t.id
      | .live | .told => r.2.1
    let anyLive := match t.stage with
      | .live => true
      | .endedUntold | .told => r.2.2
    (allOwned, firstEnded, anyLive)

/-- Decide what `wait(targets, hasDeadline)` answers for `actor`. -/
def decide (actor : Nat) (targets : List Target) (hasDeadline due woken : Bool) : Answer :=
  match targets with
  | [] =>
    if hasDeadline = false then .refused .emptyWithoutDeadline
    else if woken = true then .woken
    else if due = true then .due
    else .waiting
  | _ :: _ =>
    let s := scan actor targets
    if s.1 = false then .refused .notOwner
    else match s.2.1 with
    | some id => .ended id
    | none =>
      if s.2.2 = false then .nothingToWaitFor
      else if woken = true then .woken
      else if hasDeadline = true && due = true then .due
      else .waiting

private theorem scan_all_owned (actor : Nat) (targets : List Target) :
    (scan actor targets).1 = true ↔ ∀ t ∈ targets, t.owner = actor := by
  induction targets with
  | nil => simp [scan]
  | cons t rest ih =>
    simp only [scan, Bool.and_eq_true, only_owner_controls, ih, List.mem_cons, forall_eq_or_imp]
    constructor
    · rintro ⟨h1, h2⟩; exact ⟨h1.symm, h2⟩
    · rintro ⟨h1, h2⟩; exact ⟨h1.symm, h2⟩

private theorem scan_first_ended_some (actor : Nat) (targets : List Target) (id : Nat) :
    (scan actor targets).2.1 = some id →
      ∃ t ∈ targets, t.id = id ∧ t.stage = .endedUntold := by
  induction targets with
  | nil => simp [scan]
  | cons t rest ih =>
    simp only [scan]
    cases hs : t.stage with
    | endedUntold =>
      intro h; injection h with hid
      exact ⟨t, List.mem_cons_self .., hid, hs⟩
    | live =>
      intro h
      obtain ⟨u, hu, hid, hst⟩ := ih h
      exact ⟨u, List.mem_cons_of_mem _ hu, hid, hst⟩
    | told =>
      intro h
      obtain ⟨u, hu, hid, hst⟩ := ih h
      exact ⟨u, List.mem_cons_of_mem _ hu, hid, hst⟩

private theorem scan_first_ended_none (actor : Nat) (targets : List Target) :
    (scan actor targets).2.1 = none ↔ ∀ t ∈ targets, t.stage ≠ .endedUntold := by
  induction targets with
  | nil => simp [scan]
  | cons t rest ih =>
    simp only [scan, List.mem_cons, forall_eq_or_imp]
    cases hs : t.stage <;> simp [ih]

private theorem scan_any_live (actor : Nat) (targets : List Target) :
    (scan actor targets).2.2 = true ↔ ∃ t ∈ targets, t.stage = .live := by
  induction targets with
  | nil => simp [scan]
  | cons t rest ih =>
    simp only [scan]
    cases hs : t.stage with
    | live =>
      constructor
      · intro _; exact ⟨t, List.mem_cons_self .., hs⟩
      · intro _; rfl
    | endedUntold =>
      simp only [ih, List.mem_cons]
      constructor
      · rintro ⟨u, hu, hl⟩; exact ⟨u, Or.inr hu, hl⟩
      · rintro ⟨u, rfl | hu, hl⟩
        · rw [hs] at hl; cases hl
        · exact ⟨u, hu, hl⟩
    | told =>
      simp only [ih, List.mem_cons]
      constructor
      · rintro ⟨u, hu, hl⟩; exact ⟨u, Or.inr hu, hl⟩
      · rintro ⟨u, rfl | hu, hl⟩
        · rw [hs] at hl; cases hl
        · exact ⟨u, hu, hl⟩

/-- Waiting on an empty set without a deadline is always refused. -/
theorem empty_needs_deadline (actor : Nat) (due woken : Bool) :
    decide actor [] false due woken = .refused .emptyWithoutDeadline := by
  simp [decide]

/-- Naming any handle the caller does not own refuses the call. -/
theorem not_owner_refused (actor : Nat) (targets : List Target) (hasDeadline due woken : Bool)
    (h : ∃ t ∈ targets, t.owner ≠ actor) :
    decide actor targets hasDeadline due woken = .refused .notOwner := by
  cases targets with
  | nil => obtain ⟨_, hm, _⟩ := h; cases hm
  | cons t rest =>
    have hfalse : (scan actor (t :: rest)).1 = false := by
      cases ho : (scan actor (t :: rest)).1 with
      | false => rfl
      | true =>
        obtain ⟨u, hu, hne⟩ := h
        exact absurd ((scan_all_owned actor (t :: rest)).mp ho u hu) hne
    simp [decide, hfalse]

/-- An already-ended untold owned handle answers immediately, even if due or woken. -/
theorem ended_answers_at_once (actor : Nat) (targets : List Target) (hasDeadline due woken : Bool)
    (hown : ∀ t ∈ targets, t.owner = actor)
    (hend : ∃ t ∈ targets, t.stage = .endedUntold) :
    ∃ t ∈ targets, t.stage = .endedUntold ∧
      decide actor targets hasDeadline due woken = .ended t.id := by
  cases targets with
  | nil => obtain ⟨_, hm, _⟩ := hend; cases hm
  | cons t rest =>
    have ho : (scan actor (t :: rest)).1 = true := (scan_all_owned actor (t :: rest)).mpr hown
    cases hf : (scan actor (t :: rest)).2.1 with
    | none =>
      obtain ⟨u, hu, hus⟩ := hend
      exact absurd hus ((scan_first_ended_none actor (t :: rest)).mp hf u hu)
    | some id =>
      obtain ⟨u, hu, hid, hus⟩ := scan_first_ended_some actor (t :: rest) id hf
      refine ⟨u, hu, hus, ?_⟩
      simp [decide, ho, hf, hid]

/-- Any `ended id` answer names an owned, ended-untold target from the set. -/
theorem ended_is_member_untold (actor : Nat) (targets : List Target) (hasDeadline due woken : Bool)
    (id : Nat) (h : decide actor targets hasDeadline due woken = .ended id) :
    ∃ t ∈ targets, t.id = id ∧ t.owner = actor ∧ t.stage = .endedUntold := by
  cases targets with
  | nil =>
    unfold decide at h
    cases hasDeadline <;> cases woken <;> cases due <;> simp at h
  | cons t rest =>
    unfold decide at h
    cases ho : (scan actor (t :: rest)).1 with
    | false => simp [ho] at h
    | true =>
      simp only [ho, Bool.true_eq_false, ite_false] at h
      cases hf : (scan actor (t :: rest)).2.1 with
      | none =>
        simp only [hf] at h
        cases hl : (scan actor (t :: rest)).2.2 <;>
          cases woken <;> cases hasDeadline <;> cases due <;> simp [hl] at h
      | some id' =>
        simp only [hf] at h
        injection h with hid
        subst hid
        obtain ⟨u, hu, hEq, hus⟩ := scan_first_ended_some actor (t :: rest) id' hf
        exact ⟨u, hu, hEq, (scan_all_owned actor (t :: rest)).mp ho u hu, hus⟩

/-- For a non-empty all-owned set, `wait` answers `nothingToWaitFor` iff every
target is already `told` (resting or closed with no untold result). -/
theorem nothing_to_wait_for_iff (actor : Nat) (t : Target) (rest : List Target)
    (hasDeadline due woken : Bool) (hown : ∀ u ∈ t :: rest, u.owner = actor) :
    decide actor (t :: rest) hasDeadline due woken = .nothingToWaitFor ↔
      ∀ u ∈ t :: rest, u.stage = .told := by
  have ho : (scan actor (t :: rest)).1 = true := (scan_all_owned actor (t :: rest)).mpr hown
  constructor
  · intro h u hu
    unfold decide at h
    simp only [ho, Bool.true_eq_false, ite_false] at h
    cases hf : (scan actor (t :: rest)).2.1 with
    | some _ => simp [hf] at h
    | none =>
      simp only [hf] at h
      cases hl : (scan actor (t :: rest)).2.2 with
      | true =>
        simp only [hl, Bool.true_eq_false, ite_false] at h
        repeat' split at h
        all_goals simp at h
      | false =>
        have hne := (scan_first_ended_none actor (t :: rest)).mp hf u hu
        have hnl : u.stage ≠ .live := by
          intro hlu
          have htrue := (scan_any_live actor (t :: rest)).mpr ⟨u, hu, hlu⟩
          rw [hl] at htrue; cases htrue
        cases hs : u.stage with
        | told => rfl
        | live => exact absurd hs hnl
        | endedUntold => exact absurd hs hne
  · intro hall
    have hf : (scan actor (t :: rest)).2.1 = none :=
      (scan_first_ended_none actor (t :: rest)).mpr fun u hu => by rw [hall u hu]; decide
    have hl : (scan actor (t :: rest)).2.2 = false := by
      cases hlv : (scan actor (t :: rest)).2.2 with
      | false => rfl
      | true =>
        obtain ⟨u, hu, hlu⟩ := (scan_any_live actor (t :: rest)).mp hlv
        rw [hall u hu] at hlu; cases hlu
    simp [decide, ho, hf, hl]

/-- `due` is answered only when a deadline was given and has passed. -/
theorem due_needs_deadline (actor : Nat) (targets : List Target) (hasDeadline due woken : Bool)
    (h : decide actor targets hasDeadline due woken = .due) :
    hasDeadline = true ∧ due = true := by
  cases targets with
  | nil =>
    unfold decide at h
    cases hasDeadline <;> cases woken <;> cases due <;> simp_all
  | cons t rest =>
    unfold decide at h
    cases ho : (scan actor (t :: rest)).1
    · simp [ho] at h
    · simp only [ho, Bool.true_eq_false, ite_false] at h
      cases hf : (scan actor (t :: rest)).2.1
      · simp only [hf] at h
        cases hl : (scan actor (t :: rest)).2.2
        · simp [hl] at h
        · simp only [hl, Bool.true_eq_false, ite_false] at h
          cases woken <;> cases hasDeadline <;> cases due <;> simp_all
      · simp [hf] at h

end Calculus.Wait
