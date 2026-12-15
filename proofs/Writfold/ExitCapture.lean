import Extracted.WritfoldCore.ExitCapture
import Writfold.Gate
/-!
# Selecting a mechanical exit witness (#429)

The loop retains the only possible key or stops on a counterexample.
Receipt evidence is the one supplied by the judgment, not a second search.
-/
open Aeneas Aeneas.Std Result
open writfold_core exit_capture

namespace Writfold.Core.ExitCapture

def competes (c : Candidate) : Bool := c.named || c.primary || c.mirror

/-- The entire competing set, split into a validated prefix and remaining hits. -/
def choice : Option Usize → List Candidate → Option Usize
  | k, [] => k
  | none, [c] => if c.named && (c.primary || c.mirror) then some c.key else none
  | _, _ => none

def repository (d : Command) (cs : List Candidate) : Option Usize :=
  match d.subject with
  | .Repository => if d.mechanical && d.stores.val == 0 then choice none (cs.filter competes) else none
  | _ => none

set_option maxHeartbeats 1200000 in
theorem repository_key_spec (d : Command) (cs : Slice Candidate) :
    exit_capture.repository_key d cs ⦃ k => k = repository d cs.val ⦄ := by
  have scan : repository_key_loop cs none 0#usize ⦃ k => k = choice none (cs.val.filter competes) ⦄ := by
    unfold repository_key_loop
    apply loop.spec_decr_nat (fun p : Option Usize × Usize => cs.val.length - p.2.val)
      (fun p => choice none (cs.val.filter competes) =
        choice p.1 ((cs.val.drop p.2.val).filter competes))
    · rintro ⟨found, i⟩ hi
      unfold repository_key_loop.body
      dsimp only at hi ⊢
      split
      · have hl : i.val < cs.val.length := by scalar_tac
        step as ⟨c, hc⟩
        rw [List.drop_eq_getElem_cons hl, ← hc, List.filter_cons] at hi
        cases hn : c.named <;> cases hp : c.primary <;> cases hm : c.mirror <;> cases found <;>
          simp [competes, hn, hp, hm] at hi ⊢
        all_goals first
          | step as ⟨j, hj⟩
            refine ⟨?_, by scalar_tac⟩
            rw [hj, hi]
            try cases (cs.val.drop (i.val + 1)).filter competes <;> simp [choice, hn, hp, hm]
          | rw [hi]; cases (cs.val.drop (i.val + 1)).filter competes <;> simp [choice, hn, hp, hm]
      · have he : cs.val.length ≤ i.val := by scalar_tac
        rw [List.drop_eq_nil_of_le he] at hi
        simpa [choice] using hi.symm
    · simp
  unfold exit_capture.repository_key
  cases hm : d.mechanical <;> cases hs : d.subject <;> simp [repository, hm, hs]
  split
  · exact scan
  · simp

theorem repository_key_total (d : Command) (cs : Slice Candidate) :
    exit_capture.repository_key d cs ⦃ _ => True ⦄ :=
  WP.spec_mono (repository_key_spec d cs) (fun _ _ => trivial)

def consistent : gate.Standing → gate.Outcome → Bool
  | .Checked .Satisfied, .Pass | .Checked .Failed, .Fail | .Checked .Unknown, .Unknown => true
  | _, _ => false

def isRepository : Subject → Bool
  | .Repository => true
  | _ => false

def captured (d : Command) (cs : List Candidate) (s : gate.Standing)
    (selected : Option Filing) : Option Witness :=
  match selected, repository d cs with
  | some f, some k =>
    if f.key = some k ∧ f.scope = d.scope ∧ f.mechanical ∧ isRepository f.subject ∧
        Gate.isCurrent f.evidence ∧ consistent s f.evidence.outcome then
      some ⟨k, f.path, f.pin⟩
    else none
  | _, _ => none

theorem capture_exit_spec (d : Command) (cs : Slice Candidate) (s : gate.Standing)
    (selected : Option Filing) :
    exit_capture.capture_exit d cs s selected ⦃ w => w = captured d cs.val s selected ⦄ := by
  unfold exit_capture.capture_exit
  cases selected with
  | none => simp [captured]
  | some f =>
    step with repository_key_spec as ⟨k, hk⟩
    cases k with
    | none => simp [captured, ← hk]
    | some key =>
      cases h : f.key with
      | none => simp [captured, ← hk, h]
      | some recorded =>
        by_cases he : key = recorded
        case neg => simp [captured, ← hk, h, he, Ne.symm he]
        subst recorded
        by_cases hs : f.scope = d.scope
        case neg => simp [captured, ← hk, h, hs]
        cases hm : f.mechanical <;> cases hr : f.subject <;>
          simp [captured, ← hk, h, hs, hm, hr, isRepository]
        step with Gate.current_spec as ⟨b, hb⟩
        cases b
        · simp [← hb]
        cases s <;> cases ho : f.evidence.outcome
        all_goals try rename_i state; cases state
        all_goals simp [← hb, consistent]

theorem capture_exit_total (d : Command) (cs : Slice Candidate) (s : gate.Standing)
    (selected : Option Filing) :
    exit_capture.capture_exit d cs s selected ⦃ _ => True ⦄ :=
  WP.spec_mono (capture_exit_spec d cs s selected) (fun _ _ => trivial)

end Writfold.Core.ExitCapture
