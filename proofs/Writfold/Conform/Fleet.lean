import Calculus.Fleet
import Extracted.WritfoldCore.Native.Fleet

/-!
# One writer to a tree, and adopting a child's commit (#526)

`native::fleet::{admit, fresh, adopt, writes}` implement `Calculus.Fleet`
for every input. Creating and removing a child's work tree and the Git
plumbing of adoption are the host's (tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def holderOf : native.fleet.Holder → Calculus.Fleet.Holder
  | .Parent => .parent
  | .Free => .free
  | .Other => .other

def admitOf : native.fleet.Admit → Calculus.Fleet.Admit
  | .NoWrite => .noWrite
  | .Own => .own
  | .Lend => .lend
  | .Refuse => .refuse

def adoptOf : native.fleet.Adopt → Calculus.Fleet.Adopt
  | .Apply => .apply
  | .Again => .again
  | .BaseMoved => .baseMoved
  | .Conflict => .conflict

theorem fleet_admit_implements (ask may ownTree : Bool) (holder : native.fleet.Holder) :
    native.fleet.admit ask may ownTree holder ⦃ r =>
      admitOf r = Calculus.Fleet.admit ask may ownTree (holderOf holder) ⦄ := by
  unfold native.fleet.admit Calculus.Fleet.admit
  cases ask <;> cases may <;> cases ownTree <;> cases holder <;>
    simp [WP.spec_ok, admitOf, holderOf]

theorem fleet_adopt_implements (done baseAncestor clean : Bool) :
    native.fleet.adopt done baseAncestor clean ⦃ r =>
      adoptOf r = Calculus.Fleet.adopt done baseAncestor clean ⦄ := by
  unfold native.fleet.adopt Calculus.Fleet.adopt
  cases done <;> cases baseAncestor <;> cases clean <;> simp [WP.spec_ok, adoptOf]

def takingOf : native.fleet.Taking → Calculus.Fleet.Taking
  | .Take a => .take (adoptOf a)
  | .NotTheirs => .notTheirs
  | .NoTree => .noTree
  | .Running => .running

theorem fleet_taking_implements (theirs ownTree ended done baseAncestor clean : Bool) :
    native.fleet.taking (theirs, ownTree, ended) (done, baseAncestor, clean) ⦃ r =>
      takingOf r = Calculus.Fleet.taking theirs ownTree ended done baseAncestor clean ⦄ := by
  unfold native.fleet.taking Calculus.Fleet.taking
  cases theirs <;> cases ownTree <;> cases ended <;> cases done <;> cases baseAncestor <;>
    cases clean <;> simp [WP.spec_ok, takingOf, Calculus.Fleet.adopt, native.fleet.adopt, adoptOf]

theorem fleet_writes_implements (granted ownTree holdsShared : Bool) :
    native.fleet.writes granted ownTree holdsShared ⦃ r =>
      r = Calculus.Fleet.writes granted ownTree holdsShared ⦄ := by
  unfold native.fleet.writes Calculus.Fleet.writes
  cases granted <;> cases ownTree <;> cases holdsShared <;> simp [WP.spec_ok]

theorem fleet_fresh_implements (last : U64) :
    native.fleet.fresh last ⦃ r =>
      r.map (·.val) = Calculus.Fleet.fresh last.val 18446744073709551615 ⦄ := by
  have hrm : U64.rMax = 18446744073709551615 := by first | rfl | decide | simp [U64.rMax]
  unfold native.fleet.fresh Calculus.Fleet.fresh
  split
  · rename_i h
    have hv : 18446744073709551615 ≤ last.val := by scalar_tac
    simp [WP.spec_ok, hv]
  · rename_i h
    have hv : ¬ 18446744073709551615 ≤ last.val := by scalar_tac
    step as ⟨i, hi⟩
    simp [WP.spec_ok, hv, hi]

end Writfold.Core.Conform
