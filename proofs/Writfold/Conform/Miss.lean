import Writfold.Miss
import Calculus.Referent

/-!
# Links: a reported miss as another name (#22, law R)

`miss::propose` is `Calculus.nameable` over the first five hits, with the
count of records the phrase resolves to exactly read as law R's
resolution (`exactOf`): no record is no referent, one is one, more are
ambiguous. So `nameable_unresolved` and `nameable_unshown` hold of it.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- How many records a phrase resolves to exactly, as law R's resolution:
which record it is does not enter the decision. -/
def exactOf (n : Nat) : Calculus.Resolution Unit :=
  if n = 0 then .none else if n = 1 then .one () else .ambiguous

theorem exactOf_none (n : Nat) : exactOf n = .none ↔ n = 0 := by
  unfold exactOf
  by_cases h0 : n = 0
  · simp [h0]
  · by_cases h1 : n = 1 <;> simp [h0, h1]

/-- Law R at a reported miss (#22): the kernel offers an alias exactly
when `Calculus.nameable` holds of the phrase's resolution, the first five
hits and the target. -/
theorem propose_implements (hs : Slice U32) (t : U32) (e : Bool) (x : Usize) :
    miss.propose hs t e x ⦃ o =>
      o = miss.Offer.Offer ↔ Calculus.nameable (exactOf x.val) (hs.val.take 5) t e ⦄ := by
  apply WP.spec_mono (Core.Miss.offer_iff hs t e x)
  intro o ho
  rw [ho, Calculus.nameable, exactOf_none]
  tauto

/-- Law R at a reported miss, transferred from `Calculus.nameable_unresolved`:
a phrase that names a record already is never offered. -/
theorem propose_named_never (hs : Slice U32) (t : U32) (e : Bool) (x : Usize) :
    miss.propose hs t e x ⦃ o => o = miss.Offer.Offer → x.val = 0 ⦄ := by
  apply WP.spec_mono (propose_implements hs t e x)
  intro o ho hoff
  exact (exactOf_none x.val).mp (Calculus.nameable_unresolved (ho.mp hoff))

end Writfold.Core.Conform
