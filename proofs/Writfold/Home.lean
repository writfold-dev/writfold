import Extracted.WritfoldCore.Home
import Extracted.WritfoldCore.Home.Types

/-!
# The home a brief is for (#328)

Theorems over the Aeneas translation of `writfold_core::home::home`: which
project `brief` and session start call home when none is named.

- `home_spec`: the rule, row by row: the project directory the working
  directory is in; else the one project of the assets whose locator is the
  enclosing repository; two or more such projects are ambiguous; else the
  KB itself when the working directory is inside it; else none.
- `directory_wins`: a project directory decides alone.
- `kb_only_without_candidates`: the KB stands in only when the working
  directory is inside it and neither a project directory nor an asset names
  a project.
- `ambiguous_never_kb`: two asset projects are never resolved by falling
  back to the KB.
- `outside_unchanged`: outside the KB the rule is the earlier one (a
  directory, else exactly one asset project, else none).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Home

/-- The rule, as a table. -/
def Rule (directory : Bool) (assets : Nat) (inside : Bool) : home.Home :=
  if directory = true then .Directory
  else if assets = 1 then .Asset
  else if 1 < assets then .Ambiguous
  else if inside = true then .Kb
  else .Nothing

/-- The rule before #328: no home for a working directory inside the KB but
in no project directory. -/
def Earlier (directory : Bool) (assets : Nat) : home.Home :=
  if directory = true then .Directory
  else if assets = 1 then .Asset
  else if 1 < assets then .Ambiguous
  else .Nothing

theorem home_spec (d : Bool) (n : Usize) (k : Bool) :
    home.home d n k ⦃ h => h = Rule d n.val k ⦄ := by
  unfold home.home Rule
  cases d
  · simp only [Bool.false_eq_true, ite_false]
    split
    · rename_i h1; simp [UScalar.val_eq_of_eq h1]
    · rename_i h1
      have h1' : n.val ≠ 1 := fun e => h1 (UScalar.eq_of_val_eq (by simpa using e))
      split
      · rename_i h2
        have h2' : 1 < n.val := by scalar_tac
        simp only [h2', ite_true]; simp
      · rename_i h2
        have h2' : ¬ 1 < n.val := by scalar_tac
        cases k <;> simp only [h2', ite_false] <;> simp
  · simp

theorem directory_wins (n : Usize) (k : Bool) :
    home.home true n k ⦃ h => h = .Directory ⦄ := by
  unfold home.home
  simp

theorem kb_only_without_candidates (d : Bool) (n : Usize) (k : Bool) :
    home.home d n k ⦃ h => h = .Kb → d = false ∧ n.val = 0 ∧ k = true ⦄ := by
  apply WP.spec_mono (home_spec d n k)
  intro h hh hk
  subst hh
  unfold Rule at hk
  cases d <;> cases k <;> simp at hk
  · split at hk <;> (try split at hk) <;> simp_all
  · refine ⟨rfl, ?_, rfl⟩
    split at hk
    · cases hk
    · split at hk
      · cases hk
      · omega

theorem ambiguous_never_kb (n : Usize) (k : Bool) (two : 1 < n.val) :
    home.home false n k ⦃ h => h = .Ambiguous ⦄ := by
  apply WP.spec_mono (home_spec false n k)
  intro h hh
  subst hh
  have h1 : n.val ≠ 1 := by omega
  simp [Rule, h1, two]

theorem outside_unchanged (d : Bool) (n : Usize) :
    home.home d n false ⦃ h => h = Earlier d n.val ⦄ := by
  apply WP.spec_mono (home_spec d n false)
  intro h hh
  subst hh
  unfold Rule Earlier
  cases d <;> simp

end Writfold.Core.Home
