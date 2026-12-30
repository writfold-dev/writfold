import Calculus.Wait
import Extracted.WritfoldCore.Native.Wait

/-!
# Waiting on a set of owned handles and continuing after told (#1839)

`native::wait::{may_control, may_continue, decide}` implement `Calculus.Wait`
for every input.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def waitStageOf : native.wait.Stage → Calculus.Wait.Stage
  | .Live => .live
  | .EndedUntold => .endedUntold
  | .Told => .told

def waitTargetOf (t : native.wait.Target) : Calculus.Wait.Target :=
  ⟨t.id.val, t.owner.val, waitStageOf t.stage⟩

def waitRefusalOf : native.wait.Refusal → Calculus.Wait.Refusal
  | .EmptyWithoutDeadline => .emptyWithoutDeadline
  | .NotOwner => .notOwner

def waitAnswerOf : native.wait.Answer → Calculus.Wait.Answer
  | .Ended id => .ended id.val
  | .Due => .due
  | .Woken => .woken
  | .NothingToWaitFor => .nothingToWaitFor
  | .Waiting => .waiting
  | .Refused r => .refused (waitRefusalOf r)

theorem wait_may_control_implements (actor owner : U64) :
    native.wait.may_control actor owner ⦃ b =>
      b = Calculus.Wait.mayControl actor.val owner.val ⦄ := by
  unfold native.wait.may_control Calculus.Wait.mayControl
  simp only [WP.spec_ok]
  by_cases h : actor.val = owner.val
  · have h' : actor = owner := UScalar.eq_of_val_eq h
    simp [h, h']
  · have h' : actor ≠ owner := fun e => h (by simp [e])
    simp [h, h']

theorem wait_may_continue_implements (toldAt : Option U64) (mailFrom : U64) :
    native.wait.may_continue toldAt mailFrom ⦃ b =>
      b = Calculus.Wait.mayContinue (toldAt.map (·.val)) mailFrom.val ⦄ := by
  unfold native.wait.may_continue Calculus.Wait.mayContinue
  cases toldAt with
  | none => simp [WP.spec_ok]
  | some t =>
    simp only [Option.map_some, WP.spec_ok]
    by_cases h : t.val ≤ mailFrom.val
    · have h' : mailFrom >= t := by scalar_tac
      simp [h, h']
    · have h' : ¬ mailFrom >= t := by scalar_tac
      simp [h, h']

private def firstOpt (a b : Option Nat) : Option Nat :=
  match a with
  | some x => some x
  | none => b

private theorem list_drop_eq_cons_wait {α : Type} {l : List α} {k : Nat} (hk : k < l.length) :
    l.drop k = l[k] :: l.drop (k + 1) := by
  rw [List.drop_eq_getElem_cons hk]

theorem wait_decide_implements (actor : U64) (targets : Slice native.wait.Target)
    (hasDeadline due woken : Bool) :
    native.wait.decide actor targets hasDeadline due woken ⦃ ans =>
      waitAnswerOf ans =
        Calculus.Wait.decide actor.val (targets.val.map waitTargetOf) hasDeadline due woken ⦄ := by
  unfold native.wait.decide
  step as ⟨empty, hempty⟩
  cases empty with
  | true =>
    have hnil : targets.val = [] := by
      have : targets.val.length = 0 := by
        simpa [core.slice.Slice.is_empty] using hempty
      exact List.eq_nil_of_length_eq_zero this
    simp only [ite_true, hnil, List.map_nil, Calculus.Wait.decide]
    cases hasDeadline <;> cases woken <;> cases due <;> simp [WP.spec_ok, waitAnswerOf, waitRefusalOf]
  | false =>
    have hne : targets.val ≠ [] := by
      intro hnil
      have : targets.val.length = 0 := by simp [hnil]
      simp [core.slice.Slice.is_empty, this] at hempty
    simp only [Bool.false_eq_true, ite_false]
    have hloop :
        native.wait.decide_loop actor targets true none false 0#usize ⦃ res =>
          (res.1, res.2.1.map (·.val), res.2.2) =
            Calculus.Wait.scan actor.val (targets.val.map waitTargetOf) ⦄ := by
      unfold native.wait.decide_loop
      apply loop.spec_decr_nat
        (fun q : Bool × Option U64 × Bool × Usize => targets.val.length - q.2.2.2.val)
        (fun q : Bool × Option U64 × Bool × Usize =>
          q.2.2.2.val ≤ targets.val.length ∧
          let rem := Calculus.Wait.scan actor.val ((targets.val.drop q.2.2.2.val).map waitTargetOf)
          (q.1 && rem.1, firstOpt (q.2.1.map (·.val)) rem.2.1, q.2.2.1 || rem.2.2) =
            Calculus.Wait.scan actor.val (targets.val.map waitTargetOf))
      · rintro ⟨ao, fe, al, i⟩ ⟨hi, hinv⟩
        dsimp only at hi hinv
        unfold native.wait.decide_loop.body
        dsimp only
        split
        · rename_i hlt
          have hilt : i.val < targets.val.length := by scalar_tac
          have hdrop : targets.val.drop i.val = targets.val[i.val] :: targets.val.drop (i.val + 1) :=
            list_drop_eq_cons_wait hilt
          step as ⟨tgt, htgt⟩
          step with wait_may_control_implements actor tgt.owner as ⟨mc, hmc⟩
          rw [hdrop, List.map_cons] at hinv
          simp only [Calculus.Wait.scan] at hinv
          have htgt' : waitTargetOf targets.val[i.val] = waitTargetOf tgt := by rw [htgt]
          rw [htgt'] at hinv
          have howner : (waitTargetOf tgt).owner = tgt.owner.val := rfl
          have hid : (waitTargetOf tgt).id = tgt.id.val := rfl
          have hstage : (waitTargetOf tgt).stage = waitStageOf tgt.stage := rfl
          rw [howner, hid, hstage] at hinv
          cases hst : tgt.stage
          · -- Live
            simp only [hst, waitStageOf] at hinv ⊢
            cases mc <;> simp only [ite_true, ite_false, Bool.false_eq_true, bind_ok]
            · step as ⟨i', hi'⟩
              have hiv : i'.val = i.val + 1 := by scalar_tac
              refine ⟨by omega, ?_, by omega⟩
              rw [hiv]
              cases ao <;> cases al <;> simp_all [firstOpt, hmc]
            · step as ⟨i', hi'⟩
              have hiv : i'.val = i.val + 1 := by scalar_tac
              refine ⟨by omega, ?_, by omega⟩
              rw [hiv]
              cases ao <;> cases al <;> simp_all [firstOpt, hmc]
          · -- EndedUntold
            simp only [hst, waitStageOf] at hinv ⊢
            cases mc <;> simp only [ite_true, ite_false, Bool.false_eq_true, bind_ok]
            · cases fe with
              | none =>
                dsimp only [core.option.Option.is_none, Option.isNone]
                simp only [ite_true, bind_ok]
                step as ⟨i', hi'⟩
                have hiv : i'.val = i.val + 1 := by scalar_tac
                refine ⟨by omega, ?_, by omega⟩
                rw [hiv]
                cases ao <;> cases al <;> simp_all [firstOpt, hmc]
              | some prev =>
                dsimp only [core.option.Option.is_none, Option.isNone]
                simp only [Bool.false_eq_true, ite_false, bind_ok]
                step as ⟨i', hi'⟩
                have hiv : i'.val = i.val + 1 := by scalar_tac
                refine ⟨by omega, ?_, by omega⟩
                rw [hiv]
                cases ao <;> cases al <;> simp_all [firstOpt, hmc]
            · cases fe with
              | none =>
                dsimp only [core.option.Option.is_none, Option.isNone]
                simp only [ite_true, bind_ok]
                step as ⟨i', hi'⟩
                have hiv : i'.val = i.val + 1 := by scalar_tac
                refine ⟨by omega, ?_, by omega⟩
                rw [hiv]
                cases ao <;> cases al <;> simp_all [firstOpt, hmc]
              | some prev =>
                dsimp only [core.option.Option.is_none, Option.isNone]
                simp only [Bool.false_eq_true, ite_false, bind_ok]
                step as ⟨i', hi'⟩
                have hiv : i'.val = i.val + 1 := by scalar_tac
                refine ⟨by omega, ?_, by omega⟩
                rw [hiv]
                cases ao <;> cases al <;> simp_all [firstOpt, hmc]
          · -- Told
            simp only [hst, waitStageOf] at hinv ⊢
            cases mc <;> simp only [ite_true, ite_false, Bool.false_eq_true, bind_ok]
            · step as ⟨i', hi'⟩
              have hiv : i'.val = i.val + 1 := by scalar_tac
              refine ⟨by omega, ?_, by omega⟩
              rw [hiv]
              cases ao <;> cases al <;> simp_all [firstOpt, hmc]
            · step as ⟨i', hi'⟩
              have hiv : i'.val = i.val + 1 := by scalar_tac
              refine ⟨by omega, ?_, by omega⟩
              rw [hiv]
              cases ao <;> cases al <;> simp_all [firstOpt, hmc]
        · rename_i hge
          have hieq : i.val = targets.val.length := by scalar_tac
          have hdrop : targets.val.drop i.val = [] := List.drop_eq_nil_of_le (by omega)
          rw [hdrop] at hinv
          simp only [List.map_nil, Calculus.Wait.scan, Bool.and_true, Bool.or_false, firstOpt] at hinv
          simp only [WP.spec_ok]
          cases fe with
          | none => simpa using hinv
          | some _ => simpa using hinv
      · refine ⟨Nat.zero_le _, ?_⟩
        simp [firstOpt]
    step with hloop as ⟨ao, fe, al, hres⟩
    cases hts : targets.val with
    | nil => exact absurd hts hne
    | cons t rest =>
      simp only [hts, List.map_cons] at hres ⊢
      unfold Calculus.Wait.decide
      rw [← hres]
      cases ao with
      | false => simp [WP.spec_ok, waitAnswerOf, waitRefusalOf]
      | true =>
        cases fe with
        | some id => simp [WP.spec_ok, waitAnswerOf]
        | none =>
          cases al with
          | false => simp [WP.spec_ok, waitAnswerOf]
          | true =>
            cases woken <;> cases hasDeadline <;> cases due <;> simp [WP.spec_ok, waitAnswerOf]

end Writfold.Core.Conform
