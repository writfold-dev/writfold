import Writfold.ExitCapture
import Writfold.Conform.Words
import Calculus.ExitCapture
/-!
# Capture linked to the judgment's supplied identities (#429)

The abstraction keeps unknown distinct from no checked reading; `standingOf`
alone would conflate a current failure with open and stale checks.
-/
open Aeneas Aeneas.Std Result
open writfold_core exit_capture
open Writfold.Core.ExitCapture

namespace Writfold.Core.Conform

def exitCommandOf (d : Command) : Calculus.ExitCommand Usize :=
  ⟨d.mechanical, isRepository d.subject, d.stores.val, d.scope⟩

def exitCandidateOf (c : Candidate) : Calculus.ExitCandidate Usize :=
  ⟨c.named, c.primary, c.mirror, c.key⟩

theorem exit_repository_eq (d : Command) (cs : List Candidate) :
    repository d cs = Calculus.exitRepository (exitCommandOf d) (cs.map exitCandidateOf) := by
  have hf : (cs.map exitCandidateOf).filter (fun c => c.named || c.primary || c.mirror) =
      (cs.filter competes).map exitCandidateOf := by rw [List.filter_map]; rfl
  unfold Calculus.exitRepository
  rw [hf]
  cases h : d.subject <;> simp [repository, exitCommandOf, isRepository, h]
  split
  · cases cs.filter competes with
    | nil => rfl
    | cons c rest => cases rest <;> simp [choice, exitCandidateOf]
  · rfl

theorem repository_key_implements (d : Command) (cs : Slice Candidate) :
    exit_capture.repository_key d cs ⦃ k =>
      k = Calculus.exitRepository (exitCommandOf d) (cs.val.map exitCandidateOf) ⦄ := by
  apply WP.spec_mono (repository_key_spec d cs)
  intro k h; rw [h, exit_repository_eq]

def exitChecked : gate.Standing → Option Calculus.Tri
  | .Checked .Satisfied => some .yes
  | .Checked .Failed => some .no
  | .Checked .Unknown => some .unknown
  | _ => none

theorem exit_consistent (s : gate.Standing) (o : gate.Outcome) :
    consistent s o = true ↔ exitChecked s = some (outcomeTri o) := by
  cases s with
  | Checked state => cases state <;> cases o <;> decide
  | _ => cases o <;> decide

def captureFilingOf (f : Filing) : Calculus.CaptureFiling Usize :=
  ⟨f.mechanical, isRepository f.subject, f.scope, f.key, f.evidence.bound,
    f.evidence.same_definition, f.evidence.same_scope, outcomeTri f.evidence.outcome, f.path, f.pin⟩

def exitWitnessOf (w : Witness) : Calculus.ExitWitness Usize := ⟨w.key, w.path, w.pin⟩

theorem capture_exit_implements (d : Command) (cs : Slice Candidate) (s : gate.Standing)
    (selected : Option Filing) :
    exit_capture.capture_exit d cs s selected ⦃ w => w.map exitWitnessOf =
      Calculus.captureExit (exitCommandOf d) (cs.val.map exitCandidateOf)
        (exitChecked s) (selected.map captureFilingOf) ⦄ := by
  apply WP.spec_mono (capture_exit_spec d cs s selected)
  intro w h; rw [h]
  unfold captured Calculus.captureExit
  rw [← exit_repository_eq]
  cases selected <;> cases repository d cs.val <;>
    simp [captureFilingOf, exitCommandOf, Gate.isCurrent, exit_consistent, and_assoc]
  split <;> rename_i hc <;> simp [hc, exitWitnessOf]

end Writfold.Core.Conform
