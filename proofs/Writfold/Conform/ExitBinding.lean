import Writfold.ExitBinding
import Writfold.Conform.Exits
import Calculus.ExitBinding
/-!
# Binding the recorded exit linked (#429)

Preserve the checked answer separately from the receipt outcome. Open and stale
are not checked answers, even though they are standings on this obligation.
-/
open Aeneas Aeneas.Std Result
open writfold_core writfold_core.exit_binding
open Writfold.Core.ExitBinding

namespace Writfold.Core.Conform

def exitBoundaryOf (x : ExpectedExit) : Calculus.ExitBoundary U8 :=
  ⟨x.run.val, x.parent.val, x.round.val, x.gate.val, x.closure.val, x.context.val⟩

def exitPinOf (x : ReferencePin) : Calculus.ExitPin U8 := ⟨x.reference.val, x.digest.val⟩

def exitCheckedOf : gate.Standing → Option Calculus.Tri
  | .Checked .Satisfied => some .yes
  | .Checked .Failed => some .no
  | .Checked .Unknown => some .unknown
  | _ => none

def exitSpliceOf (e : ExitEvent) : Calculus.ExitSplice U8 :=
  ⟨e.event_count.val, e.until_count.val, e.intact, exitBoundaryOf e.boundary, e.mechanical,
   exitCheckedOf e.standing, exitPinOf e.pin, e.repository.val, e.scope.val, e.definition.val⟩

def exitFilingOf (r : ExitReceipt) : Calculus.ExitFiling U8 :=
  ⟨r.candidate_count.val, r.intact, r.retained_intact, r.run.val, r.gate.val, r.mechanical,
   r.record_subject, r.cross_repo_scope, exitPinOf r.pin, r.repository.val, r.scope.val,
   r.definition.val, r.subject.val, r.inputs.map (·.val), outcomeTri r.outcome⟩

private theorem agreement (s : gate.Standing) (o : gate.Outcome) :
    agrees s o = true ↔ exitCheckedOf s = some (outcomeTri o) := by
  rcases s with st | _ | _ <;> cases o <;> try decide
  all_goals cases st <;> decide

private theorem key_eq (a b : U64) : a = b ↔ a.val = b.val :=
  ⟨fun h => congrArg (·.val) h, UScalar.eq_of_val_eq⟩

private theorem peer_consistent (x : ReferencePin) (peer : Option ReferencePin) :
    consistent x peer = Calculus.exitConsistent (exitPinOf x) (peer.map exitPinOf) := by
  rw [Bool.eq_iff_iff]
  cases peer <;> simp only [consistent, Calculus.exitConsistent, Option.map, exitPinOf,
    decide_eq_true_eq, key_eq]
  erw [decide_eq_true_eq]

set_option maxHeartbeats 2000000 in
theorem bind_exit_implements (want : Option ExpectedExit) (e : ExitEvent) (r : ExitReceipt)
    (peer : Option ReferencePin) :
    exit_binding.bind_exit want e r peer ⦃ o => o.map exitOf = Calculus.bindExit
      (want.map exitBoundaryOf) (exitSpliceOf e) (exitFilingOf r) (peer.map exitPinOf) ⦄ := by
  apply WP.spec_mono (bind_exit_spec want e r peer)
  intro o h; rw [h]
  cases want <;> cases hi : r.inputs <;>
    simp [observed, eligible, Calculus.bindExit, Calculus.exitAt, Calculus.exitChecked,
      Calculus.exitPinned, exitSpliceOf, exitBoundaryOf, exitFilingOf, exitPinOf, hi,
      agreement, peer_consistent, key_eq, and_assoc]
  split <;> simp [exitOf]

/-- Use both recorded pins, not the result of opening either filing, in the
composition with the existing comparison. -/
theorem compare_bound_exits (a b : Option ExpectedExit) (e f : ExitEvent) (r s : ExitReceipt) :
    (do let prior ← exit_binding.bind_exit a e r (some f.pin)
        let current ← exit_binding.bind_exit b f s (some e.pin)
        exits.compare prior current) ⦃ c => c.map comparisonOf = Calculus.compareExits
          (Calculus.bindExit (a.map exitBoundaryOf) (exitSpliceOf e) (exitFilingOf r)
            (some (exitPinOf f.pin)))
          (Calculus.bindExit (b.map exitBoundaryOf) (exitSpliceOf f) (exitFilingOf s)
            (some (exitPinOf e.pin))) ⦄ := by
  apply WP.spec_bind (bind_exit_implements _ _ _ _)
  intro prior hp
  apply WP.spec_bind (bind_exit_implements _ _ _ _)
  intro current hc
  apply WP.spec_mono (compare_implements prior current)
  intro c h; rw [h, hp, hc]; rfl

end Writfold.Core.Conform
