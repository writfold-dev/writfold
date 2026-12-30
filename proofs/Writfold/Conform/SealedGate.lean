import Calculus.SealedGate
import Extracted.WritfoldCore.Gate.Sealed
import Writfold.Conform.Words

/-!
# Sealed gates conformance (#1889)

Every pure decision kernel in `writfold_core::gate::sealed` implements
`Calculus.SealedGate` for every input.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def sealVerdictOf : gate.sealed.SealVerdict → Calculus.SealedGate.SealVerdict
  | .Intact => .intact
  | .Voided => .voided
  | .Unsealed => .unsealed

def catchFloorOf : gate.sealed.CatchFloor → Calculus.SealedGate.CatchFloor
  | .Unmeasured => .unmeasured
  | .WeakFloor => .weakFloor
  | .AboveFloor => .aboveFloor

def retryNoteOf : gate.sealed.RetryNote → Calculus.SealedGate.RetryNote
  | .Clean => .clean
  | .AfterFailures n => .afterFailures n.val
  | .NotPassed => .notPassed

private theorem list_drop_eq_cons_seal {α : Type} {l : List α} {k : Nat} (hk : k < l.length) :
    l.drop k = l[k] :: l.drop (k + 1) := by
  rw [List.drop_eq_getElem_cons hk]

theorem seal_verdict_loop_spec (intact : Slice Bool) (i : Usize) (hi : i.val ≤ intact.val.length) :
    gate.sealed.seal_verdict_loop intact i ⦃ v =>
      sealVerdictOf v =
        if (intact.val.drop i.val).all id then .intact else .voided ⦄ := by
  unfold gate.sealed.seal_verdict_loop
  apply loop.spec_decr_nat
    (fun k : Usize => intact.val.length - k.val)
    (fun k : Usize => k.val ≤ intact.val.length ∧
      (intact.val.drop k.val).all id = (intact.val.drop i.val).all id)
  · intro k ⟨hk, hinv⟩
    unfold gate.sealed.seal_verdict_loop.body
    dsimp only
    split
    · rename_i hlt
      have hklt : k.val < intact.val.length := by scalar_tac
      have hdrop : intact.val.drop k.val = intact.val[k.val] :: intact.val.drop (k.val + 1) :=
        list_drop_eq_cons_seal hklt
      step as ⟨b, hb⟩
      rw [hdrop, ← hb, List.all_cons] at hinv
      cases b with
      | true =>
        simp only [ite_true]
        step as ⟨k2, hk2⟩
        have hk2v : k2.val = k.val + 1 := by scalar_tac
        simp only [id, Bool.true_and] at hinv
        exact ⟨by scalar_tac, by simpa [hk2v] using hinv, by scalar_tac⟩
      | false =>
        simp only [Bool.false_eq_true, ite_false, WP.spec_ok, sealVerdictOf]
        simp only [id, Bool.false_and] at hinv
        simp [hinv.symm]
    · rename_i hge
      have hkeq : k.val = intact.val.length := by scalar_tac
      have hnil : intact.val.drop k.val = [] := by simp [hkeq]
      rw [hnil, List.all_nil] at hinv
      simp only [WP.spec_ok, sealVerdictOf]
      rw [← hinv]
      rfl
  · exact ⟨hi, rfl⟩

theorem gate_seal_verdict_implements (sealedCount : Usize) (intact : Slice Bool) :
    gate.sealed.seal_verdict sealedCount intact ⦃ v =>
      sealVerdictOf v = Calculus.SealedGate.sealVerdict sealedCount.val intact.val ⦄ := by
  unfold gate.sealed.seal_verdict Calculus.SealedGate.sealVerdict
  by_cases h0 : sealedCount = 0#usize
  · simp [h0, WP.spec_ok, sealVerdictOf]
  · have h0v : sealedCount.val ≠ 0 := fun hv => h0 (UScalar.eq_of_val_eq hv)
    simp only [h0, ite_false, h0v]
    by_cases hlen : Slice.len intact = sealedCount
    · have hlenv : intact.val.length = sealedCount.val := by
        have := congrArg UScalar.val hlen
        simpa [Slice.len] using this
      simp only [hlen, bne_self_eq_false, Bool.false_eq_true, ite_false, hlenv, ne_eq, not_true_eq_false]
      simpa using seal_verdict_loop_spec intact 0#usize (by simp)
    · have hlenv : intact.val.length ≠ sealedCount.val := by
        intro hv
        apply hlen
        apply UScalar.eq_of_val_eq
        simpa [Slice.len] using hv
      have hbne : (Slice.len intact != sealedCount) = true := bne_iff_ne.mpr hlen
      simp [hbne, hlenv, WP.spec_ok, sealVerdictOf]

theorem gate_sealed_pass_implements
    (outcome : gate.Outcome) (sv : gate.sealed.SealVerdict) :
    gate.sealed.sealed_pass outcome sv ⦃ o =>
      outcomeTri o =
        Calculus.SealedGate.sealedPass (outcomeTri outcome) (sealVerdictOf sv) ⦄ := by
  unfold gate.sealed.sealed_pass Calculus.SealedGate.sealedPass
  cases sv <;> cases outcome <;>
    simp [WP.spec_ok, sealVerdictOf, outcomeTri]

theorem gate_catch_floor_implements (caught planted : U32) :
    gate.sealed.catch_floor caught planted ⦃ f =>
      catchFloorOf f = Calculus.SealedGate.catchFloor caught.val planted.val ⦄ := by
  unfold gate.sealed.catch_floor Calculus.SealedGate.catchFloor
  by_cases h0 : planted = 0#u32
  · simp [h0, WP.spec_ok, catchFloorOf]
  · have h0v : planted.val ≠ 0 := fun hv => h0 (UScalar.eq_of_val_eq hv)
    simp only [h0, ite_false]
    by_cases hgt : caught > planted
    · have hgtv : caught.val > planted.val := by scalar_tac
      simp [hgt, hgtv, WP.spec_ok, catchFloorOf]
    · have hle : caught.val ≤ planted.val := by scalar_tac
      have hnot : ¬ (planted.val = 0 ∨ caught.val > planted.val) := by omega
      simp only [hgt, ite_false, hnot]
      step as ⟨q, hq⟩
      step as ⟨r, hr⟩
      have hqv : q.val = planted.val / 4 := by scalar_tac
      have hrv : r.val = planted.val % 4 := by scalar_tac
      by_cases hltq : caught < q
      · have hltqv : caught.val < planted.val / 4 := by scalar_tac
        have h4 : 4 * caught.val < planted.val := by omega
        simp [hltq, h4, WP.spec_ok, catchFloorOf]
      · have hgeq : caught.val ≥ planted.val / 4 := by scalar_tac
        simp only [hltq, ite_false]
        by_cases hrpos : r > 0#u32
        · have hrposv : planted.val % 4 > 0 := by scalar_tac
          simp only [hrpos, ite_true]
          by_cases heqq : caught = q
          · have h4 : 4 * q.val < planted.val := by omega
            simp [heqq, h4, WP.spec_ok, catchFloorOf]
          · have hneqv : caught.val ≠ planted.val / 4 := fun h => heqq (UScalar.eq_of_val_eq (by omega))
            have h4 : ¬ 4 * caught.val < planted.val := by omega
            simp [heqq, h4, WP.spec_ok, catchFloorOf]
        · have hr0 : planted.val % 4 = 0 := by scalar_tac
          have h4 : ¬ 4 * caught.val < planted.val := by omega
          simp [hrpos, h4, WP.spec_ok, catchFloorOf]

theorem gate_retry_note_implements (passed : Bool) (priorFailures : U32) :
    gate.sealed.retry_note passed priorFailures ⦃ n =>
      retryNoteOf n = Calculus.SealedGate.retryNote passed priorFailures.val ⦄ := by
  unfold gate.sealed.retry_note Calculus.SealedGate.retryNote
  cases passed with
  | false => simp [WP.spec_ok, retryNoteOf]
  | true =>
    simp only [ite_true, Bool.not_true, Bool.false_eq_true, ite_false]
    by_cases h0 : priorFailures = 0#u32
    · simp [h0, WP.spec_ok, retryNoteOf]
    · have h0v : priorFailures.val ≠ 0 := fun hv => h0 (UScalar.eq_of_val_eq hv)
      simp [h0, h0v, WP.spec_ok, retryNoteOf]

theorem gate_show_details_implements (heldOut isOperator : Bool) :
    gate.sealed.show_details heldOut isOperator ⦃ b =>
      b = Calculus.SealedGate.showDetails heldOut isOperator ⦄ := by
  unfold gate.sealed.show_details Calculus.SealedGate.showDetails
  cases heldOut <;> cases isOperator <;> simp [WP.spec_ok]

end Writfold.Core.Conform
