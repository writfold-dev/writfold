import Writfold.Census
import Writfold.Conform.Words

/-!
# The census of hook sites, linked (#708)

`census::holes` is law U over a listing (`Calculus.owedOf`): the implied marks
are the listing, the present marks the cover, and the holes are the members
left over; `census::implied` is the closed implication table. Writing and
reading the marks file and the numbering of tools are the caller's, tested.
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.Census (markOf)

namespace Writfold.Core.Conform

/-- `holes` lists exactly the members `owedOf` leaves over, each once, and is
empty exactly when the account of the implied marks is whole. -/
theorem census_holes_implements (present : Slice census.Mark)
    (hlen : present.val.length + 1 < Usize.max) :
    census.holes present ⦃ r =>
      (∀ m, m ∈ r.val.map markOf ↔ m ∈ Calculus.Census.holes (present.val.map markOf)) ∧
      (r.val.map markOf).Nodup ∧
      (r.val = [] ↔ Calculus.whole (Calculus.owedOf (Calculus.Census.implied (present.val.map markOf))
        (present.val.map markOf)) = true) ⦄ := by
  apply WP.spec_mono (Census.holes_spec present hlen)
  intro r ⟨hm, hn⟩
  refine ⟨hm, hn, ?_⟩
  rw [← Calculus.Census.holes_none_iff_whole]
  constructor
  · intro h0
    apply List.eq_nil_iff_forall_not_mem.mpr
    intro m hmm
    have := (hm m).mpr hmm
    simp [h0] at this
  · intro h0
    by_cases hr : r.val = []
    · exact hr
    · exfalso
      obtain ⟨a, ha⟩ := List.exists_mem_of_ne_nil _ hr
      have := (hm (markOf a)).mp (List.mem_map_of_mem ha)
      simp [h0] at this

/-- `implied` lists the marks `Calculus.Census.implied` does, each once. -/
theorem census_implied_implements (present : Slice census.Mark)
    (hlen : present.val.length + 1 < Usize.max) :
    census.implied present ⦃ r =>
      (∀ m, m ∈ r.val.map markOf ↔ m ∈ Calculus.Census.implied (present.val.map markOf)) ∧
        (r.val.map markOf).Nodup ⦄ :=
  Census.implied_spec present hlen

def sessionOf : census.Session → Calculus.Census.Session
  | .Named => .named
  | .Unnamed => .unnamed
  | .NoAgent => .noAgent

def lookedOf : guard.require.Looked → Calculus.Census.Looked
  | .No => .no
  | .Failed => .failed
  | .Read => .read

/-- `whole_fact` is `Calculus.Census.wholeFact`. -/
theorem whole_fact_implements (session : census.Session) (marks : guard.require.Looked)
    (started : Bool) (holes : Usize) :
    census.whole_fact session marks started holes ⦃ r =>
      factTri r = Calculus.Census.wholeFact (sessionOf session) (lookedOf marks) started holes.val ⦄ := by
  unfold census.whole_fact
  cases session <;> cases marks <;> cases started <;>
    by_cases h : holes.val = 0 <;>
    simp [WP.spec_ok, factTri, Calculus.Census.wholeFact, sessionOf, lookedOf, h,
      UScalar.eq_equiv] <;>
    first | rfl | (simp only [UScalar.eq_equiv] at *; omega)

end Writfold.Core.Conform
