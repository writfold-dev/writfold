import Extracted.WritfoldCore.Listing
import Writfold.Units
import Calculus.Listing

/-!
# One unit per member (#375)

Theorems over the Aeneas translation of `writfold_core::listing::each`
(`docs/rfcs/2026-12-04-units-per-member.md`), and the law of the shipped
`units::pairs`.

- `each_spec`: up to `MAX_MEMBERS` (64), `each n` is `0, 1, …, n - 1`;
  over it, `None` (`each_over_cap_refused`).
- `each_mem`, `each_len`: a member is listed exactly when it is below `n`,
  and there are `n` of them, so each member has exactly one unit.
- `each_enumerates`: one unit per member enumerates the listing
  (`Calculus.Enumerates`): every unit is made of listed members, every
  listed member is in a unit, no unit twice.
- `pairs_enumerates`: so do pairs, from two members on;
  `pairs_one_owes_nothing`: one member makes no pair, which with
  `empty = "allowed"` covers the checklist with no unit.
- `each_unit_current_iff`: a unit of one member is current exactly when
  the definition, the seed and its own member are unchanged
  (`unit_current_iff` with the second member fixed as unchanged).

Each named theorem unfolds the function it is about, so a mutant of that
function breaks the theorem itself (`proofs/mutants.py`).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Each

/-- The members a list of indices names. -/
def nats (v : List Usize) : List Nat := v.map (·.val)

theorem each_loop_spec (n : Usize) (out : alloc.vec.Vec Usize) (i : Usize)
    (hn : n.val ≤ 64) (hi : i.val ≤ n.val) (hout : nats out.val = List.range i.val) :
    listing.each_loop n out i ⦃ r => nats r.val = List.range n.val ⦄ := by
  unfold listing.each_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec Usize × Usize => n.val - p.2.val)
    (fun p : alloc.vec.Vec Usize × Usize =>
      p.2.val ≤ n.val ∧ nats p.1.val = List.range p.2.val)
  · intro ⟨out, i⟩ ⟨hi, hout⟩
    dsimp only at hi hout
    unfold listing.each_loop.body
    dsimp only
    split
    · rename_i hlt
      have hlen : out.val.length = i.val := by
        have := congrArg List.length hout
        simpa [nats] using this
      have hmax : out.val.length < Usize.max := by scalar_tac
      apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hmax)
      intro out1 hout1
      step as ⟨ i', hi' ⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      have hi1 : i'.val = i.val + 1 := by scalar_tac
      rw [hout1, hi1, List.range_succ, ← hout]
      simp [nats]
    · rename_i hge
      have : i.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      rw [hout, this]
  · exact ⟨hi, hout⟩

/-- Up to 64 members, `each` is every member once, in order; over it,
`None`. -/
theorem each_spec (n : Usize) :
    listing.each n ⦃ r => match r with
      | none => 64 < n.val
      | some v => n.val ≤ 64 ∧ nats v.val = List.range n.val ⦄ := by
  unfold listing.each units.MAX_MEMBERS
  split
  · simp only [WP.spec_ok]; scalar_tac
  · rename_i hle
    have hn : n.val ≤ 64 := by scalar_tac
    apply WP.spec_bind (each_loop_spec n _ 0#usize hn (by simp) (by simp [nats]))
    intro v hv
    simp only [WP.spec_ok]
    exact ⟨hn, hv⟩

/-- `each` never fails, for any input. -/
theorem each_total (n : Usize) : listing.each n ⦃ _ => True ⦄ :=
  WP.spec_mono (each_spec n) (fun _ _ => trivial)

/-- `None` exactly over 64 members, never a shorter list. -/
theorem each_over_cap_refused (n : Usize) :
    listing.each n ⦃ r => r = none ↔ 64 < n.val ⦄ := by
  apply WP.spec_mono (each_spec n)
  intro r hr
  cases r with
  | none => simpa using hr
  | some v => simp only [reduceCtorEq, false_iff, not_lt]; exact hr.1

/-- A member is listed exactly when it is below `n`. -/
theorem each_mem (n : Usize) :
    listing.each n ⦃ r => ∀ v, r = some v → ∀ i, i ∈ nats v.val ↔ i < n.val ⦄ := by
  apply WP.spec_mono (each_spec n)
  intro r hr v hv i
  subst hv
  rw [hr.2, List.mem_range]

/-- `n` units: each member has exactly one. -/
theorem each_len (n : Usize) :
    listing.each n ⦃ r => ∀ v, r = some v → v.val.length = n.val ⦄ := by
  apply WP.spec_mono (each_spec n)
  intro r hr v hv
  subst hv
  have := congrArg List.length hr.2
  simpa [nats] using this

/-- One unit per member enumerates the listing. -/
theorem range_enumerates (n : Nat) :
    Calculus.Enumerates n ((List.range n).map fun i => [i]) where
  sound := by
    intro u hu i hi
    obtain ⟨j, hj, rfl⟩ := List.mem_map.mp hu
    simp only [List.mem_singleton] at hi
    subst hi
    exact List.mem_range.mp hj
  complete := by
    intro i hi
    exact ⟨[i], List.mem_map.mpr ⟨i, List.mem_range.mpr hi, rfl⟩, List.mem_singleton_self i⟩
  distinct := by
    apply List.Nodup.map
    · intro a b h; simpa using h
    · exact List.nodup_range

/-- `each` enumerates its listing (`Calculus.Enumerates`). -/
theorem each_enumerates (n : Usize) :
    listing.each n ⦃ r => ∀ v, r = some v →
      Calculus.Enumerates n.val ((nats v.val).map fun i => [i]) ⦄ := by
  apply WP.spec_mono (each_spec n)
  intro r hr v hv
  subst hv
  rw [hr.2]
  exact range_enumerates n.val

/-! ## Pairs -/

/-- One member makes no pair: with `empty = "allowed"` a scope of one
member is covered with no unit. -/
theorem pairs_one_owes_nothing : Units.Pairs 1 = [] := by
  simp [Units.Pairs, Units.rows, Units.row]

/-- From two members on, pairs enumerate the listing. -/
theorem pairs_enumerates {n : Nat} (h : 2 ≤ n) :
    Calculus.Enumerates n ((Units.Pairs n).map fun p => [p.1, p.2]) where
  sound := by
    intro u hu i hi
    obtain ⟨⟨a, b⟩, hp, rfl⟩ := List.mem_map.mp hu
    have := (Units.pairs_mem n a b).mp hp
    simp only [List.mem_cons, List.not_mem_nil, or_false] at hi
    rcases hi with rfl | rfl <;> omega
  complete := by
    intro i hi
    by_cases h0 : i = 0
    · subst h0
      exact ⟨[0, 1], List.mem_map.mpr ⟨(0, 1), (Units.pairs_mem n 0 1).mpr ⟨by omega, by omega⟩,
        rfl⟩, by simp⟩
    · exact ⟨[0, i], List.mem_map.mpr ⟨(0, i), (Units.pairs_mem n 0 i).mpr ⟨by omega, hi⟩,
        rfl⟩, by simp⟩
  distinct := by
    apply List.Nodup.map
    · intro p q hpq
      simp only [List.cons.injEq, and_true] at hpq
      exact Prod.ext hpq.1 hpq.2
    · apply List.Pairwise.imp _ (Units.pairs_sorted n)
      intro p q hl he
      subst he
      rcases hl with h1 | ⟨_, h2⟩ <;> omega

/-! ## A unit of one member -/

/-- A unit of one member is current exactly when the definition, the seed
and its own member are unchanged: no other member is an input. -/
theorem each_unit_current_iff (d s a : Bool) :
    units.unit_moved d s a true ⦃ r => r = none ↔ d = true ∧ s = true ∧ a = true ⦄ := by
  unfold units.unit_moved
  cases d <;> cases s <;> cases a <;> simp

end Writfold.Core.Each
