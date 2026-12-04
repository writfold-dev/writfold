import Calculus.Account
/-!
# The account of a listing (law U over law R)

RFC 2026-12-04-units-per-member (#375). Law U takes its universe as given;
here the universe is the members a source listed, each owed until someone
covers it, whatever the judged party names. A unit rule over a listing
has a law above it: every unit is made of listed members, every listed
member is in a unit, and no unit is made twice.

In its own file, not `Account.lean`, so that the import cones of the
mutants over that file do not move (#362).
-/
namespace Calculus

/-- The account of a listing (law U over law R): the members a source
listed, each judged when someone covered it and left over when no one did.
What was covered and not listed adds nothing. Named `owedOf`: `Calculus.owed`
is the gated count of `Gated.lean`. -/
def owedOf {μ : Type} [DecidableEq μ] (listed covered : List μ) : List Member :=
  listed.map fun m => if m ∈ covered then .judged else .remainder

/-- The covered list never changes how many members are accounted for. -/
theorem owed_length {μ : Type} [DecidableEq μ] (listed covered : List μ) :
    (owedOf listed covered).length = listed.length := by
  simp [owedOf]

/-- A listed member nobody named is left over: it is owed. -/
theorem unnamed_is_owed {μ : Type} [DecidableEq μ] {listed covered : List μ} {m : μ}
    (hl : m ∈ listed) (hc : m ∉ covered) : Member.remainder ∈ owedOf listed covered := by
  simp only [owedOf, List.mem_map]
  exact ⟨m, hl, by simp [hc]⟩

/-- A listing is whole exactly when every listed member was covered. -/
theorem owed_whole_iff {μ : Type} [DecidableEq μ] (listed covered : List μ) :
    whole (owedOf listed covered) = true ↔ ∀ m ∈ listed, m ∈ covered := by
  rw [whole_iff_no_remainder]
  simp only [owedOf, List.mem_map, not_exists, not_and]
  constructor
  · intro h m hm
    by_cases hc : m ∈ covered
    · exact hc
    · exact absurd (by simp [hc]) (h m hm)
  · intro h m hm
    simp [h m hm]

/-- Covering what the source did not list covers nothing. -/
theorem strangers_cover_nothing {μ : Type} [DecidableEq μ] (listed covered extra : List μ)
    (h : ∀ m ∈ extra, m ∉ listed) : owedOf listed (covered ++ extra) = owedOf listed covered := by
  unfold owedOf
  apply List.map_congr_left
  intro m hm
  have : m ∉ extra := fun he => h m he hm
  simp [List.mem_append, this]

/-- A unit rule over a listing of `n` members: every unit is made of listed
members, every listed member is in a unit, and no unit is made twice. -/
structure Enumerates (n : Nat) (units : List (List Nat)) : Prop where
  sound : ∀ u ∈ units, ∀ i ∈ u, i < n
  complete : ∀ i, i < n → ∃ u ∈ units, i ∈ u
  distinct : units.Nodup

/-- Under a rule that enumerates, units all covered leave no listed member
owed. -/
theorem enumerated_cover_is_whole {n : Nat} {units : List (List Nat)} (e : Enumerates n units)
    (cov : List Nat → Bool) (h : ∀ u ∈ units, cov u = true) :
    whole (owedOf (List.range n)
      ((List.range n).filter fun i => units.any fun u => cov u && u.contains i)) = true := by
  rw [owed_whole_iff]
  intro m hm
  have hlt : m < n := List.mem_range.mp hm
  obtain ⟨u, hu, hmu⟩ := e.complete m hlt
  simp only [List.mem_filter, List.any_eq_true, Bool.and_eq_true, List.contains_iff_mem]
  exact ⟨hm, u, hu, h u hu, hmu⟩

end Calculus
