import Calculus.Budget
import Extracted.WritfoldCore.Native.Budget

/-!
# Budgets for children (#525)

`native::budget::{child, spend, refund}` reserve a child's fuel out of its
parent's, spend one request at a time and return the unspent fuel once. Each
is linked to `Calculus.Budget` for every budget and every limit, and none
fails. Parsing a `fuel` from a spawn call and the engine's use of the
verdicts are tested, not proved.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def budgetOf (b : native.budget.Budget) : Calculus.Budget.B :=
  ⟨b.fuel.val, b.granted.val, b.reserved.val, b.depth.val, b.live.val, b.open⟩

def verdictOf : native.budget.Verdict → Calculus.Budget.Verdict
  | .Granted => .granted
  | .NoDepth => .noDepth
  | .Full => .full
  | .Overflow => .overflow
  | .NoRequests => .noRequests

theorem budget_none_spec : native.budget.none ⦃ b => budgetOf b = Calculus.Budget.root 0 0 ⦄ := by
  unfold native.budget.none native.budget.root
  simp [WP.spec_ok, budgetOf, Calculus.Budget.root]

theorem budget_share_spec (fuel together : U64) (named : Bool) :
    native.budget.share fuel together named ⦃ r =>
      r.val = Calculus.Budget.share fuel.val together.val named ⦄ := by
  unfold native.budget.share
  have hrm : U64.rMax = 18446744073709551615 := by
    first | rfl | decide | simp [U64.rMax]
  apply WP.spec_bind (Pₘ := fun s : U64 => s.val = fuel.val - 1)
  · split
    · have h0 : fuel.val = 0 := by scalar_tac
      simp [WP.spec_ok, h0]
    · have h0 : fuel.val ≠ 0 := by scalar_tac
      step as ⟨i, hi⟩
      scalar_tac
  intro spare hv
  by_cases n : named = true
  · simp only [n, ite_true]
    apply WP.spec_bind (Pₘ := fun s : U64 => s.val = max together.val 1)
    · split
      · have z0 : together.val = 0 := by scalar_tac
        simp [WP.spec_ok, z0]
      · have z0 : together.val ≠ 0 := by scalar_tac
        simp only [WP.spec_ok]
        omega
    intro sharers hsh
    have pos : sharers.val ≠ 0 := by omega
    step as ⟨i, hi⟩
    simp [Calculus.Budget.share, ← hsh, hi, hv]
  · simp only [n, Bool.false_eq_true, ite_false]
    by_cases top : together = core.num.U64.MAX
    · have t : together.val = 18446744073709551615 := by
        rw [top]; simp [core.num.U64.MAX, U64.rMax]
      have small : fuel.val - 1 < together.val + 1 := by scalar_tac
      simp only [top, ite_true, WP.spec_ok]
      rw [← top]
      simp [Calculus.Budget.share, Nat.div_eq_of_lt small]
    · have t : together.val < 18446744073709551615 := by
        have : together.val ≠ core.num.U64.MAX.val := fun h => top (by scalar_tac)
        simp [core.num.U64.MAX, U64.rMax] at this
        scalar_tac
      simp only [top, ite_false]
      step as ⟨i, hi⟩
      step as ⟨q, hq⟩
      simp [Calculus.Budget.share, hq, hi, hv]

theorem budget_child_spec (p : native.budget.Budget) (asked cap : U64) (maxLive : U8) :
    native.budget.child p asked cap maxLive ⦃ r =>
      (budgetOf r.1, budgetOf r.2.1, verdictOf r.2.2) =
        Calculus.Budget.child (budgetOf p) asked.val cap.val maxLive.val ⦄ := by
  unfold native.budget.child
  have bd : (budgetOf p).depth = p.depth.val := rfl
  have bl : (budgetOf p).live = p.live.val := rfl
  have br : (budgetOf p).reserved = p.reserved.val := rfl
  have bf : (budgetOf p).fuel = p.fuel.val := rfl
  by_cases c1 : p.depth = 0#u8
  · have d1 : p.depth.val = 0 := by scalar_tac
    simp only [c1, ite_true]
    step with budget_none_spec as ⟨b, hb⟩
    simp [Calculus.Budget.child, verdictOf, hb, budgetOf, d1]
    exact hb
  · have d1 : p.depth.val ≠ 0 := by scalar_tac
    simp only [c1, ite_false]
    by_cases c2 : p.live >= maxLive
    · have l1 : maxLive.val ≤ p.live.val := by scalar_tac
      simp only [c2, ite_true]
      step with budget_none_spec as ⟨b, hb⟩
      simp [Calculus.Budget.child, verdictOf, bd, bl, d1, l1, hb]
      try exact hb
    · have l1 : ¬maxLive.val ≤ p.live.val := by scalar_tac
      simp only [c2, ite_false]
      have hrm : U64.rMax = 18446744073709551615 := by
        first | rfl | decide | simp [U64.rMax]
      apply WP.spec_bind (Pₘ := fun s : U64 => s.val = p.fuel.val - 1)
      · split
        · have h0 : p.fuel.val = 0 := by scalar_tac
          simp [WP.spec_ok, h0]
        · have h0 : p.fuel.val ≠ 0 := by scalar_tac
          step as ⟨i, hi⟩
          scalar_tac
      intro spare hv
      apply WP.spec_bind (Pₘ := fun a : U64 => a.val = min cap.val spare.val)
      · split <;> simp only [WP.spec_ok] <;> scalar_tac
      intro al hav
      apply WP.spec_bind (Pₘ := fun a : U64 => a.val = min asked.val al.val)
      · split <;> simp only [WP.spec_ok] <;> scalar_tac
      intro g hg'
      have hg : g.val = min asked.val (min cap.val (p.fuel.val - 1)) := by rw [hg', hav, hv]
      by_cases z : g = 0#u64
      · have z0 : min asked.val (min cap.val (p.fuel.val - 1)) = 0 := by rw [← hg]; scalar_tac
        simp only [z, ite_true]
        step with budget_none_spec as ⟨b, hb⟩
        simp [Calculus.Budget.child, verdictOf, bd, bl, bf, d1, l1, z0, hb]
        try exact hb
      · have z0 : ¬min asked.val (min cap.val (p.fuel.val - 1)) = 0 := by
          rw [← hg]; intro h; exact z (by scalar_tac)
        simp only [z, ite_false]
        step as ⟨i, hi⟩
        split
        · rename_i c3
          step with budget_none_spec as ⟨b, hb⟩
          have o1 : Calculus.Budget.fuelLimit ≤
              p.reserved.val + min asked.val (min cap.val (p.fuel.val - 1)) := by
            simp [Calculus.Budget.fuelLimit]; scalar_tac
          simp [Calculus.Budget.child, verdictOf, bd, bl, br, bf, d1, l1, z0, o1, hb]
          try exact hb
        · rename_i c3
          have o1 : ¬Calculus.Budget.fuelLimit ≤
              p.reserved.val + min asked.val (min cap.val (p.fuel.val - 1)) := by
            simp [Calculus.Budget.fuelLimit]; scalar_tac
          have gle : g.val ≤ p.fuel.val := by rw [hg]; omega
          step as ⟨i1, hi1⟩
          step as ⟨i2, hi2⟩
          step as ⟨i3, hi3⟩
          step as ⟨i4, hi4⟩
          simp [Calculus.Budget.child, verdictOf, budgetOf, d1, l1, z0, o1, hi1, hi2, hi3, hi4, hg]

theorem budget_spend_spec (b : native.budget.Budget) :
    native.budget.spend b ⦃ r =>
      (budgetOf r.1, r.2) = Calculus.Budget.spend (budgetOf b) ⦄ := by
  unfold native.budget.spend
  by_cases c : b.fuel = 0#u64
  · have h0 : b.fuel.val = 0 := by scalar_tac
    simp [c, WP.spec_ok, Calculus.Budget.spend, budgetOf, h0]
  · have h0 : b.fuel.val ≠ 0 := by scalar_tac
    simp only [c, ite_false]
    step as ⟨i, hi⟩
    simp [Calculus.Budget.spend, budgetOf, h0, hi]

theorem budget_refund_spec (p k : native.budget.Budget) :
    native.budget.refund p k ⦃ r =>
      (budgetOf r.1, budgetOf r.2.1, r.2.2) = Calculus.Budget.refund (budgetOf p) (budgetOf k) ⦄ := by
  unfold native.budget.refund
  have rej (h : (budgetOf k).open_ = false ∨ (budgetOf p).live = 0 ∨
      (budgetOf p).reserved < (budgetOf k).granted ∨ (budgetOf k).granted < (budgetOf k).fuel ∨
      Calculus.Budget.fuelLimit ≤ (budgetOf p).fuel + (budgetOf k).fuel) :
      Calculus.Budget.refund (budgetOf p) (budgetOf k) = (budgetOf p, budgetOf k, false) := by
    simp [Calculus.Budget.refund, h]
  by_cases c0 : k.open = true
  · simp only [c0, ite_true]
    by_cases c1 : p.live = 0#u8
    · simp only [c1, ite_true, WP.spec_ok]
      rw [rej (by simp [budgetOf]; right; left; scalar_tac)]
    · simp only [c1, ite_false]
      by_cases c2 : k.granted > p.reserved
      · simp only [c2, ite_true, WP.spec_ok]
        rw [rej (by simp [budgetOf]; right; right; left; scalar_tac)]
      · simp only [c2, ite_false]
        by_cases c3 : k.fuel > k.granted
        · simp only [c3, ite_true, WP.spec_ok]
          rw [rej (by simp [budgetOf]; right; right; right; left; scalar_tac)]
        · simp only [c3, ite_false]
          have hrm : U64.rMax = 18446744073709551615 := by
            first | rfl | decide | simp [U64.rMax]
          step as ⟨i, hi⟩
          split
          · rename_i c4
            simp only [WP.spec_ok]
            rw [rej (by
              simp only [budgetOf]
              right; right; right; right
              simp [Calculus.Budget.fuelLimit]; scalar_tac)]
          · rename_i c4
            step as ⟨i1, hi1⟩
            step as ⟨i2, hi2⟩
            step as ⟨i3, hi3⟩
            have h1 : ¬p.live.val = 0 := by scalar_tac
            have h2 : ¬p.reserved.val < k.granted.val := by scalar_tac
            have h3 : ¬k.granted.val < k.fuel.val := by scalar_tac
            have h4 : ¬Calculus.Budget.fuelLimit ≤ p.fuel.val + k.fuel.val := by
              simp [Calculus.Budget.fuelLimit]; scalar_tac
            simp [Calculus.Budget.refund, budgetOf, c0, h1, h2, h3, h4, hi1, hi2, hi3]
  · have c0' : k.open = false := by simpa using c0
    simp only [c0', Bool.false_eq_true, ite_false, WP.spec_ok]
    rw [rej (Or.inl (by simp [budgetOf, c0']))]

theorem budget_grant_spec (b : native.budget.Budget) (add : U64) :
    native.budget.grant b add ⦃ r =>
      (budgetOf r.1, r.2) = Calculus.Budget.grant (budgetOf b) add.val ⦄ := by
  unfold native.budget.grant
  have hrm : U64.rMax = 18446744073709551615 := by
    first | rfl | decide | simp [U64.rMax]
  step as ⟨i, hi⟩
  split
  · rename_i c1
    have h1 : Calculus.Budget.fuelLimit ≤ b.fuel.val + add.val := by
      simp [Calculus.Budget.fuelLimit]; scalar_tac
    simp [WP.spec_ok, Calculus.Budget.grant, budgetOf, h1]
  · rename_i c1
    step as ⟨i1, hi1⟩
    split
    · rename_i c2
      have h2 : Calculus.Budget.fuelLimit ≤ b.granted.val + add.val := by
        simp [Calculus.Budget.fuelLimit]; scalar_tac
      simp [WP.spec_ok, Calculus.Budget.grant, budgetOf, h2]
    · rename_i c2
      have h1 : ¬ Calculus.Budget.fuelLimit ≤ b.fuel.val + add.val := by
        simp [Calculus.Budget.fuelLimit]; scalar_tac
      have h2 : ¬ Calculus.Budget.fuelLimit ≤ b.granted.val + add.val := by
        simp [Calculus.Budget.fuelLimit]; scalar_tac
      step as ⟨i2, hi2⟩
      step as ⟨i3, hi3⟩
      simp [WP.spec_ok, Calculus.Budget.grant, budgetOf, h1, h2, hi2, hi3]

theorem budget_hand_over_spec (f t k : native.budget.Budget) (maxLive : U8) :
    native.budget.hand_over f t k maxLive ⦃ r =>
      (budgetOf r.1, budgetOf r.2.1, r.2.2) =
        Calculus.Budget.handOver (budgetOf f) (budgetOf t) (budgetOf k) maxLive.val ⦄ := by
  unfold native.budget.hand_over
  have rej (h : (budgetOf k).open_ = false ∨ (budgetOf f).open_ = false ∨ (budgetOf f).live = 0 ∨
      maxLive.val ≤ (budgetOf t).live ∨ (budgetOf f).reserved < (budgetOf k).granted ∨
      (budgetOf f).granted < (budgetOf k).granted ∨
      (budgetOf f).granted - (budgetOf k).granted < (budgetOf f).fuel) :
      Calculus.Budget.handOver (budgetOf f) (budgetOf t) (budgetOf k) maxLive.val =
        (budgetOf f, budgetOf t, false) := by
    simp [Calculus.Budget.handOver, h]
  by_cases c0 : k.open = true
  · simp only [c0, ite_true]
    by_cases c1 : f.open = true
    · simp only [c1, ite_true]
      by_cases c2 : f.live = 0#u8
      · simp only [c2, ite_true, WP.spec_ok]
        rw [rej (by simp [budgetOf]; right; right; left; scalar_tac)]
      · simp only [c2, ite_false]
        by_cases c3 : t.live >= maxLive
        · simp only [c3, ite_true, WP.spec_ok]
          rw [rej (by simp [budgetOf]; right; right; right; left; scalar_tac)]
        · simp only [c3, ite_false]
          by_cases c4 : k.granted > f.reserved
          · simp only [c4, ite_true, WP.spec_ok]
            rw [rej (by simp [budgetOf]; right; right; right; right; left; scalar_tac)]
          · simp only [c4, ite_false]
            by_cases c5 : k.granted > f.granted
            · simp only [c5, ite_true, WP.spec_ok]
              rw [rej (by simp [budgetOf]; right; right; right; right; right; left; scalar_tac)]
            · simp only [c5, ite_false]
              step as ⟨i, hi⟩
              by_cases c6 : f.fuel > i
              · simp only [c6, ite_true, WP.spec_ok]
                rw [rej (by simp [budgetOf]; right; right; right; right; right; right; scalar_tac)]
              · simp only [c6, ite_false]
                step as ⟨i1, hi1⟩
                step as ⟨i2, hi2⟩
                step as ⟨i3, hi3⟩
                have h2 : ¬ f.live.val = 0 := by scalar_tac
                have h3 : ¬ maxLive.val ≤ t.live.val := by scalar_tac
                have h4 : ¬ f.reserved.val < k.granted.val := by scalar_tac
                have h5 : ¬ f.granted.val < k.granted.val := by scalar_tac
                have h6 : ¬ f.granted.val - k.granted.val < f.fuel.val := by scalar_tac
                simp [Calculus.Budget.handOver, budgetOf, c0, c1, h2, h3, h4, h5, h6,
                  hi, hi1, hi2, hi3]
    · have c1' : f.open = false := by simpa using c1
      simp only [c1', Bool.false_eq_true, ite_false, WP.spec_ok]
      rw [rej (Or.inr (Or.inl (by simp [budgetOf, c1'])))]
  · have c0' : k.open = false := by simpa using c0
    simp only [c0', Bool.false_eq_true, ite_false, WP.spec_ok]
    rw [rej (Or.inl (by simp [budgetOf, c0']))]

end Writfold.Core.Conform
