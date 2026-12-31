/-!
# Verdict stamp re-check before performer start (#1741,
docs/rfcs/2026-12-26-harness-calculus.md)

A verdict carries the identity of the cells it read at judgement time.
Before a performer starts, the host compares every cell the verdict read:
the performer starts only while every read cell holds the identity it had
at judgement, otherwise the call is judged again (`rejudge`), never
started on a stale pass. A person's approval holds only while what they
were shown has not moved and they have not revoked it.
-/
namespace Calculus.Verdict

/-- What the engine must do at a performer's start after comparing what the
verdict read. -/
inductive VerdictAction where
  | start
  | rejudge
  deriving DecidableEq, Repr

/-- One cell identity recorded at judgement and compared at start. -/
structure ReadStamp where
  atJudgement : Nat
  atStart : Nat
  deriving DecidableEq, Repr

/-- Whether one cell the verdict read still holds the digest or generation
it had at judgement time. -/
def cellUnchanged (atJudgement atStart : Nat) : Bool :=
  decide (atJudgement = atStart)

/-- Whether every cell the verdict read is unchanged at start. -/
def allUnchanged : List ReadStamp → Bool
  | [] => true
  | s :: rest => cellUnchanged s.atJudgement s.atStart && allUnchanged rest

/-- Decide whether the performer may start or the call must be judged again
given whether any read cell changed. -/
def recheck (changedReadCells : Bool) : VerdictAction :=
  if changedReadCells then .rejudge else .start

/-- Compare all cells a verdict read and return `start` only while every
one is unchanged, else `rejudge`. -/
def checkStamps (stamps : List ReadStamp) : VerdictAction :=
  recheck (!allUnchanged stamps)

/-- Whether an operator's prior approval still holds at start: void only
when what they were shown moved or they revoked it. -/
def approvalHolds (shownChanged revoked : Bool) : Bool :=
  !shownChanged && !revoked

/-! ## Laws -/

/-- One read cell is unchanged iff its identity at start equals its
identity at judgement. -/
theorem cell_unchanged_iff (atJudgement atStart : Nat) :
    cellUnchanged atJudgement atStart = true ↔ atJudgement = atStart := by
  simp [cellUnchanged]

/-- Every cell the verdict read is unchanged iff every stamp matches. -/
theorem all_unchanged_iff (stamps : List ReadStamp) :
    allUnchanged stamps = true ↔ ∀ s ∈ stamps, s.atJudgement = s.atStart := by
  induction stamps with
  | nil => simp [allUnchanged]
  | cons s rest ih =>
    simp [allUnchanged, cell_unchanged_iff, ih]

/-- A performer starts only while no cell the verdict read has moved. -/
theorem start_only_while_unchanged (changed : Bool) :
    recheck changed = .start ↔ changed = false := by
  cases changed <;> simp [recheck]

/-- Any moved cell among the verdict's reads triggers re-judgement, never
a start on the stale pass. -/
theorem changed_triggers_rejudge :
    recheck true = .rejudge := rfl

/-- Checking a verdict's read stamps starts the performer iff every cell
the verdict read is unchanged. -/
theorem check_stamps_start_iff (stamps : List ReadStamp) :
    checkStamps stamps = .start ↔ ∀ s ∈ stamps, s.atJudgement = s.atStart := by
  simp only [checkStamps, start_only_while_unchanged, Bool.not_eq_false', all_unchanged_iff]

/-- If any cell the verdict read moved between judgement and start,
`checkStamps` returns `rejudge`. -/
theorem check_stamps_moved_rejudges (stamps : List ReadStamp) (s : ReadStamp)
    (hs : s ∈ stamps) (hm : s.atJudgement ≠ s.atStart) :
    checkStamps stamps = .rejudge := by
  unfold checkStamps recheck
  have hfalse : allUnchanged stamps = false := by
    cases h : allUnchanged stamps with
    | false => rfl
    | true => exact absurd ((all_unchanged_iff stamps).mp h s hs) hm
  simp [hfalse]

/-- An operator's approval holds iff neither what they were shown moved
nor they revoked it. -/
theorem approval_holds_iff (shownChanged revoked : Bool) :
    approvalHolds shownChanged revoked = true ↔ shownChanged = false ∧ revoked = false := by
  cases shownChanged <;> cases revoked <;> simp [approvalHolds]

/-- Revoking an approval before start voids it immediately. -/
theorem revoked_voids_approval (shownChanged : Bool) :
    approvalHolds shownChanged true = false := by
  cases shownChanged <;> rfl

/-- Moving what the person was shown voids their approval. -/
theorem moved_shown_voids_approval (revoked : Bool) :
    approvalHolds true revoked = false := by
  cases revoked <;> rfl

end Calculus.Verdict
