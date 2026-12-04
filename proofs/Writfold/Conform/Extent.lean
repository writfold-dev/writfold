import Writfold.Extent
import Writfold.Each
import Calculus.Extent
import Calculus.Listing

/-!
# Read extent, a cut line and units per member, linked (#371, #375, #387)

`extent.coverage` and `extent.chain` are `Calculus.covered` over the
account their reads give (`readsAccount`: reads in order over the file the
first names, `Calculus.chained`). `extent.read_witness` is
`Calculus.witnessed` over the two digests' word (`sameTri`) and the
coverage's account. `extent.told` is `Calculus.lineWitness`.
`listing.each` and, from two members on, `units.pairs` implement
`Calculus.Enumerates`.

The abstraction `coverageTri` of the kernel's coverage is onto
`Calculus.Tri` (`coverageTri_onto`), so it is no constant.
-/

open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.Extent (tableOf chainOf spanOf fitsB)

namespace Writfold.Core.Conform

/-- What the kernel's coverage says, as the calculus's account. -/
def coverageOf : extent.Coverage → Calculus.Coverage
  | .Whole => some []
  | .Part => some [.remainder]
  | .Untold => none

/-- The kernel's coverage as a word. -/
def coverageTri (c : extent.Coverage) : Calculus.Tri := Calculus.covered (coverageOf c)

theorem coverageTri_onto (t : Calculus.Tri) : ∃ c, coverageTri c = t := by
  cases t
  · exact ⟨.Whole, rfl⟩
  · exact ⟨.Part, rfl⟩
  · exact ⟨.Untold, rfl⟩

/-- The account reads in order give of their file: none for no read; the
chain over the file the first names when every read fits it; else an
account with a line left over. -/
def readsAccount : List extent.Lines → Calculus.Coverage
  | [] => none
  | l :: rest =>
    if (l :: rest).all (fitsB l.total.val) then
      some (Calculus.chained l.total.val ((l :: rest).map spanOf))
    else some [.remainder]

theorem coverageTri_chainOf (ls : List extent.Lines) :
    coverageTri (chainOf ls) = Calculus.covered (readsAccount ls) := by
  cases ls with
  | nil => rfl
  | cons l rest =>
    simp only [chainOf, readsAccount]
    split
    · rename_i hall
      have hw := Calculus.chained_whole_iff l.total.val ((l :: rest).map spanOf)
      split
      · rename_i hr
        show Calculus.covered (some []) = Calculus.covered (some _)
        simp only [Calculus.covered, hw.mpr hr, ↓reduceIte]
        rfl
      · rename_i hr
        have : Calculus.whole (Calculus.chained l.total.val ((l :: rest).map spanOf)) = false := by
          cases h : Calculus.whole (Calculus.chained l.total.val ((l :: rest).map spanOf))
          · rfl
          · exact absurd (hw.mp h) hr
        show Calculus.covered (some [.remainder]) = Calculus.covered (some _)
        simp only [Calculus.covered, this]
        rfl
    · rfl

/-- `extent::chain` is `Calculus.covered` over the account its reads give:
over reads that fit their file, whole exactly when `Calculus.reach` of
their spans, in the order given, is the file's length. -/
theorem extent_chain_implements (reads : Slice extent.Lines) :
    extent.chain reads ⦃ c => coverageTri c = Calculus.covered (readsAccount reads.val) ∧
      ∀ l rest, reads.val = l :: rest → (l :: rest).all (fitsB l.total.val) = true →
        (c = .Whole ↔ l.total.val ≤ Calculus.reach ((l :: rest).map spanOf)) ⦄ := by
  apply WP.spec_mono (Core.Extent.chain_spec reads)
  intro c hc
  refine ⟨by rw [hc, coverageTri_chainOf], ?_⟩
  intro l rest hr hall
  rw [hc, hr]
  simp only [chainOf, hall, ↓reduceIte]
  split <;> simp_all

/-- `extent::coverage` is `Calculus.covered` over the account one read
gives: the chain of one. -/
theorem extent_coverage_implements (o : Option extent.Lines) :
    extent.coverage o ⦃ c => coverageTri c = Calculus.covered (readsAccount o.toList) ⦄ := by
  apply WP.spec_mono (Core.Extent.coverage_spec o)
  intro c hc
  rw [hc]
  cases o with
  | none => rfl
  | some l =>
    rw [← Core.Extent.chainOf_one, coverageTri_chainOf]
    rfl

/-- The word two digests say: the same bytes, other bytes, or not told
when either could not be read. -/
def sameTri (recorded present : List U8) : Calculus.Tri :=
  if recorded = [] ∨ present = [] then .unknown
  else if recorded = present then .yes else .no

/-- `extent::read_witness` is `Calculus.witnessed`: a witness exactly when
that word admits. -/
theorem read_witness_implements (a b : Slice U8) (c : extent.Coverage) (w : Bool) :
    extent.read_witness a b c w ⦃ x =>
      x = (Calculus.witnessed w (sameTri a.val b.val) (coverageOf c)).admits ⦄ := by
  apply WP.spec_mono (Core.Extent.read_witness_spec a b c w)
  intro x hx
  rw [Bool.eq_iff_iff, hx, Calculus.Tri.admits_iff]
  have hs : sameTri a.val b.val = .yes ↔ a.val ≠ [] ∧ b.val ≠ [] ∧ a.val = b.val := by
    unfold sameTri
    by_cases h1 : a.val = [] <;> by_cases h2 : b.val = [] <;> by_cases h3 : a.val = b.val <;>
      simp [h1, h2, h3]
  have hc : Calculus.covered (coverageOf c) = .yes ↔ c = .Whole := by
    cases c <;> simp [coverageOf, Calculus.covered, Calculus.whole, Calculus.remainder]
  cases w
  · rw [Calculus.plain_read_any_extent, hs]; simp
  · rw [Calculus.whole_read_needs_account, hs, hc]; simp [and_assoc]

/-- `extent::told` is `Calculus.lineWitness` over whether each command is
named. -/
theorem told_implements (cut : Bool) (hits : Slice Bool) :
    extent.told cut hits ⦃ x => x = Calculus.lineWitness id cut hits.val ⦄ :=
  Core.Extent.told_spec cut hits

/-- `listing::each` enumerates its listing (`Calculus.Enumerates`). -/
theorem each_implements (n : Usize) :
    listing.each n ⦃ r => match r with
      | none => 64 < n.val
      | some v => Calculus.Enumerates n.val ((Core.Each.nats v.val).map fun i => [i]) ⦄ := by
  apply WP.spec_mono (Core.Each.each_spec n)
  intro r hr
  cases r with
  | none => exact hr
  | some v =>
    simp only at hr ⊢
    rw [hr.2]
    exact Core.Each.range_enumerates n.val

/-- `units::pairs` enumerates its listing from two members on
(`Calculus.Enumerates`); at one member it makes no unit
(`Each.pairs_one_owes_nothing`). -/
theorem pairs_implements (n : Usize) :
    units.pairs n ⦃ r => match r with
      | none => 64 < n.val
      | some v => 2 ≤ n.val →
          Calculus.Enumerates n.val ((Core.Units.nat v.val).map fun p => [p.1, p.2]) ⦄ := by
  apply WP.spec_mono (Core.Units.pairs_spec n)
  intro r hr
  cases r with
  | none => exact hr
  | some v =>
    simp only at hr ⊢
    intro h2
    rw [hr.2]
    exact Core.Each.pairs_enumerates h2

end Writfold.Core.Conform
