/-!
# Folds over the union of several machines' records

Draft laws beside docs/rfcs/2026-12-26-many-writers-one-kb.md, plain Lean
(core only). They move to `proofs/Calculus/Union.lean` with the release
that has a proof run; until then no kernel is linked to them.

A clone holds records in the order they arrived, and a merge appends what
the other side has. Every fold here takes the records as a membership
predicate and nothing else, so it cannot read an order. `union_comm`,
`union_idem` and `union_grows` then say what a merge is to such a fold:
the same in either direction, the same when repeated, and never smaller.
The laws after them say what each fold may never answer.
-/
namespace Calculus.Union

/-! ## A merge, to a fold that reads membership -/

/-- Either order of a merge holds the same records. -/
theorem union_comm {α : Type} (a b : List α) :
    (fun x => x ∈ a ++ b) = (fun x => x ∈ b ++ a) := by
  funext x
  apply propext
  simp only [List.mem_append]
  exact Or.comm

/-- Merging the same records again changes nothing. -/
theorem union_idem {α : Type} (a : List α) :
    (fun x => x ∈ a ++ a) = (fun x => x ∈ a) := by
  funext x
  apply propext
  simp only [List.mem_append]
  exact ⟨fun h => h.elim id id, Or.inl⟩

/-- Nothing recorded is lost by a merge. -/
theorem union_grows {α : Type} (a b : List α) (x : α) (h : x ∈ a) : x ∈ a ++ b :=
  List.mem_append.mpr (Or.inl h)

/-! ## Steps: a step is done when some record says so, and counts once -/

/-- A `done` record: the step it closes. Its writer and its evidence are
in the file and are not read by this fold. -/
structure Done where
  step : Nat

/-- A step is done when some `done` record names it. -/
def StepDone (has : Done → Prop) (step : Nat) : Prop := ∃ d, has d ∧ d.step = step

/-- More records never undo a step. -/
theorem done_stays (has more : Done → Prop) (step : Nat)
    (h : ∀ d, has d → more d) : StepDone has step → StepDone more step :=
  fun ⟨d, hd, hs⟩ => ⟨d, h d hd, hs⟩

/-- Two records for one step are one step done: the steps counted are
picked from the plan's steps, never from the records. -/
theorem done_counts_once (steps : List Nat) (isDone : Nat → Bool) :
    (steps.filter isDone).length ≤ steps.length :=
  List.length_filter_le isDone steps

/-! ## The gate: the receipts nothing later answered decide, the worst of them -/

/-- What a receipt records. -/
inductive Out where
  | pass
  | unknown
  | fail
  deriving DecidableEq

/-- A receipt about the present bytes: its place in the order and its
outcome. `seq` is one more than the highest the writer had seen. -/
structure Receipt where
  seq : Nat
  out : Out

/-- A receipt that no receipt is later than. Two machines that did not
see each other's receipt both have one. -/
def Top (has : Receipt → Prop) (r : Receipt) : Prop := has r ∧ ∀ q, has q → q.seq ≤ r.seq

/-- The gate is failed when a deciding receipt failed. -/
def GateFailed (has : Receipt → Prop) : Prop := ∃ r, Top has r ∧ r.out = Out.fail

/-- The gate is passed when there is a deciding receipt and all of them passed. -/
def GatePassed (has : Receipt → Prop) : Prop :=
  (∃ r, Top has r) ∧ ∀ r, Top has r → r.out = Out.pass

/-- A failure that nothing later answered is never hidden by another
machine's pass. -/
theorem fail_not_hidden (has : Receipt → Prop) : GateFailed has → ¬ GatePassed has := by
  intro ⟨r, hr, hf⟩ ⟨_, hall⟩
  have hp := hall r hr
  rw [hf] at hp
  exact Out.noConfusion hp

/-- A receipt written after its writer saw every other one is the only
one that decides: a later run answers an earlier failure. -/
theorem later_decides (has : Receipt → Prop) (r : Receipt)
    (h : ∀ q, has q → q.seq < r.seq) :
    Top (fun x => has x ∨ x = r) r ∧ ∀ q, Top (fun x => has x ∨ x = r) q → q = r := by
  refine ⟨⟨Or.inr rfl, ?_⟩, ?_⟩
  · intro q hq
    cases hq with
    | inl hq => exact Nat.le_of_lt (h q hq)
    | inr hq => rw [hq]; exact Nat.le_refl _
  · intro q ⟨hq, hmax⟩
    cases hq with
    | inr hq => exact hq
    | inl hq =>
      have h1 := h q hq
      have h2 := hmax r (Or.inr rfl)
      exact absurd h1 (Nat.not_lt.mpr h2)

/-! ## The run's state: the changes nothing saw decide, and a close covers what it saw -/

/-- A change of a run's state: closed or opened, and the records and
changes its writer had when it made it. -/
structure Change where
  id : Nat
  closes : Bool
  saw : Nat → Prop

/-- A change no other change saw. -/
def Head (has : Change → Prop) (c : Change) : Prop := has c ∧ ∀ d, has d → ¬ d.saw c.id

/-- Open: no change at all, or a deciding change that opens. -/
def RunOpen (has : Change → Prop) : Prop :=
  (¬ ∃ c, has c) ∨ ∃ c, Head has c ∧ c.closes = false

/-- Closed: some change decides, every deciding change closes, and every
record of the run was seen by a deciding close. -/
def RunClosed (has : Change → Prop) (record : Nat → Prop) : Prop :=
  (∃ c, Head has c) ∧ (∀ c, Head has c → c.closes = true) ∧
    ∀ i, record i → ∃ c, Head has c ∧ c.saw i

/-- A run is never both. -/
theorem closed_not_open (has : Change → Prop) (record : Nat → Prop) :
    RunClosed has record → ¬ RunOpen has := by
  intro ⟨⟨c, hc⟩, hall, _⟩ hopen
  cases hopen with
  | inl hnone => exact hnone ⟨c, hc.1⟩
  | inr hsome =>
    obtain ⟨d, hd, hf⟩ := hsome
    have ht := hall d hd
    rw [hf] at ht
    exact Bool.noConfusion ht

/-- A record no close saw keeps the run from reading closed: a run closed
on one machine while another went on is not closed over that work. -/
theorem unseen_record_not_closed (has : Change → Prop) (record : Nat → Prop) (i : Nat)
    (hi : record i) (hunseen : ∀ c, has c → ¬ c.saw i) : ¬ RunClosed has record := by
  intro ⟨_, _, hcov⟩
  obtain ⟨c, hc, hs⟩ := hcov i hi
  exact hunseen c hc.1 hs

/-- An opening nothing saw opens the run, whatever closes arrived beside it. -/
theorem unseen_opening_opens (has : Change → Prop) (c : Change)
    (hc : has c) (ho : c.closes = false) (hunseen : ∀ d, has d → ¬ d.saw c.id) : RunOpen has :=
  Or.inr ⟨c, ⟨hc, hunseen⟩, ho⟩

/-! ## Claims: a call has a record or has none -/

/-- The record a curator made of a call. -/
structure Made where
  call : Nat

/-- A call is recorded when some record is of it; how often it was
proposed, and by whom, does not enter. -/
def Recorded (has : Made → Prop) (call : Nat) : Prop := ∃ m, has m ∧ m.call = call

/-- More records never withdraw a call's record. -/
theorem recorded_stays (has more : Made → Prop) (call : Nat)
    (h : ∀ m, has m → more m) : Recorded has call → Recorded more call :=
  fun ⟨m, hm, hc⟩ => ⟨m, h m hm, hc⟩

end Calculus.Union
