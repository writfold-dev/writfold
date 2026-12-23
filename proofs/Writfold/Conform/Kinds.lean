import Writfold.Conform.Words
import Writfold.Vocab
import Calculus.Kinds
import Calculus.Namespaces
import Writfold.Conform.Resolve
import Writfold.Conform.Search
import Writfold.Conform.WordsVocab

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

/-! ## `valued`, `each`, `paired` (#938) -/

theorem valued_implements (n : Bool) (s : vocab.Shape) (v : vocab.Seen) (a : Bool) :
    vocab.value.valued n s v a ⦃ r => factTri r = Calculus.valued n (shapeOf s) (seenOf v) a ⦄ := by
  apply WP.spec_mono (Core.Vocab.valued_spec n s v a)
  intro r hr; subst hr
  cases v <;> cases s <;> cases n <;>
    simp [Core.Vocab.valuedOf, Core.Vocab.typedOf, shapeOf, seenOf, Calculus.valued,
      Calculus.typed, inRange_of, factTri_ite] <;> (try rfl)

theorem mem_factTri (xs : List guard.Fact) (f : guard.Fact) :
    factTri f ∈ xs.map factTri ↔ f ∈ xs := by
  constructor
  · intro h
    obtain ⟨g, hg, he⟩ := List.mem_map.mp h
    have : g = f := by cases g <;> cases f <;> first | rfl | cases he
    exact this ▸ hg
  · intro h; exact List.mem_map.mpr ⟨f, h, rfl⟩

theorem items_implements (xs : List guard.Fact) :
    factTri (Core.Vocab.itemsOf xs) = Calculus.Tri.all (xs.map factTri) := by
  have hno : Calculus.Tri.no ∈ xs.map factTri ↔ guard.Fact.Unmet ∈ xs := mem_factTri xs .Unmet
  have hu : Calculus.Tri.unknown ∈ xs.map factTri ↔ guard.Fact.Unknown ∈ xs :=
    mem_factTri xs .Unknown
  unfold Core.Vocab.itemsOf
  cases h : Calculus.Tri.all (xs.map factTri) with
  | yes =>
    have hy := (Calculus.Tri.all_eq_yes _).1 h
    have h1 : guard.Fact.Unmet ∉ xs := fun m => Calculus.Tri.noConfusion (hy _ (hno.2 m))
    have h2 : guard.Fact.Unknown ∉ xs := fun m => Calculus.Tri.noConfusion (hy _ (hu.2 m))
    simp [h1, h2, factTri]
  | no =>
    have h1 := hno.1 ((Calculus.Tri.all_eq_no _).1 h)
    simp [h1, factTri]
  | unknown =>
    have h1 : guard.Fact.Unmet ∉ xs := fun m => by
      rw [(Calculus.Tri.all_eq_no _).2 (hno.2 m)] at h; cases h
    have h2 : guard.Fact.Unknown ∈ xs := by
      refine Classical.byContradiction fun m => ?_
      have : Calculus.Tri.all (xs.map factTri) = .yes := by
        refine (Calculus.Tri.all_eq_yes _).2 fun t ht => ?_
        cases t with
        | yes => rfl
        | no => exact absurd (hno.1 ht) h1
        | unknown => exact absurd (hu.1 ht) m
      rw [this] at h; cases h
    simp [h1, h2, factTri]

theorem each_fit_implements (list : Bool) (xs : Slice guard.Fact) :
    vocab.value.each list xs ⦃ r => factTri r = Calculus.each list (xs.val.map factTri) ⦄ := by
  apply WP.spec_mono (Core.Vocab.each_spec list xs)
  intro r hr; subst hr
  cases list
  · rfl
  · simp [Core.Vocab.eachOf, Calculus.each, items_implements]

/-- A pair of the kernel's facts as the calculus's pair. -/
def pairTri (p : guard.Fact × guard.Fact) : Calculus.Tri × Calculus.Tri :=
  (factTri p.1, factTri p.2)

theorem paired_implements (ps : Slice (guard.Fact × guard.Fact)) :
    vocab.value.paired ps ⦃ r => factTri r = Calculus.paired (ps.val.map pairTri) ⦄ := by
  apply WP.spec_mono (Core.Vocab.paired_spec ps)
  intro r hr; subst hr
  have hyes : Calculus.paired (ps.val.map pairTri) = .yes ↔
      (guard.Fact.Met, guard.Fact.Met) ∈ ps.val := by
    rw [Calculus.paired_yes_iff]
    constructor
    · rintro ⟨p, hp, rfl⟩
      obtain ⟨⟨a, b⟩, hm, he⟩ := List.mem_map.mp hp
      cases a <;> cases b <;> simp [pairTri, factTri] at he
      exact hm
    · intro h; exact ⟨_, List.mem_map.mpr ⟨_, h, rfl⟩, rfl⟩
  have hno : Calculus.paired (ps.val.map pairTri) = .no ↔
      ps.val.any Core.Vocab.openPair = false := by
    rw [Calculus.paired_no_iff, List.any_eq_false]
    constructor
    · intro h p hp
      have := h _ (List.mem_map.mpr ⟨p, hp, rfl⟩)
      obtain ⟨a, b⟩ := p
      cases a <;> cases b <;> simp [pairTri, factTri, Core.Vocab.openPair] at this ⊢
    · intro h t ht
      obtain ⟨⟨a, b⟩, hm, rfl⟩ := List.mem_map.mp ht
      have := h _ hm
      cases a <;> cases b <;> simp [pairTri, factTri, Core.Vocab.openPair] at this ⊢
  unfold Core.Vocab.pairedOf
  cases h : Calculus.paired (ps.val.map pairTri) with
  | yes => simp [hyes.1 h, factTri]
  | no =>
    have h1 : (guard.Fact.Met, guard.Fact.Met) ∉ ps.val := fun m => by
      rw [hyes.2 m] at h; cases h
    simp [h1, hno.1 h, factTri]
  | unknown =>
    have h1 : (guard.Fact.Met, guard.Fact.Met) ∉ ps.val := fun m => by
      rw [hyes.2 m] at h; cases h
    have h2 : ps.val.any Core.Vocab.openPair = true := by
      cases hb : ps.val.any Core.Vocab.openPair with
      | true => rfl
      | false => rw [hno.2 hb] at h; cases h
    simp [h1, h2, factTri]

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
