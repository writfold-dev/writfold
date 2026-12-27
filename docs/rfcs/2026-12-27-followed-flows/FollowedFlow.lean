/-! A flow as obligations over a trace: the laws that Writfold's proofs do not hold yet.
Draft beside `../2026-12-27-followed-flows.md`. Core Lean 4.35 only, no `sorry`.
Checked by `sh check.sh lean`.
The laws that exist (`admit_pass_iff`, `more_never_admits`, `unknown_never_passes`,
`stale_load_never_meets`, `flow_adds_no_pass`, `stop_bounded`) are restated here only as far
as the new one, `no_deadlock`, needs them. -/
namespace FollowedFlow

/-- An event of the trace, newest first. A step is a number; a larger number is a later
step. `did s`: the host reported step `s` at the bytes of now. `moved s`: what step `s` is
about changed (a guideline was edited, the state moved on). `cut`: the window closes
(a compaction, or a new prompt for an obligation that is owed since the prompt). -/
inductive Ev where
  | did (step : Nat)
  | moved (step : Nat)
  | cut
  deriving DecidableEq, Repr

abbrev Trace := List Ev

/-- Step `s` holds: a report of it is found before any change of its subject and before
the window's edge. -/
def holds (s : Nat) : Trace → Bool
  | [] => false
  | .did t :: r => t == s || holds s r
  | .moved t :: r => t != s && holds s r
  | .cut :: _ => false

/-- The guard at an effect that owes `owes`. -/
def guard (owes : List Nat) (τ : Trace) : Bool := owes.all (fun s => holds s τ)

/-- L1. An effect passes exactly when every obligation holds at that moment. -/
theorem guard_pass_iff (owes : List Nat) (τ : Trace) :
    guard owes τ = true ↔ ∀ s ∈ owes, holds s τ = true := by
  simp [guard]

/-- L2. Flows compose by putting their rows together, and more rows never let more through.
Entering a flow is adding rows, so an entry only narrows. -/
theorem more_never_passes (a b : List Nat) (τ : Trace) :
    guard (a ++ b) τ = true → guard a τ = true := by
  simp only [guard_pass_iff]
  intro h s hs
  exact h s (List.mem_append_left b hs)

/-- L3. A stale step does not count. -/
theorem stale_never_counts (s : Nat) (τ : Trace) : holds s (.moved s :: τ) = false := by
  simp [holds]

/-- L3'. Nothing from before the window's edge counts: a narrower window never lets more
through. -/
theorem cut_forgets (s : Nat) (τ : Trace) : holds s (.cut :: τ) = false := rfl

theorem did_keeps (s t : Nat) (τ : Trace) (h : holds s τ = true) :
    holds s (.did t :: τ) = true := by
  simp [holds, h]

theorem did_meets (s : Nat) (τ : Trace) : holds s (.did s :: τ) = true := by
  simp [holds]

/-- A plan of steps, each admitted at its own moment: step `s` is itself an effect, guarded
by `rows s`. -/
def admitted (rows : Nat → List Nat) : List Nat → Trace → Bool
  | [], _ => true
  | s :: rest, τ => guard (rows s) τ && admitted rows rest (.did s :: τ)

/-- The trace after a plan. -/
def after : List Nat → Trace → Trace
  | [], τ => τ
  | s :: rest, τ => after rest (.did s :: τ)

theorem admitted_snoc (rows : Nat → List Nat) (plan : List Nat) (n : Nat) (τ : Trace) :
    admitted rows (plan ++ [n]) τ = (admitted rows plan τ && guard (rows n) (after plan τ)) := by
  induction plan generalizing τ with
  | nil => simp [admitted, after]
  | cons s rest ih => simp [admitted, after, ih, Bool.and_assoc]

theorem after_snoc (plan : List Nat) (n : Nat) (τ : Trace) :
    after (plan ++ [n]) τ = .did n :: after plan τ := by
  induction plan generalizing τ with
  | nil => rfl
  | cons s rest ih => simp [after, ih]

theorem prefix_reachable (rows : Nat → List Nat) (h : ∀ s, ∀ t ∈ rows s, t < s)
    (n : Nat) (τ : Trace) :
    ∃ plan, plan.length = n ∧ admitted rows plan τ = true ∧
      ∀ t, t < n → holds t (after plan τ) = true := by
  induction n with
  | zero => exact ⟨[], rfl, rfl, fun t ht => absurd ht (Nat.not_lt_zero t)⟩
  | succ n ih =>
    obtain ⟨plan, hlen, hadm, hall⟩ := ih
    refine ⟨plan ++ [n], by simp [hlen], ?_, ?_⟩
    · rw [admitted_snoc, hadm, Bool.true_and, guard_pass_iff]
      intro t ht
      exact hall t (h n t ht)
    · intro t ht
      rw [after_snoc]
      cases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ ht) with
      | inl hlt => exact did_keeps t n _ (hall t hlt)
      | inr heq => subst heq; exact did_meets t _

/-- L5, new. No deadlock: when every step owes only earlier steps, then from ANY trace
(stale, cut, empty) there is a plan of at most `s` steps, each admitted when it is made,
after which the effect `s` passes. So a refusal can always name a next step that will
itself not be refused. The premises are what a lint has to check: the "owes" relation has
no cycle, counting what each step itself does as an effect (`rows t` guards step `t`); no
step is a `moved` of another; and no `cut` falls inside the plan (the texts one write owes
live must fit what a compaction keeps). It does not say that a step succeeds. -/
theorem no_deadlock (rows : Nat → List Nat) (h : ∀ s, ∀ t ∈ rows s, t < s)
    (s : Nat) (τ : Trace) :
    ∃ plan, plan.length = s ∧ admitted rows plan τ = true ∧
      guard (rows s) (after plan τ) = true := by
  obtain ⟨plan, hlen, hadm, hall⟩ := prefix_reachable rows h s τ
  exact ⟨plan, hlen, hadm, (guard_pass_iff _ _).mpr (fun t ht => hall t (h s t ht))⟩

/-- The premise is needed: two steps that owe each other. Neither can be made first. -/
def cyc : Nat → List Nat
  | 1 => [2]
  | 2 => [1]
  | _ => []

example : admitted cyc [1] [] = false ∧ admitted cyc [2] [] = false ∧
    admitted cyc [3, 1] [] = false := by decide

/-- A step was reached: the host recorded it on the run when it saw the witness. That is
history: neither a cut nor a later change of the step's subject undoes it. -/
def reached (s : Nat) : Trace → Bool
  | [] => false
  | .did t :: r => t == s || reached s r
  | _ :: r => reached s r

/-- A recorded step stands: it was reached and its subject has not changed since. A cut
does not touch it. (Carbon, round 2: a commit that trusted `reached` alone would take
bytes changed after the check.) -/
def stands (s : Nat) : Trace → Bool
  | [] => false
  | .did t :: r => t == s || stands s r
  | .moved t :: r => t != s && stands s r
  | .cut :: r => stands s r

/-- The guard of a durable act (a commit, a push): it owes steps that stand. -/
def guardD (owes : List Nat) (τ : Trace) : Bool := owes.all (fun s => stands s τ)

/-- Done is history: no later event undoes a reached step. -/
theorem reached_is_history (s : Nat) (e : Ev) (τ : Trace) (h : reached s τ = true) :
    reached s (e :: τ) = true := by
  cases e <;> simp [reached, h]

/-- What holds now was reached: the live reading is the narrower one. -/
theorem live_was_reached (s : Nat) (τ : Trace) (h : holds s τ = true) : reached s τ = true := by
  induction τ with
  | nil => simp [holds] at h
  | cons e r ih =>
    cases e with
    | did t =>
      simp only [holds, Bool.or_eq_true] at h
      simp only [reached, Bool.or_eq_true]
      exact h.elim Or.inl (fun hr => Or.inr (ih hr))
    | moved t =>
      simp only [holds, Bool.and_eq_true] at h
      simpa [reached] using ih h.2
    | cut => simp [holds] at h

/-- L9. A cut never changes the verdict of an act that owes recorded steps only: a
compaction before the commit does not make the agent load everything again. -/
theorem cut_never_turns_durable (owes : List Nat) (τ : Trace) :
    guardD owes (.cut :: τ) = guardD owes τ := by
  simp [guardD, stands]

/-- L9'. A change of the step's subject does: the check is owed again. -/
theorem moved_turns_durable (s : Nat) (τ : Trace) : stands s (.moved s :: τ) = false := by
  simp [stands]

/-- History is not enough for a commit: checked, then changed. -/
example : reached 5 [.moved 5, .did 5] = true ∧ stands 5 [.moved 5, .did 5] = false := by decide

/-- A person's waiver names obligations; the guard passes them and nothing else. -/
def guardW (owes waived : List Nat) (τ : Trace) : Bool :=
  owes.all (fun s => waived.contains s || holds s τ)

/-- L6. With no waiver the guard is the guard. -/
theorem no_waiver_is_guard (owes : List Nat) (τ : Trace) : guardW owes [] τ = guard owes τ := by
  simp [guardW, guard]

/-- L6'. A pass on a waiver accounts for itself: each obligation held or was named. -/
theorem waiver_names_what_it_passes (owes waived : List Nat) (τ : Trace)
    (h : guardW owes waived τ = true) : ∀ s ∈ owes, holds s τ = true ∨ s ∈ waived := by
  intro s hs
  have := (List.all_eq_true.mp h) s hs
  simp at this
  cases this with
  | inl hw => exact Or.inr hw
  | inr hh => exact Or.inl hh

end FollowedFlow
