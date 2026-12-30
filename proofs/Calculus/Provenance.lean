import Calculus.Word
/-!
# Line provenance join (`kb why PATH:LINE`, #1405)

Pure specification for commit-seal line provenance (RFC `2026-12-30-why-path-line`, #1405):

- **Hunk coverage (`hunkCovers`):**
  - A recorded 1-based inclusive hunk range `[start, end]` covers `line` iff
    `1 ≤ start ∧ start ≤ line ∧ line ≤ end` (`covers_within_bounds`).
  - Line 0 is never covered (`zero_line_never_covered`), and an inverted range
    (`end < start`) covers nothing (`empty_range_covers_nothing`).
- **Attribution status (`attributionStatus`):**
  - A stale index always yields `staleIndex` (`stale_index_wins`).
  - A moved attribution names either a preserved-content match or a recorded
    commit-stand-in hop (`moved_names_hop_or_content`).
  - `unrecorded` holds iff the index is fresh and neither commit, content, nor
    hop matched (`unrecorded_only_when_no_match`).
- **Author witness (`knownAuthor`):**
  - An unrecorded line never claims a person or recorded author wrote it
    (`unrecorded_never_claims_person`), and a stale index never claims a
    known author (`stale_never_claims_known`).
-/
namespace Calculus.Provenance

/-- Result of joining a blamed line against indexed provenance records. -/
inductive Attribution where
  | current
  | movedByContent
  | movedByHop
  | unrecorded
  | staleIndex
  deriving DecidableEq

/-- Whether a 1-based inclusive hunk range `[start, end]` covers `line`. -/
def hunkCovers (start endLine line : Nat) : Bool :=
  decide (start ≥ 1 ∧ line ≥ start ∧ line ≤ endLine)

/-- A hunk covers `line` iff `start ≥ 1`, `start ≤ line`, and `line ≤ endLine`. -/
theorem covers_within_bounds (start endLine line : Nat) :
    hunkCovers start endLine line = true ↔ start ≥ 1 ∧ start ≤ line ∧ line ≤ endLine := by
  unfold hunkCovers
  simp only [decide_eq_true_eq, ge_iff_le]

/-- Line 0 is never covered by any 1-based hunk range. -/
theorem zero_line_never_covered (start endLine : Nat) :
    hunkCovers start endLine 0 = false := by
  unfold hunkCovers
  simp only [decide_eq_false_iff_not]
  omega

/-- An inverted range (`endLine < start`) covers no line. -/
theorem empty_range_covers_nothing (start endLine line : Nat) (h : endLine < start) :
    hunkCovers start endLine line = false := by
  unfold hunkCovers
  simp only [decide_eq_false_iff_not]
  omega

/-- Classify line provenance from exact commit match, content-digest match,
recorded commit-stand-in hop, and index staleness. -/
def attributionStatus (commitMatches contentMatches hasHop indexStale : Bool) : Attribution :=
  if indexStale then .staleIndex
  else if commitMatches then .current
  else if contentMatches then .movedByContent
  else if hasHop then .movedByHop
  else .unrecorded

/-- A stale index always yields `staleIndex`. -/
theorem stale_index_wins (cm bm hh : Bool) :
    attributionStatus cm bm hh true = .staleIndex := rfl

/-- A moved attribution requires the corresponding content-digest or hop witness. -/
theorem moved_names_hop_or_content (cm bm hh stale : Bool) :
    (attributionStatus cm bm hh stale = .movedByContent → bm = true) ∧
    (attributionStatus cm bm hh stale = .movedByHop → hh = true) := by
  cases stale <;> cases cm <;> cases bm <;> cases hh <;> simp [attributionStatus]

/-- `unrecorded` holds iff the index is fresh and no provenance source matched. -/
theorem unrecorded_only_when_no_match (cm bm hh stale : Bool) :
    attributionStatus cm bm hh stale = .unrecorded ↔
      stale = false ∧ cm = false ∧ bm = false ∧ hh = false := by
  cases stale <;> cases cm <;> cases bm <;> cases hh <;> simp [attributionStatus]

/-- Whether an attribution status carries a witnessed provenance record. -/
def knownAuthor : Attribution → Bool
  | .current | .movedByContent | .movedByHop => true
  | .unrecorded | .staleIndex => false

/-- An unrecorded line never claims a person or recorded author wrote it. -/
theorem unrecorded_never_claims_person :
    knownAuthor .unrecorded = false := rfl

/-- A stale index never claims a known author. -/
theorem stale_never_claims_known :
    knownAuthor .staleIndex = false := rfl

end Calculus.Provenance
