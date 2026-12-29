import Calculus.Which
import Extracted.WritfoldCore.Which

/-!
# Which KB (#1694)

Links `writfold_core::which::choose` to `Calculus.Which.choose`.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def whichStateOf : which.State → Calculus.Which.State
  | .Absent => .absent
  | .Kb => .kb
  | .NotKb => .notKb
  | .Unreadable => .unreadable

def whichCandidateOf (c : which.Candidate) : Calculus.Which.Candidate :=
  ⟨c.named, whichStateOf c.state⟩

def whichChoiceOf : which.Choice → Calculus.Which.Choice
  | .Use i => .use i.val
  | .Refuse i => .refuse i.val
  | .Create i => .create i.val
  | .None => .none

private theorem scan_drop_cons (cs : List Calculus.Which.Candidate) (i : Nat)
    (hi : i < cs.length) :
    Calculus.Which.scan i (cs.drop i) =
      match cs[i].state with
      | .kb => some (.use i)
      | .unreadable => some (.refuse i)
      | .notKb => if cs[i].named then some (.refuse i) else Calculus.Which.scan (i + 1) (cs.drop (i + 1))
      | .absent => Calculus.Which.scan (i + 1) (cs.drop (i + 1)) := by
  rw [List.drop_eq_getElem_cons hi]
  rfl

theorem which_choose_loop_spec (cs : Slice which.Candidate) (may : Bool) (i : Usize)
    (hi : i.val ≤ cs.val.length)
    (hscan : Calculus.Which.scan 0 (cs.val.map whichCandidateOf) =
      Calculus.Which.scan i.val ((cs.val.map whichCandidateOf).drop i.val)) :
    which.choose_loop cs may i ⦃ ch =>
      whichChoiceOf ch = Calculus.Which.choose (cs.val.map whichCandidateOf) may ⦄ := by
  unfold which.choose_loop
  apply loop.spec_decr_nat (fun i : Usize => cs.val.length - i.val)
    (fun i : Usize => i.val ≤ cs.val.length ∧
      Calculus.Which.scan 0 (cs.val.map whichCandidateOf) =
        Calculus.Which.scan i.val ((cs.val.map whichCandidateOf).drop i.val))
  · intro k ⟨hk, hsk⟩
    unfold which.choose_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < cs.val.length := by scalar_tac
      have hkl' : k.val < (cs.val.map whichCandidateOf).length := by simp [hkl]
      step as ⟨c, hc⟩
      have hstep := scan_drop_cons (cs.val.map whichCandidateOf) k.val hkl'
      simp only [List.getElem_map] at hstep
      rw [← hc] at hstep
      rcases c with ⟨nm, st⟩
      cases st with
      | Kb =>
        simp only [WP.spec_ok, whichChoiceOf, Calculus.Which.choose, hsk, hstep,
          whichCandidateOf, whichStateOf]
      | Unreadable =>
        simp only [WP.spec_ok, whichChoiceOf, Calculus.Which.choose, hsk, hstep,
          whichCandidateOf, whichStateOf]
      | Absent =>
        step as ⟨k', hk'⟩
        have hk1 : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hk1, hsk, hstep]
        rfl
      | NotKb =>
        cases nm with
        | true =>
          simp only [↓reduceIte, WP.spec_ok, whichChoiceOf, Calculus.Which.choose, hsk, hstep,
            whichCandidateOf, whichStateOf]
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩
          have hk1 : k'.val = k.val + 1 := by scalar_tac
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hk1, hsk, hstep]
          simp [whichCandidateOf, whichStateOf]
    · rename_i hge
      have hlen : k.val = cs.val.length := by scalar_tac
      have hnone : Calculus.Which.scan 0 (cs.val.map whichCandidateOf) = none := by
        rw [hsk, hlen]
        have : (cs.val.map whichCandidateOf).drop cs.val.length = [] := by simp
        rw [this]; rfl
      cases may with
      | false =>
        simp [WP.spec_ok, whichChoiceOf, Calculus.Which.choose, hnone]
      | true =>
        simp only [↓reduceIte]
        step as ⟨emp, hemp⟩
        cases emp with
        | true =>
          have hnil : cs.val = [] := by
            have : cs.val.length = 0 := by scalar_tac
            exact List.eq_nil_of_length_eq_zero this
          simp [WP.spec_ok, whichChoiceOf, Calculus.Which.choose, Calculus.Which.scan, hnil]
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          have hpos : 0 < cs.val.length := by scalar_tac
          have hne : cs.val.map whichCandidateOf ≠ [] := by
            intro h; have hlen' : cs.val.length = 0 := by
              have := congrArg List.length h; simpa using this
            omega
          step as ⟨last, hlast⟩
          have hlastv : last.val = cs.val.length - 1 := by scalar_tac
          step as ⟨c, hc⟩
          have hgl : (cs.val.map whichCandidateOf).getLast? = some (whichCandidateOf c) := by
            rw [List.getLast?_eq_some_getLast hne, List.getLast_eq_getElem hne]
            simp [hlastv, hc]
          rcases c with ⟨nm, st⟩
          cases nm with
          | true =>
            simp [WP.spec_ok, whichChoiceOf, Calculus.Which.choose, hnone, hgl, whichCandidateOf]
          | false =>
            cases st <;>
              simp [WP.spec_ok, whichChoiceOf, Calculus.Which.choose, hnone, hgl,
                whichCandidateOf, whichStateOf, hlastv]
  · exact ⟨hi, hscan⟩

/-- `writfold_core::which::choose` implements `Calculus.Which.choose`. -/
theorem which_choose_implements (cs : Slice which.Candidate) (may : Bool) :
    which.choose cs may ⦃ ch =>
      whichChoiceOf ch = Calculus.Which.choose (cs.val.map whichCandidateOf) may ⦄ := by
  unfold which.choose
  exact which_choose_loop_spec cs may 0#usize (by simp) (by simp)

end Writfold.Core.Conform
