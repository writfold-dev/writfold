/-!
# A run without a plan: the draft laws of `plan.set`
(docs/rfcs/2026-12-26-a-run-without-a-plan.md)

A draft. It checks alone, with Lean's core and nothing else, so that the
statements can be seen to be true before any kernel is written. When the
kernel lands this joins the guard's requirement laws in `proofs/Calculus`
over `crates/writfold-core/src/guard/require.rs`.

Two things:

1. `planSet`: the requirement that a run has a plan, optionally one set
   from a named template. `stepFact` is restated as it is in the Rust, so
   that what the two say side by side can be stated.
2. `planned`, `named`: the two facts as folds of a run's plan records,
   which are create-only, so that a met answer may be remembered.

The facts are inputs: whether there is a current run, whether its plan
folder read, which records it holds.
-/
namespace Calculus.PlanSet

/-! ## 1. The requirement -/

/-- A requirement's fact, as `guard::Fact`. -/
inductive Fact where
  | met | unmet | unknown
  deriving DecidableEq

/-- Whether the thing a requirement judges was looked at, as
`guard::require::Looked`. -/
inductive Looked where
  | no | failed | read
  deriving DecidableEq

/-- `plan.set`, `plan.set:<template>`. `named` is true when the word names
no template. -/
def planSet (looked : Looked) (planned named : Bool) : Fact :=
  match looked with
  | .no => .unmet      -- no current run
  | .failed => .unknown  -- the plan did not read
  | .read => if planned && named then .met else .unmet

/-- `step.met`, as `guard::require::step_fact` is today. -/
def stepFact (looked : Looked) (planned hasCurrent : Bool) (owed : Nat) : Fact :=
  match looked with
  | .no => .unmet
  | .failed => .unknown
  | .read => if !planned || !hasCurrent || owed == 0 then .met else .unmet

/-- Only `met` admits (`Tri.unknown_never_admits`). -/
def admits (f : Fact) : Bool := decide (f = .met)

/-- A rule passes when every requirement admits. -/
def passes (facts : List Fact) : Bool := facts.all admits

/-- `plan.set` is met exactly for a plan that read, exists and is of the
template asked for. -/
theorem plan_set_met_iff (l : Looked) (p n : Bool) :
    planSet l p n = .met ↔ l = .read ∧ p = true ∧ n = true := by
  cases l <;> cases p <;> cases n <;> decide

/-- No plan is never a plan. -/
theorem no_plan_never_set (l : Looked) (n : Bool) : planSet l false n ≠ .met := by
  cases l <;> cases n <;> decide

/-- No run is never a plan. -/
theorem no_run_never_set (p n : Bool) : planSet .no p n = .unmet := by
  rfl

/-- A plan that does not read is unknown, and only that is. -/
theorem unread_plan_never_set (l : Looked) (p n : Bool) :
    planSet l p n = .unknown ↔ l = .failed := by
  cases l <;> cases p <;> cases n <;> decide

/-- So an unread plan never admits. -/
theorem unread_never_admits (p n : Bool) : admits (planSet .failed p n) = false := by
  rfl

/-- The fact the RFC starts from: today a run without a plan meets
`step.met`, whatever it did. -/
theorem step_met_without_plan (h : Bool) (o : Nat) : stepFact .read false h o = .met := by
  simp [stepFact]

/-- Where `plan.set` is met, `step.met` is met only when the plan has no
current step or the step owes nothing: a step is never met for want of a
plan. -/
theorem planned_step_met (l : Looked) (p n h : Bool) (o : Nat)
    (hp : planSet l p n = .met) : stepFact l p h o = .met ↔ (h = false ∨ o = 0) := by
  have ⟨hl, hpt, _⟩ := (plan_set_met_iff l p n).mp hp
  subst hl; subst hpt
  cases h <;> simp [stepFact]

/-- A rule that requires both never passes a run without a plan. -/
theorem pair_needs_a_plan (l : Looked) (p n h : Bool) (o : Nat)
    (hp : passes [planSet l p n, stepFact l p h o] = true) : p = true := by
  cases p with
  | true => rfl
  | false =>
    cases l <;> cases n <;> simp_all [passes, admits, planSet]

/-! ## 2. The folds, and why a met answer may be remembered -/

/-- A record of a run's plan folder. A splice names its template and says
whether it is at the run's root. -/
inductive Event where
  | splice (root : Bool) (template : Nat)
  | done | skip | other
  deriving DecidableEq

/-- A record that sets or grows a plan. -/
def isSplice : Event → Bool
  | .splice _ _ => true
  | _ => false

/-- The run has a plan: some record is a splice. -/
def planned (es : List Event) : Bool := es.any isSplice

/-- The plan was set from this template: some record is a root splice of it. -/
def named (t : Nat) (es : List Event) : Bool := es.any (fun e => decide (e = .splice true t))

/-- There is a plan exactly when some record is a splice. -/
theorem planned_iff (es : List Event) : planned es = true ↔ ∃ r t, Event.splice r t ∈ es := by
  unfold planned
  rw [List.any_eq_true]
  constructor
  · intro ⟨x, hx, hs⟩
    cases x with
    | splice r t => exact ⟨r, t, hx⟩
    | done => simp [isSplice] at hs
    | skip => simp [isSplice] at hs
    | other => simp [isSplice] at hs
  · intro ⟨r, t, h⟩
    exact ⟨_, h, rfl⟩

/-- The plan is of a template exactly when a splice of it stands at the
run's root: a template spliced under a step does not make the plan its own. -/
theorem named_iff (t : Nat) (es : List Event) : named t es = true ↔ Event.splice true t ∈ es := by
  unfold named
  rw [List.any_eq_true]
  constructor
  · intro ⟨x, hx, hd⟩
    have : x = Event.splice true t := of_decide_eq_true hd
    exact this ▸ hx
  · intro h
    exact ⟨_, h, decide_eq_true rfl⟩

/-- A plan that is of a template is a plan. -/
theorem named_is_planned (t : Nat) (es : List Event) (h : named t es = true) : planned es = true :=
  (planned_iff es).mpr ⟨true, t, (named_iff t es).mp h⟩

/-- Plan records are create-only, so a run's records only grow; `planned`
never goes back. -/
theorem plan_set_monotone (es more : List Event) (h : planned es = true) :
    planned (es ++ more) = true := by
  unfold planned at *
  rw [List.any_append, h]
  rfl

/-- Nor does the template. -/
theorem named_monotone (t : Nat) (es more : List Event) (h : named t es = true) :
    named t (es ++ more) = true := by
  unfold named at *
  rw [List.any_append, h]
  rfl

/-- The order in which two clones' records are read does not matter. -/
theorem planned_any_order (a b : List Event) : planned (a ++ b) = planned (b ++ a) := by
  unfold planned
  rw [List.any_append, List.any_append, Bool.or_comm]

/-- So a site that saw `plan.set` met may answer met for the rest of the
session, as long as the plan still reads. -/
theorem met_stays_met (t : Nat) (es more : List Event)
    (h : planSet .read (planned es) (named t es) = .met) :
    planSet .read (planned (es ++ more)) (named t (es ++ more)) = .met := by
  have ⟨_, hp, hn⟩ := (plan_set_met_iff _ _ _).mp h
  have hp' := plan_set_monotone es more hp
  have hn' := named_monotone t es more hn
  simp [planSet, hp', hn']

/-! ## Instances: ground cases, so that a changed definition fails here too -/

example : planSet .read true true = .met := by decide
example : planSet .read false true = .unmet := by decide
example : planSet .read true false = .unmet := by decide
example : planSet .no true true = .unmet := by decide
example : planSet .failed true true = .unknown := by decide
example : passes [planSet .read false true, stepFact .read false true 2] = false := by decide
example : passes [planSet .read true true, stepFact .read true true 2] = false := by decide
example : passes [planSet .read true true, stepFact .read true true 0] = true := by decide
example : passes [planSet .failed true true, stepFact .read true true 0] = false := by decide
example : planned [] = false := by decide
example : planned [.done, .other] = false := by decide
example : planned [.other, .splice false 3] = true := by decide
example : named 3 [.other, .splice false 3] = false := by decide
example : named 3 [.splice true 3, .done] = true := by decide
example : named 4 [.splice true 3, .done] = false := by decide

end Calculus.PlanSet
