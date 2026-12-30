import Calculus.Provenance
import Extracted.WritfoldCore.Provenance

/-!
# Line provenance conformance (#1405)

Every pure decision kernel in `writfold_core::provenance` implements
`Calculus.Provenance` for every input.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def provenanceAttributionOf : provenance.Attribution → Calculus.Provenance.Attribution
  | .Current => .current
  | .MovedByContent => .movedByContent
  | .MovedByHop => .movedByHop
  | .Unrecorded => .unrecorded
  | .StaleIndex => .staleIndex

theorem provenance_hunk_covers_implements (start endLine line : U32) :
    provenance.hunk_covers start endLine line ⦃ b =>
      b = Calculus.Provenance.hunkCovers start.val endLine.val line.val ⦄ := by
  unfold provenance.hunk_covers Calculus.Provenance.hunkCovers
  by_cases h1 : start >= 1#u32
  · have h1v : start.val ≥ 1 := by scalar_tac
    simp only [h1, ite_true]
    by_cases h2 : line >= start
    · have h2v : line.val ≥ start.val := by scalar_tac
      simp only [h2, ite_true, WP.spec_ok]
      by_cases h3 : line <= endLine
      · have h3v : line.val ≤ endLine.val := by scalar_tac
        have hall : start.val ≥ 1 ∧ line.val ≥ start.val ∧ line.val ≤ endLine.val := ⟨h1v, h2v, h3v⟩
        simp [h3, hall]
      · have h3v : ¬ line.val ≤ endLine.val := by scalar_tac
        have hnot : ¬ (start.val ≥ 1 ∧ line.val ≥ start.val ∧ line.val ≤ endLine.val) := by omega
        simp [h3, hnot]
    · have h2v : ¬ line.val ≥ start.val := by scalar_tac
      have hnot : ¬ (start.val ≥ 1 ∧ line.val ≥ start.val ∧ line.val ≤ endLine.val) := by omega
      simp [h2, hnot, WP.spec_ok]
  · have h1v : ¬ start.val ≥ 1 := by scalar_tac
    have hnot : ¬ (start.val ≥ 1 ∧ line.val ≥ start.val ∧ line.val ≤ endLine.val) := by omega
    simp [h1, hnot, WP.spec_ok]

theorem provenance_attribution_status_implements
    (commitMatches contentMatches hasHop indexStale : Bool) :
    provenance.attribution_status commitMatches contentMatches hasHop indexStale ⦃ a =>
      provenanceAttributionOf a =
        Calculus.Provenance.attributionStatus commitMatches contentMatches hasHop indexStale ⦄ := by
  unfold provenance.attribution_status Calculus.Provenance.attributionStatus
  cases indexStale <;> cases commitMatches <;> cases contentMatches <;> cases hasHop <;>
    simp [WP.spec_ok, provenanceAttributionOf]

theorem provenance_known_author_implements (status : provenance.Attribution) :
    provenance.known_author status ⦃ b =>
      b = Calculus.Provenance.knownAuthor (provenanceAttributionOf status) ⦄ := by
  unfold provenance.known_author Calculus.Provenance.knownAuthor
  cases status <;> simp [WP.spec_ok, provenanceAttributionOf]

end Writfold.Core.Conform
