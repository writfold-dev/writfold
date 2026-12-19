import Calculus.AuditEnd
import Writfold.Guard
import Writfold.StopAudit
import Writfold.Conform.AdmissionGuard

/-!
# An audit rule states its end (#706)

`guard::mode_at` implements `Calculus.AuditEnd.modeAt` for every input, and
the audit theorems of `Writfold.Guard` and `Writfold.StopAudit` hold of the
mode it returns while the day is within the bound: `effect_audit_passes`,
`stop_audit_never_blocks`, `stop_audit_changes_no_other_rule` and
`stop_audit_spends_nothing` apply as they are. The day's parsing and the
site's clock are the caller's, tested.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def modeOf : guard.Mode → Calculus.AuditEnd.Mode
  | .Enforce => .enforce
  | .Audit => .audit

private def dayOf : Option U32 → Option Nat
  | some d => some d.val
  | none => none

/-- `mode_at` is `Calculus.AuditEnd.modeAt`. -/
theorem mode_at_implements (m : guard.Mode) (bound today : Option U32) :
    guard.mode_at m bound today ⦃ r =>
      modeOf r = Calculus.AuditEnd.modeAt (modeOf m) (dayOf bound) (dayOf today) ⦄ := by
  unfold guard.mode_at
  cases m
  · simp [WP.spec_ok, modeOf, Calculus.AuditEnd.modeAt]
  · rcases bound with _ | last <;> rcases today with _ | day
    · simp [WP.spec_ok, modeOf, Calculus.AuditEnd.modeAt, dayOf]
    · simp [WP.spec_ok, modeOf, Calculus.AuditEnd.modeAt, dayOf]
    · simp [WP.spec_ok, modeOf, Calculus.AuditEnd.modeAt, dayOf]
    · by_cases h : day.val ≤ last.val
      · have h' : day ≤ last := by scalar_tac
        simp [h, h', WP.spec_ok, modeOf, Calculus.AuditEnd.modeAt, dayOf]
      · have h' : ¬ day ≤ last := by scalar_tac
        simp [h, h', WP.spec_ok, modeOf, Calculus.AuditEnd.modeAt, dayOf]

/-- Through the day an audit rule's mode is `Audit`. -/
theorem mode_at_within (last day : U32) (h : day ≤ last) :
    guard.mode_at .Audit (some last) (some day) ⦃ r => r = .Audit ⦄ := by
  apply WP.spec_mono (mode_at_implements .Audit (some last) (some day))
  intro r hr
  have := Calculus.AuditEnd.audit_within_unchanged last.val day.val (by scalar_tac)
  simp only [dayOf, modeOf, this] at hr
  cases r <;> simp_all [modeOf]

/-- `effect_audit_passes` under a bound: through the day, the rule never
decides the call. -/
theorem effect_within_bound_passes (last day : U32) (h : day ≤ last) (d : guard.Decision) :
    (do let m ← guard.mode_at .Audit (some last) (some day); guard.effect m d) ⦃ r => r = .Pass ⦄ := by
  step with mode_at_within last day h as ⟨ m, hm ⟩
  subst hm
  exact Core.Guard.effect_audit_passes d

/-- `stop_audit_changes_no_other_rule` under a bound: through the day, an
audit rule adds nothing to what the stop does. -/
theorem stop_join_within_bound (last day : U32) (h : day ≤ last) (here others : Bool) :
    (do let m ← guard.mode_at .Audit (some last) (some day); guard.stop_join m here others) ⦃ r =>
      r = others ⦄ := by
  step with mode_at_within last day h as ⟨ m, hm ⟩
  subst hm
  exact Core.StopAudit.stop_audit_changes_no_other_rule here others

/-- `stop_audit_spends_nothing` under a bound. -/
theorem stop_spend_within_bound (last day : U32) (h : day ≤ last) (here : Bool) (blocked : Usize) :
    (do let m ← guard.mode_at .Audit (some last) (some day); guard.stop_spend m here blocked) ⦃ r =>
      r.val = blocked.val ⦄ := by
  step with mode_at_within last day h as ⟨ m, hm ⟩
  subst hm
  exact Core.StopAudit.stop_audit_spends_nothing here blocked

/-- After the day an audit rule enforces: `effect` leaves the decision. -/
theorem effect_after_bound_decides (last day : U32) (h : last < day) (d : guard.Decision) :
    (do let m ← guard.mode_at .Audit (some last) (some day); guard.effect m d) ⦃ r => r = d ⦄ := by
  step with mode_at_implements .Audit (some last) (some day) as ⟨ m, hm ⟩
  have := Calculus.AuditEnd.audit_lapses last.val day.val (by scalar_tac)
  simp only [dayOf, modeOf, this] at hm
  cases m
  · exact Core.Guard.effect_enforce d
  · simp [modeOf] at hm

end Writfold.Core.Conform
