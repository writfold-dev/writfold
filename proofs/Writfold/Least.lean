import Aeneas

/-!
# The least failing index (#389)

A generic list function and its loop lemmas, moved from `Plan.lean`: the
kernels whose loops it describes need not import the plan kernel's proofs.
-/

namespace Writfold.Core.Plan

/-- The least index whose element fails `p`; `none` when every element
satisfies it. -/
def leastFailing {α : Type} (p : α → Bool) : List α → Option Nat
  | [] => none
  | x :: l => if p x then (leastFailing p l).map (· + 1) else some 0

theorem leastFailing_none_iff {α : Type} (p : α → Bool) (l : List α) :
    leastFailing p l = none ↔ ∀ x ∈ l, p x = true := by
  induction l with
  | nil => simp [leastFailing]
  | cons x l ih =>
    cases hx : p x <;> simp [leastFailing, hx, ih]

theorem leastFailing_some_iff {α : Type} (p : α → Bool) (l : List α) (i : Nat) :
    leastFailing p l = some i ↔
      ∃ h : i < l.length, p l[i] = false ∧
        ∀ j (hj : j < i), p (l[j]'(Nat.lt_trans hj h)) = true := by
  induction l generalizing i with
  | nil => simp [leastFailing]
  | cons x l ih =>
    cases hx : p x
    · simp only [leastFailing, hx, Bool.false_eq_true, ↓reduceIte, Option.some.injEq]
      constructor
      · rintro rfl
        exact ⟨by simp, by simpa using hx, fun j hj => absurd hj (Nat.not_lt_zero _)⟩
      · rintro ⟨_, _, hall⟩
        cases i with
        | zero => rfl
        | succ i =>
          have := hall 0 (by omega)
          simp [hx] at this
    · simp only [leastFailing, hx, ↓reduceIte]
      cases i with
      | zero =>
        simp only [Option.map_eq_some_iff, Nat.add_eq_zero_iff, one_ne_zero, and_false,
          exists_false, false_iff]
        rintro ⟨_, h0, _⟩
        simp [hx] at h0
      | succ i =>
        simp only [Option.map_eq_some_iff, Nat.add_right_cancel_iff, exists_eq_right, ih]
        constructor
        · rintro ⟨h, hf, hall⟩
          refine ⟨by simp; omega, by simpa using hf, ?_⟩
          intro j hj
          cases j with
          | zero => simpa using hx
          | succ j => simpa using hall j (by omega)
        · rintro ⟨h, hf, hall⟩
          refine ⟨by simp at h; omega, by simpa using hf, ?_⟩
          intro j hj
          simpa using hall (j + 1) (by omega)

/-- A generic loop lemma: the `while index < len { if !p(xs[index]) return
Some(index); index += 1 }` shape of `current` and `first_owed`. -/
theorem leastFailing_of_prefix {α : Type} (p : α → Bool) (l : List α) (i : Nat)
    (hi : i < l.length) (hf : p l[i] = false)
    (hprefix : ∀ j (hj : j < i), p (l[j]'(Nat.lt_trans hj hi)) = true) :
    leastFailing p l = some i :=
  (leastFailing_some_iff p l i).mpr ⟨hi, hf, hprefix⟩

theorem leastFailing_of_all {α : Type} (p : α → Bool) (l : List α)
    (hall : ∀ j (hj : j < l.length), p l[j] = true) :
    leastFailing p l = none := by
  rw [leastFailing_none_iff]
  intro x hx
  obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hx
  exact hall j hj

end Writfold.Core.Plan
