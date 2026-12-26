/-!
# A goal over the run's plan: the draft laws
(docs/rfcs/2026-12-26-a-goal-holds-the-session.md, the amendment "a goal
over the run's plan")

A draft. It checks alone, with Lean's core and nothing else. When the
kernel lands it becomes a part of `proofs/Calculus/Goal.lean` over
`crates/writfold-core/src/native/goal/plan.rs`.

Six decisions, each one total function:

1. `offer`: whether `/goal plan` may be stated at all, and whether the host
   can ever say that such a goal is reached. A run with no plan, a plan
   with no open step and a plan whose open steps name no check are never
   offered.
2. `verdict`: what the plan says at a stop, against the steps the operator
   approved. Only `complete` is a pass: every step done on passing checks,
   none skipped, attested or waived, nothing stale, the policy as pinned,
   and every approved step still in the plan. A step that names no gate is
   closed by the model's word; it counts only if the box named it, so the
   operator's approval covers it. One that comes later is an exception, as
   a skip is.
3. `reached`: the evidence the goal's kernel (`Goal.lean`, `reaches`) is
   given for a plan. The host ends a goal on nothing else.
4. `mayClaim`: whether the model's claim is put before the operator. Not
   while a step is open.
5. `told`: the place the model is told: the first open step, and where it
   stands in the list.
6. `gatesFact`: gates as a goal's check (`/goal gate:<id>`, `/goal gates`).
   Only a gate that stands `satisfied` counts: a statement and a waiver
   are words, and the model can file them.

Assumed, and said in the RFC: a step's `id` is its path, which names one
step of one template snapshot, so a path never comes to name another step;
`Close` is `writfold_core::policy::Close` as the plan's fold gives it;
`stale`, `moved`, `repinned` and `required` are the facts
`writfold_core::policy::summary` is given; `read` is true only when the
plan folded to one order.
-/
namespace Calculus.GoalPlan

/-! ## 1. A plan as the fold gives it -/

/-- How a step is closed (`writfold_core::policy::Close`). -/
inductive Close where
  | open
  /-- Done, and every gate passed a check (or the step names none). -/
  | passed
  /-- Done, on a statement. -/
  | attested
  /-- Done, on a waiver. -/
  | waived
  | skipped
  deriving DecidableEq

structure Step where
  /-- The step's path. -/
  id : Nat
  close : Close
  /-- The step names at least one gate. -/
  gated : Bool
  deriving DecidableEq

structure Plan where
  /-- The plan folded to one order. -/
  read : Bool
  /-- The run it is the plan of. -/
  run : Nat
  steps : List Step
  /-- Every required template is in the plan. -/
  required : Bool
  /-- The policy moved since the run pinned it. -/
  moved : Bool
  /-- A done step of the newest round no longer holds. -/
  stale : Bool
  /-- The run adopted a changed policy. -/
  repinned : Bool
  /-- The run is closed. -/
  ended : Bool
  deriving DecidableEq

/-- What the operator approved: the run, its steps, how many of them were
open, and the steps that name no gate, which the box named. -/
structure Snap where
  run : Nat
  ids : List Nat
  opens : Nat
  bare : List Nat
  deriving DecidableEq

/-- Every case is written out: no arm stands for "the rest". -/
def isOpen (s : Step) : Bool :=
  match s.close with
  | .open => true
  | .passed => false
  | .attested => false
  | .waived => false
  | .skipped => false

def isPassed (s : Step) : Bool :=
  match s.close with
  | .passed => true
  | .open => false
  | .attested => false
  | .waived => false
  | .skipped => false

def ids (p : Plan) : List Nat := p.steps.map (·.id)

/-- The current step: the first that is open. -/
def current (l : List Step) : Option Step := l.find? isOpen

/-- The steps the box names as having no check: every step of the plan
that names no gate, open or done. -/
def named (p : Plan) : List Nat := (p.steps.filter (fun st => !st.gated)).map (·.id)

def snap (p : Plan) : Snap := ⟨p.run, ids p, (p.steps.filter isOpen).length, named p⟩

/-- A step's close can rest on a check, or the operator approved that it
has none. -/
def covered (s : Snap) (st : Step) : Bool := st.gated || decide (st.id ∈ s.bare)

/-- A step that counts for the goal: done on passing checks, and covered. -/
def good (s : Snap) (st : Step) : Bool := isPassed st && covered s st

/-- Every step that was approved is still a step of the plan. -/
def kept (s : Snap) (p : Plan) : Bool := s.ids.all (fun i => decide (i ∈ ids p))

/-! ## 2. Whether a goal over the plan may be stated -/

inductive Offer where
  /-- The plan did not fold to one order. -/
  | unread
  | noPlan
  | runClosed
  /-- Every step is closed already. -/
  | nothingOpen
  /-- No open step names a check: the model's word alone would close them. -/
  | noCheck
  /-- A goal may be stated. `byHost`: the plan can still read complete, so
  the host can end the goal; otherwise only the operator's word will. -/
  | plan (byHost : Bool)
  deriving DecidableEq

def offer (p : Plan) : Offer :=
  if !p.read then .unread
  else if p.steps.isEmpty then .noPlan
  else if p.ended then .runClosed
  else if !p.steps.any isOpen then .nothingOpen
  else if !p.steps.any (fun s => isOpen s && s.gated) then .noCheck
  else .plan (!p.repinned && p.steps.all (fun s => isOpen s || isPassed s))

/-- The box is approved only if the plan is the one it showed. -/
def approve (shown now : Nat) : Bool := decide (shown = now)

/-! ## 3. What the plan says at a stop -/

inductive Verdict where
  /-- The plan was not read, or it is another run's. -/
  | unknown
  /-- A step that was approved is not in the plan. -/
  | changed
  /-- This step is open. -/
  | owed (id : Nat)
  /-- A required template is not in the plan. -/
  | missing
  | moved
  | stale
  /-- Every step is closed, and one of them not by a passing check, or by
  the model's word where the operator approved no such step. -/
  | exceptions
  | complete
  deriving DecidableEq

def verdict (s : Snap) (p : Plan) : Verdict :=
  if !p.read then .unknown
  else if p.run ≠ s.run then .unknown
  else if !kept s p then .changed
  else match current p.steps with
    | some st => .owed st.id
    | none =>
      if !p.required then .missing
      else if p.moved then .moved
      else if p.stale then .stale
      else if p.repinned || !p.steps.all (good s) then .exceptions
      else .complete

/-- Core's fact for the goal's requirement (`Goal.lean`, `Fact`). -/
inductive Fact where
  | met
  | unmet
  | unknown
  deriving DecidableEq

def fact : Verdict → Fact
  | .complete => .met
  | .unknown => .unknown
  | .changed => .unknown
  | .owed _ => .unmet
  | .missing => .unmet
  | .moved => .unmet
  | .stale => .unmet
  | .exceptions => .unmet

/-- What `Goal.lean`'s `reaches` is given for a plan: the fact is met, and a
step was open at the approval, so a done record was written after it. -/
def reached (s : Snap) (p : Plan) : Bool :=
  decide (fact (verdict s p) = .met) && decide (0 < s.opens)

/-! ## 4. The model's claim -/

/-- Whether a claim is put before the operator: only when every step is
closed and the plan is the one approved. -/
def mayClaim : Verdict → Bool
  | .exceptions => true
  | .stale => true
  | .moved => true
  | .complete => true
  | .unknown => false
  | .changed => false
  | .owed _ => false
  | .missing => false

/-- With no plan as the goal's check, a claim is judged as today. -/
def claims (check : Option Snap) (p : Plan) : Bool :=
  match check with
  | none => true
  | some s => mayClaim (verdict s p)

/-! ## 5. The place the model is told -/

/-- How many closed steps stand before the first open one. -/
def lead : List Step → Nat
  | [] => 0
  | s :: rest => if isOpen s then 0 else lead rest + 1

/-- `step k of n`, and the step: none when every step is closed. -/
def told (p : Plan) : Option (Nat × Nat × Nat) :=
  match current p.steps with
  | some st => some (lead p.steps + 1, p.steps.length, st.id)
  | none => none

/-! ## The verbs that change a plan -/

/-- Close the first open step in this way. -/
def closeFirst (c : Close) : List Step → List Step
  | [] => []
  | s :: rest => if isOpen s then { s with close := c } :: rest else s :: closeFirst c rest

inductive Verb where
  /-- `plan advance` on passing checks. -/
  | pass
  /-- `plan advance` on a statement, or on a waiver. -/
  | attest
  | waive
  | skip
  /-- `plan use`: these steps are added, open, at this place. -/
  | splice (new : List Step) (place : Nat)
  deriving DecidableEq

def opened (l : List Step) : List Step := l.map (fun s => { s with close := .open })

def apply (v : Verb) (p : Plan) : Plan :=
  match v with
  | .pass => { p with steps := closeFirst .passed p.steps }
  | .attest => { p with steps := closeFirst .attested p.steps }
  | .waive => { p with steps := closeFirst .waived p.steps }
  | .skip => { p with steps := closeFirst .skipped p.steps }
  | .splice new n => { p with steps := p.steps.take n ++ opened new ++ p.steps.drop n }

/-! ## Laws -/

theorem passed_not_open (s : Step) (h : isPassed s = true) : isOpen s = false := by
  unfold isPassed at h
  unfold isOpen
  cases hc : s.close <;> simp [hc] at h ⊢

theorem passed_close (s : Step) : isPassed s = true ↔ s.close = .passed := by
  unfold isPassed
  cases hc : s.close <;> simp

theorem open_close (s : Step) : isOpen s = true ↔ s.close = .open := by
  unfold isOpen
  cases hc : s.close <;> simp

theorem good_passed (s : Snap) (st : Step) (h : good s st = true) : isPassed st = true := by
  unfold good at h
  rw [Bool.and_eq_true] at h
  exact h.1

theorem good_covered (s : Snap) (st : Step) (h : good s st = true) :
    st.gated = true ∨ st.id ∈ s.bare := by
  unfold good covered at h
  rw [Bool.and_eq_true, Bool.or_eq_true] at h
  cases h.2 with
  | inl g => exact Or.inl g
  | inr b => exact Or.inr (by simpa using b)

theorem all_good_none_open (s : Snap) (l : List Step) (h : l.all (good s) = true) :
    current l = none := by
  unfold current
  rw [List.find?_eq_none]
  intro x hx
  have := good_passed s x ((List.all_eq_true.mp h) x hx)
  simp [passed_not_open x this]

/-- What `complete` is, in one sentence. Every other law about it is read
off this. -/
theorem complete_iff (s : Snap) (p : Plan) :
    verdict s p = .complete ↔
      p.read = true ∧ p.run = s.run ∧ kept s p = true ∧ p.required = true ∧ p.moved = false ∧
        p.stale = false ∧ p.repinned = false ∧ p.steps.all (good s) = true := by
  constructor
  · intro h
    unfold verdict at h
    by_cases hr : p.read = true
    · by_cases hrun : p.run = s.run
      · by_cases hk : kept s p = true
        · cases hc : current p.steps with
          | some st => simp [hr, hrun, hk, hc] at h
          | none =>
            by_cases hq : p.required = true
            · by_cases hm : p.moved = true
              · simp [hr, hrun, hk, hc, hq, hm] at h
              · by_cases hs : p.stale = true
                · simp [hr, hrun, hk, hc, hq, hm, hs] at h
                · by_cases hp : p.repinned = true
                  · simp [hr, hrun, hk, hc, hq, hm, hs, hp] at h
                  · by_cases ha : p.steps.all (good s) = true
                    · exact ⟨hr, hrun, hk, hq, by simpa using hm, by simpa using hs,
                        by simpa using hp, ha⟩
                    · simp [hr, hrun, hk, hc, hq, hm, hs, hp, ha] at h
            · simp [hr, hrun, hk, hc, hq] at h
        · simp [hr, hrun, hk] at h
      · simp [hr, hrun] at h
    · simp [hr] at h
  · intro ⟨hr, hrun, hk, hq, hm, hs, hp, ha⟩
    unfold verdict
    simp [hr, hrun, hk, hq, hm, hs, hp, ha, all_good_none_open s p.steps ha]

/-- **A complete plan has every step done on a passing check.** -/
theorem complete_all_passed (s : Snap) (p : Plan) (h : verdict s p = .complete) :
    ∀ st ∈ p.steps, st.close = .passed := by
  intro st hst
  have ha := ((complete_iff s p).mp h).2.2.2.2.2.2.2
  exact (passed_close st).mp (good_passed s st ((List.all_eq_true.mp ha) st hst))

/-- **Every step of a complete plan rests on a check, or the operator
approved that it has none.** -/
theorem complete_checked_or_approved (s : Snap) (p : Plan) (h : verdict s p = .complete) :
    ∀ st ∈ p.steps, st.gated = true ∨ st.id ∈ s.bare := by
  intro st hst
  have ha := ((complete_iff s p).mp h).2.2.2.2.2.2.2
  exact good_covered s st ((List.all_eq_true.mp ha) st hst)

/-- **A step with no gate that comes after the approval never completes a
plan.** It is closed by the model's word, and nobody approved that. -/
theorem bare_later_never_complete (s : Snap) (p : Plan) (st : Step) (hst : st ∈ p.steps)
    (hg : st.gated = false) (later : st.id ∉ s.bare) : verdict s p ≠ .complete := by
  intro hc
  cases complete_checked_or_approved s p hc st hst with
  | inl g => rw [hg] at g; cases g
  | inr b => exact later b

/-- **The box names every step that has no check,** and only those. -/
theorem named_is_every_bare (p : Plan) (i : Nat) :
    i ∈ named p ↔ ∃ st ∈ p.steps, st.id = i ∧ st.gated = false := by
  unfold named
  rw [List.mem_map]
  constructor
  · intro ⟨st, hst, hi⟩
    rw [List.mem_filter] at hst
    exact ⟨st, hst.1, hi, by simpa using hst.2⟩
  · intro ⟨st, hst, hi, hg⟩
    exact ⟨st, List.mem_filter.mpr ⟨hst, by simp [hg]⟩, hi⟩

/-- **The approval covers exactly the plan it showed:** every step of it
has a gate or was named. -/
theorem approval_covers_its_plan (p : Plan) : ∀ st ∈ p.steps, covered (snap p) st = true := by
  intro st hst
  unfold covered snap
  cases hg : st.gated with
  | true => rfl
  | false =>
    have : st.id ∈ named p := (named_is_every_bare p st.id).mpr ⟨st, hst, rfl, hg⟩
    simp [this]

/-- **Every step the operator approved is still there, and passed.** A plan
that lost a step is never complete, so a goal is not reached by making the
plan smaller. -/
theorem complete_keeps_approved (s : Snap) (p : Plan) (h : verdict s p = .complete) :
    ∀ i ∈ s.ids, ∃ st ∈ p.steps, st.id = i ∧ st.close = .passed := by
  intro i hi
  have hc := (complete_iff s p).mp h
  have hk := (List.all_eq_true.mp hc.2.2.1) i hi
  have hm : i ∈ ids p := by simpa using hk
  unfold ids at hm
  obtain ⟨st, hst, rfl⟩ := List.mem_map.mp hm
  exact ⟨st, hst, rfl, complete_all_passed s p h st hst⟩

theorem smaller_never_complete (s : Snap) (p : Plan) (i : Nat) (hi : i ∈ s.ids)
    (gone : i ∉ ids p) : verdict s p ≠ .complete := by
  intro h
  obtain ⟨st, hst, rfl, _⟩ := complete_keeps_approved s p h i hi
  exact gone (List.mem_map.mpr ⟨st, hst, rfl⟩)

/-- **A skip never reaches.** Nor does a statement, a waiver or an open
step, whoever made it. -/
theorem skip_never_complete (s : Snap) (p : Plan) (st : Step) (hst : st ∈ p.steps)
    (h : st.close = .skipped) : verdict s p ≠ .complete := by
  intro hc
  have := complete_all_passed s p hc st hst
  rw [h] at this
  cases this

theorem attest_never_complete (s : Snap) (p : Plan) (st : Step) (hst : st ∈ p.steps)
    (h : st.close = .attested) : verdict s p ≠ .complete := by
  intro hc
  have := complete_all_passed s p hc st hst
  rw [h] at this
  cases this

theorem waive_never_complete (s : Snap) (p : Plan) (st : Step) (hst : st ∈ p.steps)
    (h : st.close = .waived) : verdict s p ≠ .complete := by
  intro hc
  have := complete_all_passed s p hc st hst
  rw [h] at this
  cases this

theorem open_never_complete (s : Snap) (p : Plan) (st : Step) (hst : st ∈ p.steps)
    (h : st.close = .open) : verdict s p ≠ .complete := by
  intro hc
  have := complete_all_passed s p hc st hst
  rw [h] at this
  cases this

/-- **A step added after the approval is owed.** While any step is open,
approved or not, the plan says which step is owed. -/
theorem added_is_owed (s : Snap) (p : Plan) (hr : p.read = true) (hrun : p.run = s.run)
    (hk : kept s p = true) (st : Step) (hst : st ∈ p.steps) (h : isOpen st = true) :
    ∃ i, verdict s p = .owed i := by
  unfold verdict
  cases hc : current p.steps with
  | some c => exact ⟨c.id, by simp [hr, hrun, hk]⟩
  | none =>
    unfold current at hc
    rw [List.find?_eq_none] at hc
    exact absurd h (hc st hst)

theorem unread_never (s : Snap) (p : Plan) (h : p.read = false) : fact (verdict s p) = .unknown := by
  simp [verdict, h, fact]

/-- **Another run's plan says nothing.** -/
theorem other_run_never (s : Snap) (p : Plan) (h : p.run ≠ s.run) :
    fact (verdict s p) = .unknown := by
  unfold verdict
  by_cases hr : p.read = true <;> simp [hr, h, fact]

theorem stale_never (s : Snap) (p : Plan) (h : p.stale = true) : verdict s p ≠ .complete := by
  intro hc
  have := ((complete_iff s p).mp hc).2.2.2.2.2.1
  simp [h] at this

theorem moved_never (s : Snap) (p : Plan) (h : p.moved = true) : verdict s p ≠ .complete := by
  intro hc
  have := ((complete_iff s p).mp hc).2.2.2.2.1
  simp [h] at this

theorem repinned_never (s : Snap) (p : Plan) (h : p.repinned = true) : verdict s p ≠ .complete := by
  intro hc
  have := ((complete_iff s p).mp hc).2.2.2.2.2.2.1
  simp [h] at this

theorem required_never (s : Snap) (p : Plan) (h : p.required = false) : verdict s p ≠ .complete := by
  intro hc
  have := ((complete_iff s p).mp hc).2.2.2.1
  simp [h] at this

/-- **Only `complete` is a pass.** -/
theorem met_iff_complete (v : Verdict) : fact v = .met ↔ v = .complete := by
  cases v <;> simp [fact]

theorem reached_iff (s : Snap) (p : Plan) :
    reached s p = true ↔ verdict s p = .complete ∧ 0 < s.opens := by
  simp [reached, met_iff_complete]

/-- **What is closed with an exception is the operator's to judge.** The
host has no pass for it, so by `Goal.lean` (`reached_needs_receipt`) the
goal ends only by the operator's word. -/
theorem exceptions_only_by_word (s : Snap) (p : Plan) (h : verdict s p = .exceptions) :
    reached s p = false := by
  simp [reached, h, fact]

/-- **Reached needs a step that was open at the approval.** -/
theorem reached_needs_open_at_approval (s : Snap) (p : Plan) (h : reached s p = true) :
    0 < s.opens := ((reached_iff s p).mp h).2

/-- **A revision changes nothing.** Two plans with the same steps in
another order are complete together. -/
theorem reorder_same (s : Snap) (p q : Plan) (h : p.steps.Perm q.steps)
    (hr : p.read = q.read) (hrun : p.run = q.run) (hq : p.required = q.required)
    (hm : p.moved = q.moved) (hs : p.stale = q.stale) (hp : p.repinned = q.repinned) :
    verdict s p = .complete ↔ verdict s q = .complete := by
  have ids_same : ∀ i, i ∈ ids p ↔ i ∈ ids q := by
    intro i
    unfold ids
    exact (h.map _).mem_iff
  have kept_same : kept s p = kept s q := by
    unfold kept
    congr 1
    funext i
    simp [ids_same i]
  have all_same : p.steps.all (good s) = q.steps.all (good s) := by
    rw [Bool.eq_iff_iff, List.all_eq_true, List.all_eq_true]
    exact ⟨fun a x hx => a x (h.mem_iff.mpr hx), fun a x hx => a x (h.mem_iff.mp hx)⟩
  rw [complete_iff, complete_iff, hr, hrun, hq, hm, hs, hp, kept_same, all_same]

theorem owed_has_open (s : Snap) (p : Plan) (i : Nat) (ho : verdict s p = .owed i) :
    ∃ st ∈ p.steps, isOpen st = true := by
  unfold verdict at ho
  by_cases a : p.read = true
  · by_cases b : p.run = s.run
    · by_cases c : kept s p = true
      · cases hc : current p.steps with
        | some st =>
          unfold current at hc
          exact ⟨st, List.mem_of_find?_eq_some hc, List.find?_some hc⟩
        | none =>
          by_cases d : p.required = true
          · by_cases e : p.moved = true
            · simp [a, b, c, hc, d, e] at ho
            · by_cases f : p.stale = true
              · simp [a, b, c, hc, d, e, f] at ho
              · by_cases g : (p.repinned || !p.steps.all (good s)) = true
                · simp [a, b, c, hc, d, e, f, g] at ho
                · simp [a, b, c, hc, d, e, f, g] at ho
          · simp [a, b, c, hc, d] at ho
      · simp [a, b, c] at ho
    · simp [a, b] at ho
  · simp [a] at ho

/-- **A revision never hides an open step.** -/
theorem reorder_still_owed (s : Snap) (p q : Plan) (h : p.steps.Perm q.steps)
    (hr : q.read = true) (hrun : q.run = s.run) (hk : kept s q = true) (i : Nat)
    (ho : verdict s p = .owed i) : ∃ j, verdict s q = .owed j := by
  obtain ⟨st, hst, hopen⟩ := owed_has_open s p i ho
  exact added_is_owed s q hr hrun hk st (h.mem_iff.mp hst) hopen

/-! ### The offer -/

/-- **A goal over a plan is offered only where a check stands open.** Never
for no plan, a plan with nothing open, or open steps that name no gate. -/
theorem offered_has_open_check (p : Plan) (b : Bool) (h : offer p = .plan b) :
    p.read = true ∧ p.ended = false ∧ ∃ st ∈ p.steps, st.close = .open ∧ st.gated = true := by
  unfold offer at h
  by_cases hr : p.read = true
  · by_cases he : p.steps.isEmpty = true
    · simp [hr, he] at h
    · by_cases hc : p.ended = true
      · simp [hr, he, hc] at h
      · by_cases ho : p.steps.any isOpen = true
        · by_cases hg : p.steps.any (fun s => isOpen s && s.gated) = true
          · obtain ⟨st, hst, hboth⟩ := List.any_eq_true.mp hg
            rw [Bool.and_eq_true] at hboth
            exact ⟨hr, by simpa using hc, st, hst, (open_close st).mp hboth.1, hboth.2⟩
          · simp [hr, he, hc, ho, hg] at h
        · simp [hr, he, hc, ho] at h
  · simp [hr] at h

theorem empty_never_offered (p : Plan) (b : Bool) (h : p.steps = []) : offer p ≠ .plan b := by
  intro ho
  obtain ⟨_, _, st, hst, _⟩ := offered_has_open_check p b ho
  rw [h] at hst
  cases hst

theorem gateless_never_offered (p : Plan) (b : Bool) (h : ∀ st ∈ p.steps, st.gated = false) :
    offer p ≠ .plan b := by
  intro ho
  obtain ⟨_, _, st, hst, _, hg⟩ := offered_has_open_check p b ho
  rw [h st hst] at hg
  cases hg

theorem closed_run_never_offered (p : Plan) (b : Bool) (h : p.ended = true) : offer p ≠ .plan b := by
  intro ho
  have := (offered_has_open_check p b ho).2.1
  rw [h] at this
  cases this

/-- **The host is named as the one who ends it only where it can.** If a
step is closed by a skip, a statement or a waiver before the approval, or
the run was repinned, the box says that the operator's word ends it. -/
theorem by_host_only_if_possible (p : Plan) (h : offer p = .plan true) :
    p.repinned = false ∧ ∀ st ∈ p.steps, st.close = .open ∨ st.close = .passed := by
  unfold offer at h
  by_cases hr : p.read = true
  · by_cases he : p.steps.isEmpty = true
    · simp [hr, he] at h
    · by_cases hc : p.ended = true
      · simp [hr, he, hc] at h
      · by_cases ho : p.steps.any isOpen = true
        · by_cases hg : p.steps.any (fun s => isOpen s && s.gated) = true
          · simp only [hr, he, hc, ho, hg] at h
            simp at h
            refine ⟨h.1, fun st hst => ?_⟩
            cases h.2 st hst with
            | inl o => exact Or.inl ((open_close st).mp o)
            | inr d => exact Or.inr ((passed_close st).mp d)
          · simp [hr, he, hc, ho, hg] at h
        · simp [hr, he, hc, ho] at h
  · simp [hr] at h

/-- **An offered plan's snapshot has an open step,** so a goal that is
reached rests on a done record written after the approval. -/
theorem offered_snapshot_has_open (p : Plan) (b : Bool) (h : offer p = .plan b) :
    0 < (snap p).opens := by
  obtain ⟨_, _, st, hst, hopen, _⟩ := offered_has_open_check p b h
  have : st ∈ p.steps.filter isOpen := by
    rw [List.mem_filter]
    exact ⟨hst, (open_close st).mpr hopen⟩
  unfold snap
  exact List.length_pos_of_mem this

/-- **A reached goal passed a check that stood open at the approval.** -/
theorem reached_passed_a_check (p₀ p : Plan) (b : Bool) (h₀ : offer p₀ = .plan b)
    (h : reached (snap p₀) p = true) :
    ∃ st₀ ∈ p₀.steps, st₀.close = .open ∧ st₀.gated = true ∧
      ∃ st ∈ p.steps, st.id = st₀.id ∧ st.close = .passed := by
  obtain ⟨_, _, st₀, hst₀, hopen, hg⟩ := offered_has_open_check p₀ b h₀
  have hc := ((reached_iff (snap p₀) p).mp h).1
  have : st₀.id ∈ (snap p₀).ids := by
    unfold snap ids
    exact List.mem_map.mpr ⟨st₀, hst₀, rfl⟩
  exact ⟨st₀, hst₀, hopen, hg, complete_keeps_approved (snap p₀) p hc st₀.id this⟩

/-- **The box is true.** It is approved only for the plan it showed. -/
theorem box_is_true (shown now : Nat) (h : approve shown now = true) : shown = now := by
  simpa [approve] using h

/-! ### The claim -/

/-- **No claim while a step is open.** A claim reaches the operator only
when the plan was read, is the approved run's, holds every approved step,
and no step is open. -/
theorem claim_needs_closed (s : Snap) (p : Plan) (h : mayClaim (verdict s p) = true) :
    p.read = true ∧ p.run = s.run ∧ kept s p = true ∧ current p.steps = none ∧
      p.required = true := by
  unfold verdict at h
  by_cases a : p.read = true
  · by_cases b : p.run = s.run
    · by_cases c : kept s p = true
      · cases hc : current p.steps with
        | some st => simp [a, b, c, hc, mayClaim] at h
        | none =>
          by_cases d : p.required = true
          · exact ⟨a, b, c, rfl, d⟩
          · simp [a, b, c, hc, d, mayClaim] at h
      · simp [a, b, c, mayClaim] at h
    · simp [a, b, mayClaim] at h
  · simp [a, mayClaim] at h

theorem no_plan_claims_as_today (p : Plan) : claims none p = true := rfl

/-! ### The place -/

theorem lead_at (l : List Step) (st : Step) (h : current l = some st) : l[lead l]? = some st := by
  induction l with
  | nil => simp [current] at h
  | cons a rest ih =>
    unfold current at h
    by_cases ha : isOpen a = true
    · simp [List.find?, ha] at h
      subst h
      simp [lead, ha]
    · simp [List.find?, ha] at h
      simp [lead, ha]
      exact ih (by unfold current; exact h)

theorem lead_closed (l : List Step) (j : Nat) (h : j < lead l) :
    ∃ st, l[j]? = some st ∧ isOpen st = false := by
  induction l generalizing j with
  | nil => simp [lead] at h
  | cons a rest ih =>
    by_cases ha : isOpen a = true
    · simp [lead, ha] at h
    · simp [lead, ha] at h
      cases j with
      | zero => exact ⟨a, by simp, by simpa using ha⟩
      | succ k =>
        obtain ⟨st, hst, hc⟩ := ih k (by omega)
        exact ⟨st, by simpa using hst, hc⟩

/-- **The place told is the current step's.** `step k of n` names the first
open step: it is the k-th of the list, every step before it is closed, and
n is the whole list, children and skipped steps included. -/
theorem told_is_current (p : Plan) (k n i : Nat) (h : told p = some (k, n, i)) :
    n = p.steps.length ∧ ∃ st, p.steps[k - 1]? = some st ∧ st.id = i ∧ isOpen st = true ∧
      ∀ j, j < k - 1 → ∃ before, p.steps[j]? = some before ∧ isOpen before = false := by
  unfold told at h
  cases hc : current p.steps with
  | none => simp [hc] at h
  | some st =>
    simp only [hc, Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨hk, hn, hi⟩ := h
    subst hk hn hi
    refine ⟨rfl, st, by simpa using lead_at p.steps st hc, rfl, ?_, ?_⟩
    · unfold current at hc
      exact List.find?_some hc
    · intro j hj
      exact lead_closed p.steps j (by simpa using hj)

theorem told_none_iff (p : Plan) : told p = none ↔ ∀ st ∈ p.steps, isOpen st = false := by
  unfold told
  cases hc : current p.steps with
  | some st =>
    unfold current at hc
    constructor
    · intro h
      cases h
    · intro all
      have := all st (List.mem_of_find?_eq_some hc)
      rw [List.find?_some hc] at this
      cases this
  | none =>
    unfold current at hc
    rw [List.find?_eq_none] at hc
    constructor
    · intro _ st hst
      simpa using hc st hst
    · intro _
      rfl

/-! ### The verbs -/

theorem closeFirst_all (s : Snap) (c : Close) (hc : c ≠ .passed) (l : List Step)
    (h : (closeFirst c l).all (good s) = true) : closeFirst c l = l := by
  induction l with
  | nil => rfl
  | cons a rest ih =>
    by_cases ha : isOpen a = true
    · have e : closeFirst c (a :: rest) = { a with close := c } :: rest := by simp [closeFirst, ha]
      rw [e, List.all_cons, Bool.and_eq_true] at h
      exact absurd ((passed_close _).mp (good_passed s _ h.1)) hc
    · have e : closeFirst c (a :: rest) = a :: closeFirst c rest := by simp [closeFirst, ha]
      rw [e, List.all_cons, Bool.and_eq_true] at h
      rw [e, ih h.2]

/-- **Only a pass completes a plan.** If the plan is complete after a skip,
a statement, a waiver or a splice, it was complete before it: none of them
brings a goal nearer. -/
theorem only_a_pass_completes (s : Snap) (p : Plan) (v : Verb) (hv : v ≠ .pass)
    (h : verdict s (apply v p) = .complete) : verdict s p = .complete := by
  have close : ∀ c, c ≠ Close.passed →
      verdict s { p with steps := closeFirst c p.steps } = .complete → verdict s p = .complete := by
    intro c hc h
    have hall := ((complete_iff s _).mp h).2.2.2.2.2.2.2
    have same : closeFirst c p.steps = p.steps := closeFirst_all s c hc p.steps hall
    rw [same] at h
    exact h
  cases v with
  | pass => exact absurd rfl hv
  | attest => exact close .attested (by decide) h
  | waive => exact close .waived (by decide) h
  | skip => exact close .skipped (by decide) h
  | splice new n =>
    have hall := ((complete_iff s _).mp h).2.2.2.2.2.2.2
    have none_new : new = [] := by
      cases new with
      | nil => rfl
      | cons a rest =>
        have : ({ a with close := Close.open } : Step) ∈ (apply (.splice (a :: rest) n) p).steps := by
          simp [apply, opened]
        have bad := good_passed s _ ((List.all_eq_true.mp hall) _ this)
        simp [isPassed] at bad
    subst none_new
    have : apply (.splice [] n) p = p := by
      simp [apply, opened]
    rw [this] at h
    exact h

/-! ## 6. Gates as a goal's check -/

/-- How a gate stands (`writfold_core::gate::Standing`, and no usable
definition). -/
inductive Standing where
  | open
  | satisfied
  | stale
  | failed
  | unknown
  | attested
  | waived
  | undefined
  deriving DecidableEq

/-- For a goal, only a passing receipt about the present bytes counts. -/
def passes : Standing → Bool
  | .satisfied => true
  | .open => false
  | .stale => false
  | .failed => false
  | .unknown => false
  | .attested => false
  | .waived => false
  | .undefined => false

/-- A gate that could not be judged. -/
def unsure : Standing → Bool
  | .unknown => true
  | .undefined => true
  | .open => false
  | .satisfied => false
  | .stale => false
  | .failed => false
  | .attested => false
  | .waived => false

/-- The fact for `/goal gates` and `/goal gate:<id>`, over the gates the
goal names: met only when there is one and each stands `satisfied`. -/
def gatesFact (l : List Standing) : Fact :=
  if l.isEmpty then .unknown
  else if l.all passes then .met
  else if l.all (fun s => passes s || unsure s) then .unknown
  else .unmet

theorem passes_satisfied (s : Standing) : passes s = true ↔ s = .satisfied := by
  cases s <;> simp [passes]

/-- **A goal's gates are met only by passing receipts.** -/
theorem gates_met_iff (l : List Standing) :
    gatesFact l = .met ↔ l ≠ [] ∧ ∀ s ∈ l, s = .satisfied := by
  unfold gatesFact
  cases l with
  | nil => simp
  | cons a rest =>
    by_cases h : (a :: rest).all passes = true
    · simp only [List.isEmpty_cons, h]
      simp only [Bool.false_eq_true, ite_false, ite_true, true_iff]
      exact ⟨by simp, fun s hs => (passes_satisfied s).mp ((List.all_eq_true.mp h) s hs)⟩
    · have not_all : ¬ ∀ s ∈ a :: rest, s = Standing.satisfied := by
        intro all
        exact h (List.all_eq_true.mpr (fun s hs => (passes_satisfied s).mpr (all s hs)))
      by_cases u : (a :: rest).all (fun s => passes s || unsure s) = true
      · simp only [List.isEmpty_cons, h, u]
        simp only [Bool.false_eq_true, ite_false, ite_true]
        constructor
        · intro bad; cases bad
        · intro ⟨_, all⟩; exact absurd all not_all
      · simp only [List.isEmpty_cons, h, u]
        simp only [Bool.false_eq_true, ite_false]
        constructor
        · intro bad; cases bad
        · intro ⟨_, all⟩; exact absurd all not_all

/-- **A statement never meets a goal's gate, and neither does a waiver.** -/
theorem statement_never_meets (l : List Standing) (h : .attested ∈ l) : gatesFact l ≠ .met := by
  intro m
  have := ((gates_met_iff l).mp m).2 _ h
  cases this

theorem waiver_never_meets (l : List Standing) (h : .waived ∈ l) : gatesFact l ≠ .met := by
  intro m
  have := ((gates_met_iff l).mp m).2 _ h
  cases this

theorem no_gate_never_meets : gatesFact [] ≠ .met := by decide

/-! ## Instances -/

def done (i : Nat) : Step := ⟨i, .passed, true⟩
def todo (i : Nat) : Step := ⟨i, .open, true⟩
def bare (i : Nat) : Step := ⟨i, .open, false⟩
def plan (l : List Step) : Plan := ⟨true, 7, l, true, false, false, false, false⟩
def approved : Snap := ⟨7, [1, 2, 3], 2, []⟩
def word (i : Nat) : Step := ⟨i, .passed, false⟩

example : snap (plan [done 1, todo 2, todo 3]) = approved := by decide
example : offer (plan [done 1, todo 2, todo 3]) = .plan true := by decide
example : offer (plan []) = .noPlan := by decide
example : offer (plan [done 1, done 2]) = .nothingOpen := by decide
example : offer (plan [done 1, bare 2, bare 3]) = .noCheck := by decide
example : offer (plan [⟨1, .skipped, true⟩, todo 2]) = .plan false := by decide
example : offer { plan [done 1, todo 2] with repinned := true } = .plan false := by decide
example : offer { plan [done 1, todo 2] with ended := true } = .runClosed := by decide
example : offer { plan [done 1, todo 2] with read := false } = .unread := by decide
example : approve 4 4 = true := by decide
example : approve 4 5 = false := by decide

example : verdict approved (plan [done 1, todo 2, todo 3]) = .owed 2 := by decide
example : verdict approved (plan [done 1, done 2, done 3]) = .complete := by decide
example : reached approved (plan [done 1, done 2, done 3]) = true := by decide
example : reached ⟨7, [1, 2, 3], 0, []⟩ (plan [done 1, done 2, done 3]) = false := by decide
example : verdict approved (plan [done 1, ⟨2, .skipped, true⟩, done 3]) = .exceptions := by decide
example : verdict approved (plan [done 1, ⟨2, .attested, true⟩, done 3]) = .exceptions := by decide
example : verdict approved (plan [done 1, ⟨2, .waived, true⟩, done 3]) = .exceptions := by decide
example : reached approved (plan [done 1, ⟨2, .skipped, true⟩, done 3]) = false := by decide
example : verdict approved (plan [done 1, done 3]) = .changed := by decide
example : verdict approved (plan [done 1, done 2, done 3, todo 4]) = .owed 4 := by decide
example : verdict approved (plan [done 3, done 2, done 1]) = .complete := by decide
example : verdict approved (plan [done 1, todo 3, todo 2]) = .owed 3 := by decide
example : verdict approved { plan [done 1, done 2, done 3] with run := 8 } = .unknown := by decide
example : verdict approved { plan [done 1, done 2, done 3] with read := false } = .unknown := by decide
example : verdict approved { plan [done 1, done 2, done 3] with stale := true } = .stale := by decide
example : verdict approved { plan [done 1, done 2, done 3] with moved := true } = .moved := by decide
example : verdict approved { plan [done 1, done 2, done 3] with repinned := true } = .exceptions := by
  decide
example : verdict approved { plan [done 1, done 2, done 3] with required := false } = .missing := by
  decide
example : named (plan [word 1, bare 2, todo 3]) = [1, 2] := by decide
example : snap (plan [word 1, bare 2, todo 3]) = ⟨7, [1, 2, 3], 2, [1, 2]⟩ := by decide
example : verdict ⟨7, [1, 2, 3], 2, [1, 2]⟩ (plan [word 1, word 2, done 3]) = .complete := by decide
example : verdict ⟨7, [1, 2, 3], 2, [1]⟩ (plan [word 1, word 2, done 3]) = .exceptions := by decide
example : verdict approved (plan [done 1, done 2, done 3, word 4]) = .exceptions := by decide
example : verdict approved (plan [done 1, done 2, done 3, bare 4]) = .owed 4 := by decide
example : fact .exceptions = .unmet := by decide
example : fact .changed = .unknown := by decide

example : gatesFact [.satisfied, .satisfied] = .met := by decide
example : gatesFact [.satisfied, .attested] = .unmet := by decide
example : gatesFact [.satisfied, .waived] = .unmet := by decide
example : gatesFact [.satisfied, .stale] = .unmet := by decide
example : gatesFact [.satisfied, .unknown] = .unknown := by decide
example : gatesFact [.failed, .unknown] = .unmet := by decide
example : gatesFact [] = .unknown := by decide

example : mayClaim (verdict approved (plan [done 1, todo 2, todo 3])) = false := by decide
example : mayClaim (verdict approved (plan [done 1, ⟨2, .skipped, true⟩, done 3])) = true := by decide
example : mayClaim (verdict approved (plan [done 1, done 3])) = false := by decide
example : claims none (plan [done 1, todo 2]) = true := by decide

example : told (plan [done 1, todo 2, todo 3]) = some (2, 3, 2) := by decide
example : told (plan [done 1, ⟨2, .skipped, true⟩, todo 3]) = some (3, 3, 3) := by decide
example : told (plan [done 1, done 2]) = none := by decide

example : verdict approved (apply .skip (plan [done 1, done 2, todo 3])) = .exceptions := by decide
example : verdict approved (apply .pass (plan [done 1, done 2, todo 3])) = .complete := by decide
example : verdict approved (apply (.splice [bare 9] 2) (plan [done 1, done 2, done 3])) = .owed 9 := by
  decide

end Calculus.GoalPlan
