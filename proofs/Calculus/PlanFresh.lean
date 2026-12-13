import Calculus.Account
/-!
# The plan's standing at a guard (#377; law U over the run's done steps)

For each done step not superseded by a newer round, a known failure is
`(.judged, .no)`, even beside a doubt. Otherwise an incomplete read is
`(.remainder, .unknown)` and a held step is `(.judged, .yes)`. The order
and the number of held steps disappear in `plan_fresh_counts`.
-/
namespace Calculus

/-- The account reconstructed from counts, omitting held steps. A plan
that was not read is one member left over, not an empty universe. -/
def doneSteps (read : Bool) (stale unread : Nat) : List (Member × Tri) :=
  if read then
    List.replicate stale (Member.judged, Tri.no) ++ List.replicate unread (Member.remainder, Tri.unknown)
  else [(Member.remainder, Tri.unknown)]

/-- `plan.fresh`: law U over the done steps, the empty universe allowed. -/
def planFresh (read : Bool) (stale unread : Nat) : Tri :=
  universal true (doneSteps read stale unread)

/-- A read plan with nothing done (including a known absent plan) is fresh. -/
theorem empty_plan_fresh : planFresh true 0 0 = .yes := by
  simp [planFresh, universal, doneSteps, judgedOf, whole, remainder, Tri.all]

/-- A stale done step is a witness: over a read plan the word is `no`,
whatever did not read. -/
theorem stale_step_witness (stale unread : Nat) (h : 0 < stale) :
    planFresh true stale unread = .no := by
  unfold planFresh
  apply universal_no_of_witness
  obtain ⟨k, rfl⟩ : ∃ k, stale = k + 1 := ⟨stale - 1, by omega⟩
  simp [doneSteps, judgedOf, List.replicate_succ, List.filterMap_append]

/-- With no stale step, a step whose records did not read leaves the word
unknown: never fresh, never `no`. -/
theorem unread_only_unknown (unread : Nat) (h : 0 < unread) :
    planFresh true 0 unread = .unknown := by
  obtain ⟨k, rfl⟩ : ∃ k, unread = k + 1 := ⟨unread - 1, by omega⟩
  simp [planFresh, universal, doneSteps, judgedOf, whole, remainder, List.replicate_succ]

/-- A plan that was not read is unknown regardless of the counts. -/
theorem unread_plan_unknown (stale unread : Nat) :
    planFresh false stale unread = .unknown := by
  simp [planFresh, universal, doneSteps, judgedOf, whole, remainder]

/-- Reducing any read account to counts of failures and remainders preserves
law U. Doubts belong to the remainder, never among the judged answers. -/
theorem plan_fresh_counts (ms : List (Member × Tri)) (ht : Tri.unknown ∉ judgedOf ms) :
    universal true ms = planFresh true ((judgedOf ms).count .no) (remainder (ms.map (·.1))) := by
  by_cases hn : Tri.no ∈ judgedOf ms
  · have hp : 0 < (judgedOf ms).count .no := List.count_pos_iff.mpr hn
    rw [universal_no_of_witness true ms hn, stale_step_witness _ _ hp]
  have hz : (judgedOf ms).count .no = 0 := by
    by_cases hp : 0 < (judgedOf ms).count .no
    · exact absurd (List.count_pos_iff.mp hp) hn
    · omega
  rw [hz]
  have hall : ∀ t ∈ judgedOf ms, t = .yes := by
    intro t h
    cases t with
    | yes => rfl
    | no => exact absurd h hn
    | unknown => exact absurd h ht
  have hy (hw : whole (ms.map (·.1)) = true) : universal true ms = .yes :=
    (universal_yes_iff true ms).mpr ⟨hw, hall, Or.inl rfl⟩
  by_cases hu : Member.remainder ∈ ms.map (·.1)
  · have hp : 0 < remainder (ms.map (·.1)) := by
      unfold remainder
      exact List.countP_pos_iff.mpr ⟨Member.remainder, hu, by simp⟩
    rw [unread_only_unknown _ hp]
    cases hw : whole (ms.map (·.1)) with
    | false => simp [universal, hn, hw]
    | true => exact absurd (hy hw) (remainder_never_whole true ms hu)
  · have hw := (whole_iff_no_remainder _).mpr hu
    rw [hy hw]
    simp only [whole, beq_iff_eq] at hw
    rw [hw, empty_plan_fresh]

end Calculus
