import Calculus.Account
/-!
# The citations of one decision (#422, law U)

A missing or inconclusive check leaves its occurrence unjudged. A cut adds
one remainder to the account, not an occurrence to the examined list.
-/
namespace Calculus

def citationMember : Tri → Member × Tri
  | .unknown => (.remainder, .unknown)
  | t => (.judged, t)

def citationMembers (ts : List Tri) (cut : Bool) : List (Member × Tri) :=
  ts.map citationMember ++ if cut then [(.remainder, .unknown)] else []

/-- A decision's citation account is whole exactly when the scan ended and
no occurrence lacks a judgment. -/
theorem citation_whole (ts : List Tri) (cut : Bool) :
    whole ((citationMembers ts cut).map (·.1)) = true ↔ cut = false ∧ Tri.unknown ∉ ts := by
  have h (t : Tri) : (citationMember t).1 = .remainder ↔ t = .unknown := by
    cases t <;> simp [citationMember]
  cases cut <;> simp [whole_iff_no_remainder, citationMembers, List.mem_map, h, Function.comp_def]

/-- A stale citation decides even over a cut. Otherwise currency needs a
whole, nonempty account. -/
theorem citation_universal (ts : List Tri) (cut : Bool) :
    universal false (citationMembers ts cut) =
      if Tri.no ∈ ts then .no
      else if cut = false ∧ Tri.unknown ∉ ts ∧ ts ≠ [] then .yes else .unknown := by
  have hj : judgedOf (citationMembers ts cut) = ts.filter (· != .unknown) := by
    induction ts with
    | nil => cases cut <;> rfl
    | cons t ts ih =>
      unfold judgedOf citationMembers at *
      cases t <;> simp [citationMember, ih]
  by_cases hn : Tri.no ∈ ts
  · rw [ite_eq_left hn]; apply universal_no_of_witness
    simp [hj, hn]
  rw [ite_eq_right hn]
  have hn' : Tri.no ∉ judgedOf (citationMembers ts cut) := by simp [hj, hn]
  have hno : universal false (citationMembers ts cut) ≠ .no := by
    unfold universal
    simp only [hn', ↓reduceIte]
    split
    · simp
    split <;> simp [Tri.all_eq_no, hn']
  by_cases h : cut = false ∧ Tri.unknown ∉ ts ∧ ts ≠ []
  · rw [ite_eq_left h]
    have hall : ∀ t ∈ ts, t = .yes := by
      intro t ht
      cases t with
      | yes => rfl
      | no => exact absurd ht hn
      | unknown => exact absurd ht h.2.1
    have he : judgedOf (citationMembers ts cut) = ts := by
      rw [hj, List.filter_eq_self.mpr (by intro t ht; rw [hall t ht]; rfl)]
    rw [universal_yes_iff, he]
    exact ⟨(citation_whole ts cut).mpr ⟨h.1, h.2.1⟩, hall, Or.inr h.2.2⟩
  rw [ite_eq_right h]
  have hny : universal false (citationMembers ts cut) ≠ .yes := by
    by_cases hr : Member.remainder ∈ (citationMembers ts cut).map (·.1)
    · exact remainder_never_whole false _ hr
    obtain ⟨hc, hu⟩ := (citation_whole ts cut).mp ((whole_iff_no_remainder _).mpr hr)
    have he : ts = [] := Classical.byContradiction fun hne => h ⟨hc, hu, hne⟩
    exact empty_never_yes _ (by rw [hj, he]; rfl)
  cases he : universal false (citationMembers ts cut) with
  | yes => exact absurd he hny
  | no => exact absurd he hno
  | unknown => rfl

end Calculus
