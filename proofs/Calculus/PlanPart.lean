/-! # Plan parts (#1812)

A policy pin is published before the splice files it covers (`covers`).
If the writer stops before every covered splice lands, the plan on disk is
a **part** of an unfinished write, never whole and never complete.
-/

namespace Calculus.PlanPart

/-- Whether every splice covered by every pin is present on disk. -/
inductive Whole where
  | whole
  | part
  deriving DecidableEq

/-- Summary word of a plan (matching `writfold_core::policy::Summary`). -/
inductive Outcome where
  | noPlan
  | incomplete
  | closedIncomplete
  | policyMoved
  | completeStale
  | completeWithExceptions
  | complete
  deriving DecidableEq

/-- A plan is whole iff every covered splice is present. -/
def whole (covered : List Bool) : Whole :=
  if covered.all id then .whole else .part

/-- Work (`plan advance`, `plan skip`, unrelated `plan use`) is admitted
only on a whole plan. -/
def admitsWork : Whole → Bool
  | .whole => true
  | .part => false

/-- Plan summary guarded by plan completeness: a whole plan keeps its
summary, while a part is never complete. -/
def summaryOver (w : Whole) (base : Outcome) (runClosed : Bool) : Outcome :=
  match w with
  | .whole => base
  | .part => if runClosed then .closedIncomplete else .incomplete

/-- Any missing covered splice makes the plan a part. -/
theorem missing_makes_part (covered : List Bool) (h : ∃ b ∈ covered, b = false) :
    whole covered = .part := by
  rcases h with ⟨b, hb, rfl⟩
  unfold whole
  have : covered.all id = false := by
    rw [List.all_eq_false]
    exact ⟨false, hb, by simp⟩
  simp [this]

/-- When every covered splice is present, the plan is whole. -/
theorem all_present_is_whole (covered : List Bool) (h : ∀ b ∈ covered, b = true) :
    whole covered = .whole := by
  unfold whole
  have : covered.all id = true := by
    rw [List.all_eq_true]
    intro b hb
    simpa using h b hb
  simp [this]

/-- A plan part refuses work (`advance`, `skip`, unrelated `use`). -/
theorem part_refuses_work (covered : List Bool) (h : whole covered = .part) :
    admitsWork (whole covered) = false := by
  simp [h, admitsWork]

/-- A whole plan admits work. -/
theorem whole_admits_work (covered : List Bool) (h : whole covered = .whole) :
    admitsWork (whole covered) = true := by
  simp [h, admitsWork]

/-- A plan read from a part is never `complete`, `complete-with-exceptions`,
or `complete-stale`. -/
theorem part_never_complete (covered : List Bool) (base : Outcome) (runClosed : Bool)
    (h : whole covered = .part) :
    summaryOver (whole covered) base runClosed ≠ .complete ∧
    summaryOver (whole covered) base runClosed ≠ .completeWithExceptions ∧
    summaryOver (whole covered) base runClosed ≠ .completeStale := by
  cases runClosed <;> simp [h, summaryOver]

/-- A whole plan keeps its underlying summary unchanged. -/
theorem whole_keeps_summary (covered : List Bool) (base : Outcome) (runClosed : Bool)
    (h : whole covered = .whole) :
    summaryOver (whole covered) base runClosed = base := by
  simp [h, summaryOver]

end Calculus.PlanPart
