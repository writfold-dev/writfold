/-!
# Revising the remaining route (#110)

An index names a whole original step. The caller supplies the root instance
and whether a close or a lock fixes each position, including the prefix.
-/
namespace Calculus

variable {α : Type}

/-- The original occupant occurs somewhere in the proposal. Its replacement
comes from the same root, and must be the occupant itself when fixed. -/
def replanAt (slots : List (α × Bool)) (order : List Nat) (i : Nat) (hi : i < slots.length) : Prop :=
  i ∈ order ∧ ∃ j, order[i]? = some j ∧
    slots[j]?.map Prod.fst = some slots[i].1 ∧ (slots[i].2 = true → j = i)

/-- Check the entire route, including fixed slots. Identity is allowed. -/
def replan (slots : List (α × Bool)) (order : List Nat) : Prop :=
  slots.length = order.length ∧ ∀ i hi, replanAt slots order i hi

private theorem exhaust {n : Nat} {order : List Nat} (len : n = order.length)
    (all : ∀ i, i < n → i ∈ order) : order.Perm (List.range n) := by
  induction n generalizing order with
  | zero => cases order <;> simp_all
  | succ n ih =>
    obtain ⟨l, r, rfl⟩ := List.append_of_mem (all n (by omega))
    rw [List.range_succ]
    apply List.perm_middle.trans
    apply List.Perm.trans _ (List.perm_append_singleton n _).symm
    apply List.Perm.cons
    apply ih
    · simp at len ⊢; omega
    · intro i hi
      simpa [Nat.ne_of_lt hi] using all i (by omega)

/-- Exactly the permutations of all original steps, with no drop, repeat or
extra step, that respect root boundaries and fixed positions are valid. -/
theorem replan_preserves_obligations (slots : List (α × Bool)) (order : List Nat) :
    replan slots order ↔ order.Perm (List.range slots.length) ∧
      ∀ i (hi : i < slots.length), ∃ j, order[i]? = some j ∧
        slots[j]?.map Prod.fst = some slots[i].1 ∧ (slots[i].2 = true → j = i) := by
  constructor
  · rintro ⟨len, all⟩
    exact ⟨exhaust len (fun i hi => (all i hi).1), fun i hi => (all i hi).2⟩
  · rintro ⟨perm, placed⟩
    exact ⟨by simpa using perm.length_eq.symm,
      fun i hi => ⟨perm.mem_iff.mpr (List.mem_range.mpr hi), placed i hi⟩⟩

/-- Every fixed position still refers to its original step, even when
there are movable steps on both sides. -/
theorem historical_events_unchanged {slots : List (α × Bool)} {order : List Nat}
    (valid : replan slots order) (i : Nat) (hi : i < slots.length) (fixed : slots[i].2 = true) :
    order[i]? = some i := by
  obtain ⟨j, at_i, _, keep⟩ := (valid.2 i hi).2
  exact (keep fixed) ▸ at_i

end Calculus
