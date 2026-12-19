import Extracted.WritfoldCore.Guard
import Extracted.WritfoldCore.Guard.Types
import Extracted.WritfoldCore.Types

/-!
# Audit mode on stop rules (#508, docs/rfcs/2026-12-18-audit-stop-rules.md)

A stop rule can be tried before it decides. The stop site joins each
rule's judgement with `guard.stop_join`, and counts a block with
`guard.stop_spend`; an audit rule is judged as an enforcing one (the
caller's `here`), and these two functions take its mode: an audit rule
adds nothing to what the stop does, spends nothing of the turn's
`limit` or of the once-per-session nudge, and changes what no other rule
does. The same join serves the block decision and the nudge flag.
Judging a rule (`site.block_again`, `guard.nudge_with`) is unchanged
(`Writfold.Core.Site.block_again_spec`, `nudge_with_iff`).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.StopAudit

/-- What the join does, by mode. -/
def joinOf : guard.Mode → Bool → Bool → Bool
  | .Enforce, here, others => others || here
  | .Audit, _, others => others

theorem stop_join_spec (m : guard.Mode) (here others : Bool) :
    guard.stop_join m here others ⦃ r => r = joinOf m here others ⦄ := by
  unfold guard.stop_join
  cases m <;> cases here <;> cases others <;> simp [joinOf]

/-- An audit rule continues no turn and sets no flag: joined into a stop
that nothing else changed, it leaves it quiet. -/
theorem stop_audit_never_blocks (here : Bool) :
    guard.stop_join .Audit here false ⦃ r => r = false ⦄ :=
  WP.spec_mono (stop_join_spec .Audit here false) (fun r h => by simpa [joinOf] using h)

/-- The same join serves the nudge flag: an audit rule never nudges. -/
theorem stop_audit_never_nudges (here : Bool) :
    guard.stop_join .Audit here false ⦃ r => r = false ⦄ :=
  stop_audit_never_blocks here

/-- An audit rule among the rules changes no other rule's decision: the
stop does what it did without it, whatever the audit rule would do. -/
theorem stop_audit_changes_no_other_rule (here others : Bool) :
    guard.stop_join .Audit here others ⦃ r => r = others ⦄ :=
  WP.spec_mono (stop_join_spec .Audit here others) (fun r h => by simpa [joinOf] using h)

/-- An enforcing rule adds its own decision, as the stop always did. -/
theorem stop_enforce_unchanged (here others : Bool) :
    guard.stop_join .Enforce here others ⦃ r => r = (others || here) ⦄ :=
  WP.spec_mono (stop_join_spec .Enforce here others) (fun r h => by simpa [joinOf] using h)

/-- What a rule spends of the turn's blocks. -/
def spendOf : guard.Mode → Bool → Nat → Nat → Nat
  | .Enforce, here, blocked, max => if here ∧ blocked < max then blocked + 1 else blocked
  | .Audit, _, blocked, _ => blocked

theorem stop_spend_spec (m : guard.Mode) (here : Bool) (blocked : Usize) :
    guard.stop_spend m here blocked ⦃ r =>
      r.val = spendOf m here blocked.val Usize.max ⦄ := by
  unfold guard.stop_spend
  cases m
  · cases here
    · simp [spendOf]
    · by_cases h : blocked.val < Usize.max
      · have h2 : blocked < core.num.Usize.MAX := by
          first
            | scalar_tac
            | (simp [core.num.Usize.MAX]; scalar_tac)
            | (simp [core.num.Usize.MAX, UScalar.lt_equiv]; omega)
        simp only [h2, if_true]
        step as ⟨ r, hr ⟩
        simp [spendOf, h]
        scalar_tac
      · simp [spendOf, h]
  · simp [spendOf]

/-- An audit rule spends none of the turn's blocks: it cannot use up an
enforcing rule's `limit`. -/
theorem stop_audit_spends_nothing (here : Bool) (blocked : Usize) :
    guard.stop_spend .Audit here blocked ⦃ r => r.val = blocked.val ⦄ :=
  WP.spec_mono (stop_spend_spec .Audit here blocked) (fun r h => by simpa [spendOf] using h)

end Writfold.Core.StopAudit
