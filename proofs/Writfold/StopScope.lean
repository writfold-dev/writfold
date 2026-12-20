import Extracted.WritfoldCore.Guard.Stopscope
import Writfold.Account
import Writfold.Conform.Links
import Calculus.StopScope

/-!
# A stop rule scoped by what was done (#764)

Theorems over the Aeneas translation of
`writfold_core::guard::stopscope` (`docs/rfcs/2026-12-19-stop-scope.md`):
`stop_scope` is `Calculus.search` over the ledger's lines, and
`in_stop_scope` is `Calculus.Site.applies`.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.StopScope

def whoseOf : guard.stopscope.Whose → Calculus.StopScope.Whose
  | .Within => .within
  | .Outside => .outside
  | .Untold => .untold

def scopedOf : guard.stopscope.Scoped → Calculus.StopScope.Scoped
  | .Takes => .takes
  | .Apart => .apart
  | .Doubt => .doubt

def lineOf (l : guard.stopscope.Whose × guard.stopscope.Scoped) :
    Calculus.StopScope.Whose × Calculus.StopScope.Scoped := (whoseOf l.1, scopedOf l.2)

theorem is_doubt_spec (w : guard.stopscope.Whose) (s : guard.stopscope.Scoped) :
    guard.stopscope.is_doubt w s ⦃ r =>
      r = Calculus.StopScope.isDoubt (whoseOf w) (scopedOf s) ⦄ := by
  unfold guard.stopscope.is_doubt
  cases w <;> cases s <;> simp [WP.spec_ok, Calculus.StopScope.isDoubt, whoseOf, scopedOf]

theorem stop_scope_loop_spec (lines : Slice (guard.stopscope.Whose × guard.stopscope.Scoped))
    (found doubt : Bool) (i : Usize) (hi : i.val ≤ lines.val.length)
    (hf : found = Calculus.StopScope.found ((lines.val.take i.val).map lineOf))
    (hd : doubt = Calculus.StopScope.anyDoubt ((lines.val.take i.val).map lineOf)) :
    guard.stopscope.stop_scope_loop lines found doubt i ⦃ r =>
      r.1 = Calculus.StopScope.found (lines.val.map lineOf) ∧
        r.2 = Calculus.StopScope.anyDoubt (lines.val.map lineOf) ⦄ := by
  unfold guard.stopscope.stop_scope_loop
  apply loop.spec_decr_nat
    (fun p : Bool × Bool × Usize => lines.val.length - p.2.2.val)
    (fun p : Bool × Bool × Usize => p.2.2.val ≤ lines.val.length ∧
      p.1 = Calculus.StopScope.found ((lines.val.take p.2.2.val).map lineOf) ∧
      p.2.1 = Calculus.StopScope.anyDoubt ((lines.val.take p.2.2.val).map lineOf))
  · intro ⟨found, doubt, i⟩ ⟨hi, hf, hd⟩
    dsimp only at hi hf hd
    unfold guard.stopscope.stop_scope_loop.body
    dsimp only
    split
    · rename_i hlt
      have hil : i.val < lines.val.length := by scalar_tac
      step as ⟨ p, hp ⟩
      have htake : (lines.val.take (i.val + 1)).map lineOf =
          (lines.val.take i.val).map lineOf ++ [lineOf p] := by
        rw [List.take_succ, List.map_append]
        simp [List.getElem?_eq_getElem hil, hp]
      obtain ⟨w, s⟩ := p
      have hfs : Calculus.StopScope.found ((lines.val.take (i.val + 1)).map lineOf) =
          (found || (whoseOf w == .within && scopedOf s == .takes)) := by
        rw [htake, hf]; simp [Calculus.StopScope.found, lineOf]
      have hds : Calculus.StopScope.anyDoubt ((lines.val.take (i.val + 1)).map lineOf) =
          (doubt || Calculus.StopScope.isDoubt (whoseOf w) (scopedOf s)) := by
        rw [htake, hd]; simp [Calculus.StopScope.anyDoubt, lineOf]
      cases w <;> cases s <;>
        simp [guard.stopscope.is_doubt, Calculus.StopScope.isDoubt, whoseOf, scopedOf] at hfs hds ⊢ <;>
        step as ⟨ i2, hi2 ⟩ <;>
        (refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩ <;> simp [show i2.val = i.val + 1 by scalar_tac, hf, hd, hfs, hds])
    · rename_i hge
      have : i.val = lines.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [this, List.take_length] at hf hd
      exact ⟨hf, hd⟩
  · exact ⟨hi, hf, hd⟩

/-- The calculus's ledger reading: whole or not. -/
def wholeOf : guard.require.Ledger → Bool
  | .Whole => true
  | _ => false

/-- `stop_scope` is `search` over the lines, whole only when the ledger was
read whole and no line is a doubt. -/
theorem stop_scope_spec (ledger : guard.require.Ledger)
    (lines : Slice (guard.stopscope.Whose × guard.stopscope.Scoped)) :
    guard.stopscope.stop_scope ledger lines ⦃ r =>
      Writfold.Core.Conform.factTri r =
        Calculus.StopScope.scopeFact (wholeOf ledger) (lines.val.map lineOf) ⦄ := by
  unfold guard.stopscope.stop_scope
  apply WP.spec_bind (stop_scope_loop_spec lines false false 0#usize (by simp)
    (by simp [Calculus.StopScope.found]) (by simp [Calculus.StopScope.anyDoubt]))
  intro ⟨found, doubt⟩ ⟨hf, hd⟩
  dsimp only at hf hd
  cases ledger <;> simp <;>
    (apply WP.spec_mono (Writfold.Core.Conform.search_implements _ _)
     intro r hr
     rw [hr]
     simp [Calculus.StopScope.scopeFact, wholeOf, ← hf, ← hd])

/-- `in_stop_scope` is `Calculus.StopScope.inScope`. -/
theorem in_stop_scope_spec (keyed : Bool) (scope : guard.Fact) :
    guard.stopscope.in_stop_scope keyed scope ⦃ b =>
      b = Calculus.StopScope.inScope keyed (Writfold.Core.Conform.factTri scope) ⦄ := by
  unfold guard.stopscope.in_stop_scope
  cases keyed
  · simp [Calculus.StopScope.inScope]
    apply WP.spec_mono (Writfold.Core.Conform.applies_implements .Met .Unmet)
    intro b hb; rw [hb]; rfl
  · simp [Calculus.StopScope.inScope]
    apply WP.spec_mono (Writfold.Core.Conform.applies_implements scope .Unmet)
    intro b hb; rw [hb]; rfl

end Writfold.Core.StopScope
