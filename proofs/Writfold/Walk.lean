import Extracted.WritfoldCore.Diag
import Extracted.WritfoldCore.Find
import Extracted.WritfoldCore.Walk

/-!
# Small claims: a complete walk, a blocking lint, a `find` row

Theorems over the Aeneas translation of `writfold_core::walk::complete`,
`writfold_core::diag::blocks` and `writfold_core::find::admit`.

- `complete_iff`: `coverage=complete` is claimed exactly when nothing is
  left on the frontier and no reason skipped an edge. The traversal that
  counts them is compared with a reference search, not proved.
- `blocks_iff`: a lint blocks exactly on an error, or on a warning under
  `--deny-warnings`.
- `admit_iff`: `find` shows a hit exactly when fewer than the limit are
  shown, its record is not shown yet and it passes the filter; since every
  tier's hits go through it in tier order, each record is shown once,
  under the first tier that found it.
- `full_spec`, `full_admits_nothing`, `not_full_admits`: `find` stops running
  tiers once the rows are full, exactly when no later hit could be shown;
  before that, any hit not yet shown that passes the filter is shown. So
  skipping the later tiers changes no row.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Walk

theorem complete_iff (frontier skipped : Usize) :
    walk.complete frontier skipped ⦃ b => b = true ↔ frontier.val = 0 ∧ skipped.val = 0 ⦄ := by
  unfold walk.complete
  split
  · rename_i h; simp only [WP.spec_ok, decide_eq_true_eq]
    constructor
    · intro e; exact ⟨by simp [h], by simp [e]⟩
    · rintro ⟨_, e⟩; exact UScalar.eq_of_val_eq (by simpa using e)
  · rename_i h; simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_and]
    intro e; exact absurd (UScalar.eq_of_val_eq (by simpa using e)) h

/-- Under a work limit (#60): `coverage=complete` exactly when the limit did
not stop the walk and nothing is left on the frontier or skipped. -/
theorem complete_within_iff (frontier skipped : Usize) (truncated : Bool) :
    walk.complete_within frontier skipped truncated ⦃ b => b = true ↔
      truncated = false ∧ frontier.val = 0 ∧ skipped.val = 0 ⦄ := by
  unfold walk.complete_within
  cases truncated
  · simp only [Bool.false_eq_true, ite_false, true_and]
    exact complete_iff frontier skipped
  · simp

/-- Hitting the work limit never certifies completeness. -/
theorem truncated_never_complete (frontier skipped : Usize) :
    walk.complete_within frontier skipped true ⦃ b => b = false ⦄ := by
  unfold walk.complete_within; simp

theorem blocks_iff (errors warnings : Usize) (deny : Bool) :
    diag.blocks errors warnings deny ⦃ b => b = true ↔
      errors.val > 0 ∨ (deny = true ∧ warnings.val > 0) ⦄ := by
  unfold diag.blocks
  split
  · simp only [WP.spec_ok, true_iff]; left; scalar_tac
  · cases deny <;> simp <;> scalar_tac

theorem admit_iff (shown limit : Usize) (seen passes : Bool) :
    find.admit shown limit seen passes ⦃ b => b = true ↔
      shown.val < limit.val ∧ seen = false ∧ passes = true ⦄ := by
  unfold find.admit
  split
  · cases seen <;> simp <;> scalar_tac
  · simp; scalar_tac

theorem full_spec (shown limit : Usize) :
    find.full shown limit ⦃ b => b = true ↔ shown.val ≥ limit.val ⦄ := by
  unfold find.full
  simp

/-- Full rows admit no further hit, whatever it is. -/
theorem full_admits_nothing (shown limit : Usize) (seen passes : Bool) :
    (do let f ← find.full shown limit; let a ← find.admit shown limit seen passes; ok (f, a))
      ⦃ r => r.1 = true → r.2 = false ⦄ := by
  unfold find.full find.admit
  cases seen <;> cases passes <;> split <;> simp
  all_goals scalar_tac

/-- Rows not yet full admit any hit not yet shown that passes the filter. -/
theorem not_full_admits (shown limit : Usize) :
    (do let f ← find.full shown limit; let a ← find.admit shown limit false true; ok (f, a))
      ⦃ r => r.1 = false → r.2 = true ⦄ := by
  unfold find.full find.admit
  split
  · simp
  · simp; scalar_tac

/-! ## A path of edges (#310) -/

/-- `has_edge`: one pass, nothing before `i` was the edge. -/
theorem has_edge_loop_spec (es : Slice (Usize × Usize)) (a b i : Usize)
    (hi : i.val ≤ es.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < es.val.length), es.val[j] ≠ (a, b)) :
    walk.has_edge_loop es a b i ⦃ r => r = true ↔ (a, b) ∈ es.val ⦄ := by
  unfold walk.has_edge_loop
  apply loop.spec_decr_nat (fun i : Usize => es.val.length - i.val)
    (fun i : Usize => i.val ≤ es.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < es.val.length), es.val[j] ≠ (a, b))
  · intro i ⟨hi, hprefix⟩
    unfold walk.has_edge_loop.body
    dsimp only
    split
    · rename_i hlt
      have hlt' : i.val < es.val.length := by scalar_tac
      step as ⟨ e1, e2, he ⟩
      split
      · rename_i h1
        split
        · rename_i h2
          simp only [WP.spec_ok, true_iff]
          have : (e1, e2) = (a, b) := by rw [h1, h2]
          rw [← this, he]
          exact List.getElem_mem _
        · rename_i h2
          step as ⟨ i', hi' ⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'
          by_cases hji : j < i.val
          · exact hprefix j hji hj'
          · have : j = i.val := by scalar_tac
            subst this
            intro hxw
            exact h2 (by simpa using congrArg Prod.snd (he.trans hxw))
      · rename_i h1
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this
          intro hxw
          exact h1 (by simpa using congrArg Prod.fst (he.trans hxw))
    · rename_i hge
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
      intro he
      obtain ⟨j, hj, hjw⟩ := List.getElem_of_mem he
      exact hprefix j (by scalar_tac) hj hjw
  · exact ⟨hi, hprefix⟩

theorem has_edge_spec (es : Slice (Usize × Usize)) (a b : Usize) :
    walk.has_edge es a b ⦃ r => r = true ↔ (a, b) ∈ es.val ⦄ := by
  unfold walk.has_edge
  exact has_edge_loop_spec es a b 0#usize (by simp) (by intro j hj; simp at hj)

/-- The table of `chain`: the node at, the nodes still to go, and where the
path must end. -/
def chainOf (es : List (Usize × Usize)) : Usize → List Usize → Usize → Bool
  | a, [], b => decide (a = b)
  | a, p :: ps, b => decide ((a, p) ∈ es) && chainOf es p ps b

theorem chain_loop_spec (es : Slice (Usize × Usize)) (path : Slice Usize) (t a i : Usize)
    (hi : i.val ≤ path.val.length) :
    walk.chain_loop es path t a i ⦃ r =>
      r = chainOf es.val a (path.val.drop i.val) t ⦄ := by
  unfold walk.chain_loop
  apply loop.spec_decr_nat (fun x : Usize × Usize => path.val.length - x.2.val)
    (fun x : Usize × Usize => x.2.val ≤ path.val.length ∧
      chainOf es.val x.1 (path.val.drop x.2.val) t = chainOf es.val a (path.val.drop i.val) t)
  · rintro ⟨a1, j⟩ ⟨hj, hinv⟩
    dsimp only at hj hinv ⊢
    unfold walk.chain_loop.body
    dsimp only
    split
    · rename_i hlt
      have hlt' : j.val < path.val.length := by scalar_tac
      step as ⟨ next, hnext ⟩
      step with has_edge_spec as ⟨ b, hb ⟩
      have hdrop : path.val.drop j.val = next :: path.val.drop (j.val + 1) := by
        rw [List.drop_eq_getElem_cons hlt', ← hnext]
      split
      · rename_i hbt
        step as ⟨ j', hj' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [← hinv, hdrop, chainOf]
        have : decide ((a1, next) ∈ es.val) = true := by simpa using hb.mp hbt
        simp [this, hj']
      · rename_i hbf
        simp only [WP.spec_ok]
        rw [← hinv, hdrop, chainOf]
        have : decide ((a1, next) ∈ es.val) = false := by
          simp only [decide_eq_false_iff_not]
          intro hm
          exact hbf (hb.mpr hm)
        simp [this]
    · rename_i hge
      have hge' : path.val.length ≤ j.val := by scalar_tac
      rw [← hinv, List.drop_eq_nil_of_le hge', chainOf]
      simp
  · exact ⟨hi, rfl⟩

theorem chain_spec (es : Slice (Usize × Usize)) (from' : Usize) (path : Slice Usize) (t : Usize) :
    walk.chain es from' path t ⦃ r => r = chainOf es.val from' path.val t ⦄ := by
  unfold walk.chain
  have := chain_loop_spec es path t from' 0#usize (by simp)
  simpa using this

end Writfold.Core.Walk
