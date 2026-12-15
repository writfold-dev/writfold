/-!
# A recorded exit's premises (#429)

The declaration set is independently known. Its source order may not be.
Record and blob identities are exact; `bad` stands for a malformed identity.
-/
namespace Calculus

variable {α : Type} [DecidableEq α] [BEq α] [LawfulBEq α]

/-- The receipt's own revisions in the supplied order. Used only after
checking the entire join, never to fill a gap. -/
def exitPairs (bad : α) (ids : List α) (rows : List (α × α)) : List (α × α) :=
  ids.map fun k => (k, (rows.lookup k).getD bad)

/-- Outer absence invalidates the observation. Inner absence withholds
only the inputs; a known empty declaration gives `some (some [])`. -/
def exitInputs (bad : α) (ids : List α) (ordered : Bool) (rows : List (α × α)) :
    Option (Option (List (α × α))) :=
  if ids.length = rows.length ∧ ids.Nodup ∧
      ∀ k ∈ ids, k ≠ bad ∧ (rows.lookup k).getD bad ≠ bad then
    some (if ordered then some (exitPairs bad ids rows) else none)
  else none

omit [DecidableEq α] [BEq α] [LawfulBEq α] in
private theorem exhaust {xs ys : List (α × α)} (nd : (xs.map Prod.fst).Nodup)
    (sub : xs ⊆ ys) (len : xs.length = ys.length) : xs.Perm ys := by
  induction xs generalizing ys with
  | nil => cases ys <;> simp_all
  | cons x xs ih =>
    simp only [List.map_cons, List.nodup_cons] at nd
    obtain ⟨l, r, rfl⟩ := List.append_of_mem (sub List.mem_cons_self)
    apply List.Perm.trans _ List.perm_middle.symm
    apply List.Perm.cons
    apply ih nd.2
    · intro y hy
      have hne : y ≠ x := by
        rintro rfl
        exact nd.1 (List.mem_map_of_mem hy)
      have := sub (List.mem_cons_of_mem x hy)
      simpa [hne] using this
    · simp at len ⊢; omega

omit [DecidableEq α] in
private theorem bound {rows : List (α × α)} {k b : α}
    (nd : (rows.map Prod.fst).Nodup) (mem : (k, b) ∈ rows) : rows.lookup k = some b := by
  obtain ⟨l, r, rfl⟩ := List.append_of_mem mem
  refine List.lookup_eq_some_iff.mpr ⟨l, r, rfl, ?_⟩
  intro p hp
  rw [bne_iff_ne]
  simp only [List.map_append, List.map_cons, List.nodup_append] at nd
  exact (nd.2.2 _ (List.mem_map_of_mem hp) k List.mem_cons_self).symm

/-- A known result lists the declared keys in exact order and permutes
all and only the receipt's rows, with no repeat or malformed identity.
Every such join succeeds, including the empty one. -/
theorem exit_inputs_exact (bad : α) (ids : List α) (ordered : Bool)
    (rows pairs : List (α × α)) :
    exitInputs bad ids ordered rows = some (some pairs) ↔
      ordered = true ∧ pairs.map Prod.fst = ids ∧ ids.Nodup ∧ pairs.Perm rows ∧
        ∀ p ∈ pairs, p.1 ≠ bad ∧ p.2 ≠ bad := by
  constructor
  · unfold exitInputs
    split
    · rename_i h
      rcases h with ⟨len, nd, valid⟩
      cases ordered <;> simp only [Bool.false_eq_true, ↓reduceIte, Option.some.injEq]
      · intro h; contradiction
      rintro rfl
      have keys : (exitPairs bad ids rows).map Prod.fst = ids := by simp [exitPairs, Function.comp_def]
      refine ⟨trivial, keys, nd, exhaust (by rw [keys]; exact nd) ?_ (by simp [exitPairs, len]), ?_⟩
      · intro p hp
        obtain ⟨k, hk, rfl⟩ := List.mem_map.mp hp
        have h := (valid k hk).2
        cases he : rows.lookup k with
        | none => simp [he] at h
        | some b =>
          obtain ⟨l, r, hr, _⟩ := List.lookup_eq_some_iff.mp he
          simp [hr]
      · intro p hp
        obtain ⟨k, hk, rfl⟩ := List.mem_map.mp hp
        exact valid k hk
    · intro h; contradiction
  · rintro ⟨rfl, rfl, nd, perm, valid⟩
    have get (p : α × α) (hp : p ∈ pairs) : (rows.lookup p.1).getD bad = p.2 := by
      have h := bound ((perm.map Prod.fst).nodup_iff.mp nd) (perm.mem_iff.mp hp)
      simp [h]
    have check : ∀ k ∈ pairs.map Prod.fst, k ≠ bad ∧ (rows.lookup k).getD bad ≠ bad := by
      intro k hk
      obtain ⟨p, hp, rfl⟩ := List.mem_map.mp hk
      rw [get p hp]; exact valid p hp
    have eq : exitPairs bad (pairs.map Prod.fst) rows = pairs := by
      rw [exitPairs, List.map_map]
      refine Eq.trans ?_ (List.map_id (l := pairs))
      apply List.map_congr_left
      intro p hp
      simp [get p hp]
    rw [exitInputs, ite_eq_left ⟨by simp [perm.length_eq], nd, check⟩, eq]
    rfl

omit [LawfulBEq α] in
/-- Losing only the order cannot excuse an invalid declaration or receipt.
It withholds exactly the list that the same set with a witness would yield. -/
theorem exit_inputs_unknown (bad : α) (ids : List α) (ordered : Bool) (rows : List (α × α)) :
    exitInputs bad ids ordered rows = some none ↔ ordered = false ∧
      ∃ pairs, exitInputs bad ids true rows = some (some pairs) := by
  unfold exitInputs
  split <;> cases ordered <;> simp

end Calculus
