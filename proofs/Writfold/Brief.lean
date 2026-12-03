import Extracted.WritfoldCore.Brief
import Extracted.WritfoldCore.Types

/-!
# The open runs a brief lists (#339, law U)

Theorems over the Aeneas translation of `writfold_core::brief`: besides the
run whose checkpoint heads it, a brief lists the open runs in scope, newest
first, up to a limit, and counts the rest in a note.

- `listed_spec`: `listed` is `min open limit`.
- `left_spec`: `left` is `open - min open limit`.
- `listed_bounded`: never more than the limit, nor than there are.
- `accounted`: the listed and the left out add up to every open run: none
  is dropped without being counted.
- `left_zero_iff`: nothing is left out exactly when every open run fits.
- `listed_newest`: over the caller's list of open runs, newest first, the
  listed runs are its first `listed`, the left-out ones are the rest (so
  none of them is newer than a listed one) and `left` counts them.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Brief

theorem listed_spec (o l : Usize) :
    brief.listed o l ⦃ k => k.val = min o.val l.val ⦄ := by
  unfold brief.listed
  split
  · rename_i h
    have h' : o.val ≤ l.val := by scalar_tac
    simp only [WP.spec_ok]
    omega
  · rename_i h
    have h' : ¬ o.val ≤ l.val := by scalar_tac
    simp only [WP.spec_ok]
    omega

theorem left_spec (o l : Usize) :
    brief.left o l ⦃ n => n.val = o.val - min o.val l.val ⦄ := by
  unfold brief.left
  step with listed_spec as ⟨ k, hk ⟩
  step as ⟨ n, hn ⟩
  rw [hn, hk]

theorem listed_bounded (o l : Usize) :
    brief.listed o l ⦃ k => k.val ≤ l.val ∧ k.val ≤ o.val ⦄ := by
  apply WP.spec_mono (listed_spec o l)
  intro k hk
  omega

theorem accounted (o l : Usize) :
    brief.left o l ⦃ n => min o.val l.val + n.val = o.val ⦄ := by
  apply WP.spec_mono (left_spec o l)
  intro n hn
  omega

theorem left_zero_iff (o l : Usize) :
    brief.left o l ⦃ n => n.val = 0 ↔ o.val ≤ l.val ⦄ := by
  apply WP.spec_mono (left_spec o l)
  intro n hn
  omega

theorem listed_newest {α : Type} (runs : List α) (o l : Usize) (h : runs.length = o.val) :
    brief.left o l ⦃ n =>
      runs.take (min o.val l.val) ++ runs.drop (min o.val l.val) = runs ∧
      (runs.take (min o.val l.val)).length ≤ l.val ∧
      (runs.drop (min o.val l.val)).length = n.val ⦄ := by
  apply WP.spec_mono (left_spec o l)
  intro n hn
  refine ⟨List.take_append_drop _ _, ?_, ?_⟩
  · simp only [List.length_take]; omega
  · simp only [List.length_drop]; omega

end Writfold.Core.Brief
