import Extracted.WritfoldCore.Vocab
import Extracted.WritfoldCore.Types

/-!
# Law V as kernels (#275)

`placed_spec`, `all_spec`, `admits_spec`, `conforms_spec`: each kernel is
its table. From them: `free_only_when_undeclared` (a place reads free only
when no declaration speaks of it), `misfit_never_admitted`,
`untyped_never_admitted`, `empty_never_conforms`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

deriving instance DecidableEq for writfold_core.vocab.Fit

namespace Writfold.Core.Vocab

/-- The table of `placed`. -/
def placedOf : guard.Fact → guard.Fact → vocab.Fit
  | .Unmet, _ => .Free
  | .Unknown, _ => .Untyped
  | .Met, .Met => .Fits
  | .Met, .Unmet => .Misfit
  | .Met, .Unknown => .Untyped

theorem placed_spec (d l : guard.Fact) : vocab.placed d l ⦃ r => r = placedOf d l ⦄ := by
  unfold vocab.placed
  cases d <;> cases l <;> simp [placedOf]

/-- A place reads free only when no declaration speaks of it. -/
theorem free_only_when_undeclared (d l : guard.Fact) :
    vocab.placed d l ⦃ r => r = .Free → d = .Unmet ⦄ := by
  apply WP.spec_mono (placed_spec d l)
  intro r hr; subst hr
  cases d <;> cases l <;> simp [placedOf]

def rankN : vocab.Fit → Nat
  | .Free => 0
  | .Fits => 1
  | .Misfit => 3
  | .Untyped => 2

theorem rank_spec (f : vocab.Fit) : vocab.rank f ⦃ r => r.val = rankN f ⦄ := by
  unfold vocab.rank
  cases f <;> simp [rankN]

theorem rankN_inj {a b : vocab.Fit} (h : rankN a = rankN b) : a = b := by
  cases a <;> cases b <;> simp_all [rankN]

theorem absent_loop_spec (xs : Slice vocab.Fit) (w : vocab.Fit) (i : Usize)
    (hi : i.val ≤ xs.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < xs.val.length), xs.val[j] ≠ w) :
    vocab.absent_loop xs w i ⦃ b => b = true ↔ w ∉ xs.val ⦄ := by
  unfold vocab.absent_loop
  apply loop.spec_decr_nat (fun i : Usize => xs.val.length - i.val)
    (fun i : Usize => i.val ≤ xs.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < xs.val.length), xs.val[j] ≠ w)
  · intro i ⟨hi, hprefix⟩
    unfold vocab.absent_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ x, hx ⟩
      step with rank_spec as ⟨ a, ha ⟩
      step with rank_spec as ⟨ b, hb ⟩
      split
      · rename_i heq
        simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_not]
        have : x = w := rankN_inj (by rw [← ha, ← hb, heq])
        rw [← this, hx]; exact List.getElem_mem _
      · rename_i hne
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this
          rw [← hx]
          intro hxw
          apply hne
          apply UScalar.eq_of_val_eq
          rw [ha, hb, hxw]
    · rename_i hge
      simp only [WP.spec_ok, true_iff]
      intro he
      obtain ⟨j, hj, hjw⟩ := List.getElem_of_mem he
      exact hprefix j (by scalar_tac) hj hjw
  · exact ⟨hi, hprefix⟩

theorem absent_spec (xs : Slice vocab.Fit) (w : vocab.Fit) :
    vocab.absent xs w ⦃ b => b = true ↔ w ∉ xs.val ⦄ := by
  unfold vocab.absent
  exact absent_loop_spec xs w 0#usize (by simp) (by intro j hj; simp at hj)

/-- The table of `all`. -/
def allOf (ps : List vocab.Fit) : vocab.Fit :=
  if .Misfit ∈ ps then .Misfit
  else if .Untyped ∈ ps then .Untyped
  else if .Fits ∈ ps then .Fits
  else .Free

theorem all_spec (ps : Slice vocab.Fit) : vocab.all ps ⦃ r => r = allOf ps.val ⦄ := by
  unfold vocab.all
  step with absent_spec as ⟨ b, hb ⟩
  split
  · rename_i h1
    have hm : vocab.Fit.Misfit ∉ ps.val := hb.mp h1
    step with absent_spec as ⟨ b1, hb1 ⟩
    split
    · rename_i h2
      have hu : vocab.Fit.Untyped ∉ ps.val := hb1.mp h2
      step with absent_spec as ⟨ b2, hb2 ⟩
      split
      · rename_i h3
        simp [allOf, hm, hu, hb2.mp h3]
      · rename_i h3
        have hf : vocab.Fit.Fits ∈ ps.val := by
          by_contra hc; exact h3 (hb2.mpr hc)
        simp [allOf, hm, hu, hf]
    · rename_i h2
      have hu : vocab.Fit.Untyped ∈ ps.val := by
        by_contra hc; exact h2 (hb1.mpr hc)
      simp [allOf, hm, hu]
  · rename_i h1
    have hm : vocab.Fit.Misfit ∈ ps.val := by
      by_contra hc; exact h1 (hb.mpr hc)
    simp [allOf, hm]

/-- The table of `admits`. -/
def admitsOf : vocab.Fit → Bool
  | .Free => true
  | .Fits => true
  | _ => false

theorem admits_spec (f : vocab.Fit) : vocab.admits f ⦃ b => b = admitsOf f ⦄ := by
  unfold vocab.admits
  cases f <;> simp [admitsOf]

theorem misfit_never_admitted : vocab.admits .Misfit ⦃ b => b = false ⦄ := by
  unfold vocab.admits; simp

theorem untyped_never_admitted : vocab.admits .Untyped ⦃ b => b = false ⦄ := by
  unfold vocab.admits; simp

/-- The table of `conforms`. -/
def conformsOf (f m u : Nat) : guard.Fact :=
  if m > 0 then .Unmet else if u > 0 then .Unknown else if f = 0 then .Unknown else .Met

theorem conforms_spec (f m u : Usize) :
    vocab.conforms f m u ⦃ r => r = conformsOf f.val m.val u.val ⦄ := by
  unfold vocab.conforms conformsOf
  by_cases h1 : m.val > 0
  · have : m > 0#usize := by scalar_tac
    simp [this, h1]
  · have hm : ¬ m > 0#usize := by scalar_tac
    by_cases h2 : u.val > 0
    · have : u > 0#usize := by scalar_tac
      simp [hm, h1, this, h2]
    · have hu : ¬ u > 0#usize := by scalar_tac
      by_cases h3 : f.val = 0
      · have : f = 0#usize := by scalar_tac
        simp [hm, h1, hu, h2, this, h3]
      · have : f ≠ 0#usize := by intro hf; apply h3; rw [hf]; rfl
        simp [hm, h1, hu, h2, this, h3]

/-- Nothing judged never conforms. -/
theorem empty_never_conforms :
    vocab.conforms 0#usize 0#usize 0#usize ⦃ r => r ≠ .Met ⦄ := by
  unfold vocab.conforms; simp

end Writfold.Core.Vocab
