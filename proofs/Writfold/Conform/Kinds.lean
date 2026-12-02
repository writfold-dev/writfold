import Writfold.Conform.Words
import Writfold.Conform.Referents
import Writfold.Vocab
import Calculus.Kinds
import Calculus.Namespaces

/-!
# Law V over a chain and a typed value; namespaces (#292, #298)

`is_a` is `Calculus.isA` over the kinds' parents, with fuel the number of
kinds; `typed` is `Calculus.typed`; `scoped` is `Calculus.scoped` over the
counts of a short name's declarations in its own namespace and in the
root. Each link is derived from the kernel's spec theorem.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-! ## `is_a` -/

/-- The kernel's parent table as the calculus's `Up` over indices. -/
def upOf (ups : List vocab.Up) (i : Nat) : Calculus.Up Nat :=
  match Core.Vocab.upAt ups i with
  | .Root => .root
  | .Parent p => .parent p.val
  | .Unread => .unread

theorem searchF_tri (w f : Bool) : factTri (Core.Account.searchF w f) = Calculus.search w f := by
  cases w <;> cases f <;> rfl

theorem isAFrom_eq (ups : List vocab.Up) (l : List Bool) :
    ∀ (n a : Nat) (found : Bool),
      factTri (Core.Vocab.isAFrom ups l n a found) =
        Calculus.search (Calculus.climb (upOf ups) n a).2
          (found || (Calculus.climb (upOf ups) n a).1.any (Core.Vocab.listedAt l)) := by
  intro n
  induction n with
  | zero =>
    intro a found
    simp [Core.Vocab.isAFrom, searchF_tri, Calculus.climb]
  | succ n ih =>
    intro a found
    unfold Core.Vocab.isAFrom
    cases hu : Core.Vocab.upAt ups a with
    | Root =>
      have hr : upOf ups a = .root := by simp [upOf, hu]
      simp [searchF_tri, Calculus.climb_root _ n a hr]
    | Unread =>
      have hr : upOf ups a = .unread := by simp [upOf, hu]
      simp [searchF_tri, Calculus.climb_unread _ n a hr]
    | Parent p =>
      have hr : upOf ups a = .parent p.val := by simp [upOf, hu]
      rw [Calculus.climb_parent _ n a p.val hr]
      simp only [List.any_cons]
      rw [ih p.val (found || Core.Vocab.listedAt l a)]
      simp [Bool.or_assoc]

theorem is_a_implements (up : Slice vocab.Up) (listed : Slice Bool) (kind : Usize) :
    vocab.is_a up listed kind ⦃ r =>
      factTri r = Calculus.isA (upOf up.val) up.val.length (Core.Vocab.listedAt listed.val)
        kind.val ⦄ := by
  apply WP.spec_mono (Core.Vocab.is_a_spec up listed kind)
  intro r hr; subst hr
  rw [isAFrom_eq]
  simp [Calculus.isA]

/-! ## `typed` -/

def shapeOf : vocab.Shape → Calculus.Shape
  | .Text => .text
  | .Int lo hi => .int (lo.map (·.val)) (hi.map (·.val))
  | .Bool => .bool
  | .OneOf => .oneOf

def seenOf : vocab.Seen → Calculus.Seen
  | .Text => .text
  | .Int i => .int i.val
  | .Bool => .bool
  | .Null => .null
  | .Other => .other
  | .Unread => .unread

theorem inRange_of (lo hi : Option Std.I64) (i : Std.I64) :
    Core.Vocab.inRangeOf lo hi i = Calculus.inRange (lo.map (·.val)) (hi.map (·.val)) i.val := by
  cases lo <;> cases hi <;> simp [Core.Vocab.inRangeOf, Calculus.inRange]

theorem factTri_ite (c : Bool) :
    factTri (if c = true then guard.Fact.Met else guard.Fact.Unmet) = if c = true then .yes else .no := by
  cases c <;> rfl

theorem typed_implements (s : vocab.Shape) (v : vocab.Seen) (a : Bool) :
    vocab.typed s v a ⦃ r => factTri r = Calculus.typed (shapeOf s) (seenOf v) a ⦄ := by
  apply WP.spec_mono (Core.Vocab.typed_spec s v a)
  intro r hr; subst hr
  cases v <;> cases s <;>
    simp [Core.Vocab.typedOf, shapeOf, seenOf, Calculus.typed, inRange_of, factTri_ite] <;> (try rfl)

/-! ## `scoped` -/

/-- The own namespace's candidates for a short name, one per declaration. -/
def cands (n : Nat) : List (Calculus.Candidate Nat) :=
  (List.range n).map fun i => ⟨0, some i⟩

theorem resolve_cands (n : Nat) :
    Calculus.resolve (cands n) = if n = 0 then .none else if n = 1 then .one 0 else .ambiguous :=
  resolve_aliases n

theorem scoped_implements (own root : Usize) :
    vocab.scoped own root ⦃ s =>
      (s = .Ambiguous ↔ Calculus.«scoped» (cands own.val) (cands root.val) = .ambiguous) ∧
      (s = .Missing ↔ Calculus.«scoped» (cands own.val) (cands root.val) = .none) ∧
      ((s = .Own ∨ s = .Root) ↔
        ∃ x, Calculus.«scoped» (cands own.val) (cands root.val) = .one x) ⦄ := by
  apply WP.spec_mono (Core.Vocab.scoped_spec own root)
  intro s hs; subst hs
  simp only [Core.Vocab.scopedOf, Calculus.«scoped», Calculus.scopedRes, resolve_cands]
  have hcase : ∀ n : Nat, n = 0 ∨ n = 1 ∨ (n ≠ 0 ∧ n ≠ 1 ∧ 1 < n) := by omega
  have h1 := hcase own.val
  have h2 := hcase root.val
  clear hcase
  rcases h1 with ho | ho | ⟨o0, o1, o2⟩ <;> rcases h2 with hr | hr | ⟨r0, r1, r2⟩ <;>
    simp [*]

end Writfold.Core.Conform
