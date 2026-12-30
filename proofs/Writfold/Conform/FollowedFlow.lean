import Calculus.FollowedFlow
import Extracted.WritfoldCore.Followed

/-!
# Followed flows conformance (#1883, #1884, #1885)

Every pure decision kernel in `writfold_core::followed` implements
`Calculus.FollowedFlow` for every input.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def followedEntryOf : followed.Entry → Calculus.FollowedFlow.Entry
  | .Named => .named
  | .Matched => .matched
  | .Effect => .effect
  | .OpenRun => .openRun
  | .None => .none

def followedActorOf : followed.Actor → Calculus.FollowedFlow.Actor
  | .Operator => .operator
  | .Model => .model
  | .Host => .host

def followedTransitionOf : followed.Transition → Calculus.FollowedFlow.Transition
  | .Keep => .keep
  | .Enter => .enter
  | .Leave => .leave
  | .Refused => .refused

def followedEventOf : followed.StepEvent → Calculus.FollowedFlow.StepEvent
  | .Did t => .did t.val
  | .Moved t => .moved t.val
  | .Cut => .cut

def followedMarkOf : followed.StepMark → Calculus.FollowedFlow.StepMark
  | .Met => .met
  | .Current => .current
  | .Pending => .pending

def followedSimilarKindOf : followed.SimilarKind → Calculus.FollowedFlow.SimilarKind
  | .Cited => .cited
  | .NoneSimilar => .noneSimilar
  | .NoneFound => .noneFound

def followedSimilarVerdictOf : followed.SimilarVerdict → Calculus.FollowedFlow.SimilarVerdict
  | .Accepted => .accepted
  | .Partial => .partialResult
  | .MissingPlace => .missingPlace
  | .NotInHits => .notInHits
  | .NotRead => .notRead
  | .StaleRead => .staleRead
  | .EmptyReason => .emptyReason

def followedGuidelineOf (g : followed.GuidelineStatus) : Calculus.FollowedFlow.GuidelineStatus :=
  ⟨g.matches_file, g.live, g.digest_matches⟩

theorem followed_entry_way_implements
    (explicitNone named openRun matched effect : Bool) :
    followed.entry_way explicitNone named openRun matched effect ⦃ e =>
      followedEntryOf e =
        Calculus.FollowedFlow.entryWay explicitNone named openRun matched effect ⦄ := by
  unfold followed.entry_way Calculus.FollowedFlow.entryWay
  cases explicitNone <;> cases named <;> cases openRun <;> cases matched <;> cases effect <;>
    simp [WP.spec_ok, followedEntryOf]

theorem followed_change_flow_implements
    (active wantActive : Bool) (actor : followed.Actor) :
    followed.change_flow active wantActive actor ⦃ tr =>
      followedTransitionOf tr =
        Calculus.FollowedFlow.changeFlow active wantActive (followedActorOf actor) ⦄ := by
  unfold followed.change_flow Calculus.FollowedFlow.changeFlow
  cases active <;> cases wantActive <;> cases actor <;>
    simp [WP.spec_ok, followedTransitionOf, followedActorOf]

private theorem list_drop_eq_cons_followed {α : Type} {l : List α} {k : Nat} (hk : k < l.length) :
    l.drop k = l[k] :: l.drop (k + 1) := by
  rw [List.drop_eq_getElem_cons hk]

theorem followed_step_holds_loop_spec (step : U32) (trace : Slice followed.StepEvent) (i : Usize)
    (hi : i.val ≤ trace.val.length) :
    followed.step_holds_loop step trace i ⦃ b =>
      b = Calculus.FollowedFlow.stepHolds step.val ((trace.val.drop i.val).map followedEventOf) ⦄ := by
  unfold followed.step_holds_loop
  apply loop.spec_decr_nat
    (fun k : Usize => trace.val.length - k.val)
    (fun k : Usize => k.val ≤ trace.val.length ∧
      Calculus.FollowedFlow.stepHolds step.val ((trace.val.drop k.val).map followedEventOf) =
      Calculus.FollowedFlow.stepHolds step.val ((trace.val.drop i.val).map followedEventOf))
  · intro k ⟨hk, hinv⟩
    unfold followed.step_holds_loop.body
    dsimp only
    split
    · rename_i hlt
      have hklt : k.val < trace.val.length := by scalar_tac
      have hdrop : trace.val.drop k.val = trace.val[k.val] :: trace.val.drop (k.val + 1) :=
        list_drop_eq_cons_followed hklt
      step as ⟨ev, hev⟩
      rw [hdrop, List.map_cons, ← hev] at hinv
      cases ev with
      | Did t =>
        simp only [followedEventOf, Calculus.FollowedFlow.stepHolds] at hinv
        by_cases heq : t = step
        · have hv : t.val = step.val := by rw [heq]
          simp only [heq, ite_true, WP.spec_ok]
          simp only [hv, ite_true] at hinv
          exact hinv
        · have hv : t.val ≠ step.val := fun h => heq (UScalar.eq_of_val_eq h)
          simp only [heq, ite_false]
          step as ⟨k2, hk2⟩
          have hk2v : k2.val = k.val + 1 := by scalar_tac
          simp only [hv, ite_false] at hinv
          exact ⟨by scalar_tac, by simpa [hk2v] using hinv, by scalar_tac⟩
      | Moved t =>
        simp only [followedEventOf, Calculus.FollowedFlow.stepHolds] at hinv
        by_cases heq : t = step
        · have hv : t.val = step.val := by rw [heq]
          simp only [heq, ite_true, WP.spec_ok]
          simp only [hv, ite_true] at hinv
          exact hinv
        · have hv : t.val ≠ step.val := fun h => heq (UScalar.eq_of_val_eq h)
          simp only [heq, ite_false]
          step as ⟨k2, hk2⟩
          have hk2v : k2.val = k.val + 1 := by scalar_tac
          simp only [hv, ite_false] at hinv
          exact ⟨by scalar_tac, by simpa [hk2v] using hinv, by scalar_tac⟩
      | Cut =>
        simp only [followedEventOf, Calculus.FollowedFlow.stepHolds] at hinv
        simp only [WP.spec_ok]
        exact hinv
    · rename_i hge
      have hkeq : k.val = trace.val.length := by scalar_tac
      have hnil : trace.val.drop k.val = [] := by simp [hkeq]
      rw [hnil, List.map_nil, Calculus.FollowedFlow.stepHolds] at hinv
      simp only [WP.spec_ok]
      exact hinv
  · exact ⟨hi, rfl⟩

theorem followed_step_holds_implements (step : U32) (trace : Slice followed.StepEvent) :
    followed.step_holds step trace ⦃ b =>
      b = Calculus.FollowedFlow.stepHolds step.val (trace.val.map followedEventOf) ⦄ := by
  unfold followed.step_holds
  simpa using followed_step_holds_loop_spec step trace 0#usize (by simp)

theorem followed_step_stands_loop_spec (step : U32) (trace : Slice followed.StepEvent) (i : Usize)
    (hi : i.val ≤ trace.val.length) :
    followed.step_stands_loop step trace i ⦃ b =>
      b = Calculus.FollowedFlow.stepStands step.val ((trace.val.drop i.val).map followedEventOf) ⦄ := by
  unfold followed.step_stands_loop
  apply loop.spec_decr_nat
    (fun k : Usize => trace.val.length - k.val)
    (fun k : Usize => k.val ≤ trace.val.length ∧
      Calculus.FollowedFlow.stepStands step.val ((trace.val.drop k.val).map followedEventOf) =
      Calculus.FollowedFlow.stepStands step.val ((trace.val.drop i.val).map followedEventOf))
  · intro k ⟨hk, hinv⟩
    unfold followed.step_stands_loop.body
    dsimp only
    split
    · rename_i hlt
      have hklt : k.val < trace.val.length := by scalar_tac
      have hdrop : trace.val.drop k.val = trace.val[k.val] :: trace.val.drop (k.val + 1) :=
        list_drop_eq_cons_followed hklt
      step as ⟨ev, hev⟩
      rw [hdrop, List.map_cons, ← hev] at hinv
      cases ev with
      | Did t =>
        simp only [followedEventOf, Calculus.FollowedFlow.stepStands] at hinv
        by_cases heq : t = step
        · have hv : t.val = step.val := by rw [heq]
          simp only [heq, ite_true, WP.spec_ok]
          simp only [hv, ite_true] at hinv
          exact hinv
        · have hv : t.val ≠ step.val := fun h => heq (UScalar.eq_of_val_eq h)
          simp only [heq, ite_false]
          step as ⟨k2, hk2⟩
          have hk2v : k2.val = k.val + 1 := by scalar_tac
          simp only [hv, ite_false] at hinv
          exact ⟨by scalar_tac, by simpa [hk2v] using hinv, by scalar_tac⟩
      | Moved t =>
        simp only [followedEventOf, Calculus.FollowedFlow.stepStands] at hinv
        by_cases heq : t = step
        · have hv : t.val = step.val := by rw [heq]
          simp only [heq, ite_true, WP.spec_ok]
          simp only [hv, ite_true] at hinv
          exact hinv
        · have hv : t.val ≠ step.val := fun h => heq (UScalar.eq_of_val_eq h)
          simp only [heq, ite_false]
          step as ⟨k2, hk2⟩
          have hk2v : k2.val = k.val + 1 := by scalar_tac
          simp only [hv, ite_false] at hinv
          exact ⟨by scalar_tac, by simpa [hk2v] using hinv, by scalar_tac⟩
      | Cut =>
        simp only [followedEventOf, Calculus.FollowedFlow.stepStands] at hinv
        step as ⟨k2, hk2⟩
        have hk2v : k2.val = k.val + 1 := by scalar_tac
        exact ⟨by scalar_tac, by simpa [hk2v] using hinv, by scalar_tac⟩
    · rename_i hge
      have hkeq : k.val = trace.val.length := by scalar_tac
      have hnil : trace.val.drop k.val = [] := by simp [hkeq]
      rw [hnil, List.map_nil, Calculus.FollowedFlow.stepStands] at hinv
      simp only [WP.spec_ok]
      exact hinv
  · exact ⟨hi, rfl⟩

theorem followed_step_stands_implements (step : U32) (trace : Slice followed.StepEvent) :
    followed.step_stands step trace ⦃ b =>
      b = Calculus.FollowedFlow.stepStands step.val (trace.val.map followedEventOf) ⦄ := by
  unfold followed.step_stands
  simpa using followed_step_stands_loop_spec step trace 0#usize (by simp)

theorem followed_all_hold_loop_spec (owes : Slice U32) (trace : Slice followed.StepEvent)
    (i : Usize) (hi : i.val ≤ owes.val.length) :
    followed.all_hold_loop owes trace i ⦃ b =>
      b = Calculus.FollowedFlow.allHold
        ((owes.val.drop i.val).map (·.val)) (trace.val.map followedEventOf) ⦄ := by
  unfold followed.all_hold_loop
  apply loop.spec_decr_nat
    (fun k : Usize => owes.val.length - k.val)
    (fun k : Usize => k.val ≤ owes.val.length ∧
      Calculus.FollowedFlow.allHold ((owes.val.drop k.val).map (·.val)) (trace.val.map followedEventOf) =
      Calculus.FollowedFlow.allHold ((owes.val.drop i.val).map (·.val)) (trace.val.map followedEventOf))
  · intro k ⟨hk, hinv⟩
    unfold followed.all_hold_loop.body
    dsimp only
    split
    · rename_i hlt
      have hklt : k.val < owes.val.length := by scalar_tac
      have hdrop : owes.val.drop k.val = owes.val[k.val] :: owes.val.drop (k.val + 1) :=
        list_drop_eq_cons_followed hklt
      step as ⟨s, hs⟩
      step with followed_step_holds_implements s trace as ⟨b, hb⟩
      rw [hdrop, List.map_cons, ← hs] at hinv
      simp only [Calculus.FollowedFlow.allHold] at hinv
      cases b with
      | true =>
        simp only [ite_true]
        step as ⟨k2, hk2⟩
        have hk2v : k2.val = k.val + 1 := by scalar_tac
        have hholds : Calculus.FollowedFlow.stepHolds s.val (trace.val.map followedEventOf) = true := hb.symm
        simp only [hholds, Bool.true_and] at hinv
        exact ⟨by scalar_tac, by simpa [hk2v] using hinv, by scalar_tac⟩
      | false =>
        simp only [Bool.false_eq_true, ite_false, WP.spec_ok]
        have hholds : Calculus.FollowedFlow.stepHolds s.val (trace.val.map followedEventOf) = false := hb.symm
        simp only [hholds, Bool.false_and] at hinv
        exact hinv
    · rename_i hge
      have hkeq : k.val = owes.val.length := by scalar_tac
      have hnil : owes.val.drop k.val = [] := by simp [hkeq]
      rw [hnil, List.map_nil, Calculus.FollowedFlow.allHold] at hinv
      simp only [WP.spec_ok]
      exact hinv
  · exact ⟨hi, rfl⟩

theorem followed_all_hold_implements (owes : Slice U32) (trace : Slice followed.StepEvent) :
    followed.all_hold owes trace ⦃ b =>
      b = Calculus.FollowedFlow.allHold (owes.val.map (·.val)) (trace.val.map followedEventOf) ⦄ := by
  unfold followed.all_hold
  simpa using followed_all_hold_loop_spec owes trace 0#usize (by simp)

theorem followed_admit_with_flow_implements
    (baseAdmit : Bool) (owes : Slice U32) (trace : Slice followed.StepEvent) :
    followed.admit_with_flow baseAdmit owes trace ⦃ b =>
      b = Calculus.FollowedFlow.admitWithFlow baseAdmit
        (owes.val.map (·.val)) (trace.val.map followedEventOf) ⦄ := by
  unfold followed.admit_with_flow Calculus.FollowedFlow.admitWithFlow
  cases baseAdmit with
  | false => simp [WP.spec_ok]
  | true =>
    simp only [ite_true, Bool.true_and]
    exact followed_all_hold_implements owes trace

theorem followed_step_mark_implements
    (step : U32) (priorAllMet : Bool) (trace : Slice followed.StepEvent) :
    followed.step_mark step priorAllMet trace ⦃ m =>
      followedMarkOf m =
        Calculus.FollowedFlow.stepMark step.val priorAllMet (trace.val.map followedEventOf) ⦄ := by
  unfold followed.step_mark Calculus.FollowedFlow.stepMark
  step with followed_step_stands_implements step trace as ⟨b, hb⟩
  cases b <;> cases priorAllMet <;> simp [WP.spec_ok, followedMarkOf, hb.symm]

theorem followed_check_similar_implements
    (kind : followed.SimilarKind) (existsPlace inHits read bytesMatch reasonNonempty searchCut : Bool) :
    followed.check_similar kind existsPlace inHits read bytesMatch reasonNonempty searchCut ⦃ v =>
      followedSimilarVerdictOf v =
        Calculus.FollowedFlow.checkSimilar (followedSimilarKindOf kind)
          existsPlace inHits read bytesMatch reasonNonempty searchCut ⦄ := by
  unfold followed.check_similar Calculus.FollowedFlow.checkSimilar
  cases kind <;> cases existsPlace <;> cases inHits <;> cases read <;> cases bytesMatch <;>
    cases reasonNonempty <;> cases searchCut <;>
    simp [WP.spec_ok, followedSimilarVerdictOf, followedSimilarKindOf]

theorem followed_guideline_met_implements (g : followed.GuidelineStatus) :
    followed.guideline_met g ⦃ b =>
      b = Calculus.FollowedFlow.guidelineMet (followedGuidelineOf g) ⦄ := by
  unfold followed.guideline_met Calculus.FollowedFlow.guidelineMet followedGuidelineOf
  cases g with
  | mk m l d => cases m <;> cases l <;> cases d <;> simp [WP.spec_ok]

theorem followed_all_guidelines_met_loop_spec
    (items : Slice followed.GuidelineStatus) (i : Usize) (hi : i.val ≤ items.val.length) :
    followed.all_guidelines_met_loop items i ⦃ b =>
      b = Calculus.FollowedFlow.allGuidelinesMet ((items.val.drop i.val).map followedGuidelineOf) ⦄ := by
  unfold followed.all_guidelines_met_loop
  apply loop.spec_decr_nat
    (fun k : Usize => items.val.length - k.val)
    (fun k : Usize => k.val ≤ items.val.length ∧
      Calculus.FollowedFlow.allGuidelinesMet ((items.val.drop k.val).map followedGuidelineOf) =
      Calculus.FollowedFlow.allGuidelinesMet ((items.val.drop i.val).map followedGuidelineOf))
  · intro k ⟨hk, hinv⟩
    unfold followed.all_guidelines_met_loop.body
    dsimp only
    split
    · rename_i hlt
      have hklt : k.val < items.val.length := by scalar_tac
      have hdrop : items.val.drop k.val = items.val[k.val] :: items.val.drop (k.val + 1) :=
        list_drop_eq_cons_followed hklt
      step as ⟨g, hg⟩
      step with followed_guideline_met_implements g as ⟨b, hb⟩
      rw [hdrop, List.map_cons, ← hg] at hinv
      simp only [Calculus.FollowedFlow.allGuidelinesMet] at hinv
      cases b with
      | true =>
        simp only [ite_true]
        step as ⟨k2, hk2⟩
        have hk2v : k2.val = k.val + 1 := by scalar_tac
        have hm : Calculus.FollowedFlow.guidelineMet (followedGuidelineOf g) = true := hb.symm
        simp only [hm, Bool.true_and] at hinv
        exact ⟨by scalar_tac, by simpa [hk2v] using hinv, by scalar_tac⟩
      | false =>
        simp only [Bool.false_eq_true, ite_false, WP.spec_ok]
        have hm : Calculus.FollowedFlow.guidelineMet (followedGuidelineOf g) = false := hb.symm
        simp only [hm, Bool.false_and] at hinv
        exact hinv
    · rename_i hge
      have hkeq : k.val = items.val.length := by scalar_tac
      have hnil : items.val.drop k.val = [] := by simp [hkeq]
      rw [hnil, List.map_nil, Calculus.FollowedFlow.allGuidelinesMet] at hinv
      simp only [WP.spec_ok]
      exact hinv
  · exact ⟨hi, rfl⟩

theorem followed_all_guidelines_met_implements (items : Slice followed.GuidelineStatus) :
    followed.all_guidelines_met items ⦃ b =>
      b = Calculus.FollowedFlow.allGuidelinesMet (items.val.map followedGuidelineOf) ⦄ := by
  unfold followed.all_guidelines_met
  simpa using followed_all_guidelines_met_loop_spec items 0#usize (by simp)

end Writfold.Core.Conform
