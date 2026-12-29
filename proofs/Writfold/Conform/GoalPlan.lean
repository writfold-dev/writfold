import Calculus.GoalPlan
import Extracted.WritfoldCore.Native.Goal.Plan
import Writfold.Policy

/-!
# Conformance of `writfold_core::native::goal::plan` to `Calculus.GoalPlan` (#1651)

Every decision of `native::goal::plan` is total and implements its
`Calculus.GoalPlan` specification (`named`, `snap`, `offer`, `approve`,
`verdict`, `fact`, `reached`, `may_claim`, `claims`, `told`, `passes`,
`unsure`, `gates_fact`). `verdict` delegates the closed-plan cases to
`policy::summary`, and `goal_plan_verdict_implements` rests on
`Writfold.Core.Policy.summary_spec`.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def goalPlanCloseOf : policy.Close → Calculus.GoalPlan.Close
  | .Open => .open
  | .Passed => .passed
  | .Attested => .attested
  | .Waived => .waived
  | .Skipped => .skipped

def goalPlanStepOf (s : native.goal.plan.GoalPlanStep) : Calculus.GoalPlan.Step :=
  ⟨s.id.val, goalPlanCloseOf s.close, s.gated⟩

def goalPlanOf (p : native.goal.plan.GoalPlan) : Calculus.GoalPlan.Plan :=
  ⟨p.read, p.run.val, p.steps.val.map goalPlanStepOf, p.facts.required_present,
    decide (p.facts.pin = .Moved), p.facts.stale, p.facts.repinned, p.facts.run_closed⟩

def goalPlanSnapOf (s : native.goal.plan.GoalPlanSnap) : Calculus.GoalPlan.Snap :=
  ⟨s.run.val, s.ids.val.map (·.val), s.opens.val, s.bare.val.map (·.val)⟩

def goalPlanOfferOf : native.goal.plan.GoalPlanOffer → Calculus.GoalPlan.Offer
  | .Unread => .unread
  | .NoPlan => .noPlan
  | .RunClosed => .runClosed
  | .NothingOpen => .nothingOpen
  | .NoCheck => .noCheck
  | .Plan b => .plan b

theorem goalPlanOfferOf_onto (o : Calculus.GoalPlan.Offer) :
    ∃ r, goalPlanOfferOf r = o := by
  cases o with
  | unread => exact ⟨.Unread, rfl⟩
  | noPlan => exact ⟨.NoPlan, rfl⟩
  | runClosed => exact ⟨.RunClosed, rfl⟩
  | nothingOpen => exact ⟨.NothingOpen, rfl⟩
  | noCheck => exact ⟨.NoCheck, rfl⟩
  | plan b => exact ⟨.Plan b, rfl⟩

def goalPlanVerdictOf : native.goal.plan.GoalPlanVerdict → Calculus.GoalPlan.Verdict
  | .Unknown => .unknown
  | .Changed => .changed
  | .Owed id => .owed id.val
  | .Missing => .missing
  | .Moved => .moved
  | .Stale => .stale
  | .Exceptions => .exceptions
  | .Complete => .complete

def goalPlanFactOf : guard.Fact → Calculus.GoalPlan.Fact
  | .Met => .met
  | .Unmet => .unmet
  | .Unknown => .unknown

def goalPlanPlaceOf (p : native.goal.plan.GoalPlanPlace) : Nat × Nat × Nat :=
  (p.index.val, p.total.val, p.step.val)

def goalPlanStandingOf : Option gate.Standing → Calculus.GoalPlan.Standing
  | none => .undefined
  | some (.Checked .Open) => .open
  | some (.Checked .Satisfied) => .satisfied
  | some (.Checked .Stale) => .stale
  | some (.Checked .Failed) => .failed
  | some (.Checked .Unknown) => .unknown
  | some .Attested => .attested
  | some .Waived => .waived

theorem goal_plan_is_open_implements (st : native.goal.plan.GoalPlanStep) :
    native.goal.plan.is_open st ⦃ r => r = Calculus.GoalPlan.isOpen (goalPlanStepOf st) ⦄ := by
  unfold native.goal.plan.is_open Calculus.GoalPlan.isOpen goalPlanStepOf goalPlanCloseOf
  cases st.close <;> simp

theorem goal_plan_is_passed_implements (st : native.goal.plan.GoalPlanStep) :
    native.goal.plan.is_passed st ⦃ r => r = Calculus.GoalPlan.isPassed (goalPlanStepOf st) ⦄ := by
  unfold native.goal.plan.is_passed Calculus.GoalPlan.isPassed goalPlanStepOf goalPlanCloseOf
  cases st.close <;> simp

private theorem u64_val_mem_iff (xs : List U64) (x : U64) :
    x.val ∈ xs.map (·.val) ↔ x ∈ xs := by
  simp only [List.mem_map]
  constructor
  · rintro ⟨y, hy, hval⟩
    have : y = x := by scalar_tac
    rwa [← this]
  · intro hx; exact ⟨x, hx, rfl⟩

theorem goal_plan_contains_id_loop_spec (xs : Slice U64) (id : U64) (i : Usize)
    (hi : i.val ≤ xs.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < xs.val.length), xs.val[j] ≠ id) :
    native.goal.plan.contains_id_loop xs id i ⦃ b => b = decide (id.val ∈ xs.val.map (·.val)) ⦄ := by
  unfold native.goal.plan.contains_id_loop
  apply loop.spec_decr_nat (fun i : Usize => xs.val.length - i.val)
    (fun i : Usize => i.val ≤ xs.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < xs.val.length), xs.val[j] ≠ id)
  · intro i ⟨hi, hprefix⟩
    unfold native.goal.plan.contains_id_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ x, hx ⟩
      split
      · rename_i heq
        simp only [WP.spec_ok]
        symm
        rw [decide_eq_true_iff, u64_val_mem_iff, ← heq, hx]
        exact List.getElem_mem _
      · rename_i hne
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this; rw [← hx]; exact hne
    · rename_i hge
      simp only [WP.spec_ok]
      symm
      rw [decide_eq_false_iff_not, u64_val_mem_iff]
      intro hmem
      obtain ⟨j, hj, hjx⟩ := List.getElem_of_mem hmem
      exact hprefix j (by scalar_tac) hj hjx
  · exact ⟨hi, hprefix⟩

theorem goal_plan_contains_id_spec (xs : Slice U64) (id : U64) :
    native.goal.plan.contains_id xs id ⦃ b => b = decide (id.val ∈ xs.val.map (·.val)) ⦄ :=
  goal_plan_contains_id_loop_spec xs id 0#usize (by simp) (by intro j hj; simp at hj)

private theorem step_id_mem_iff (xs : List native.goal.plan.GoalPlanStep) (id : U64) :
    id.val ∈ (xs.map goalPlanStepOf).map (·.id) ↔ ∃ st ∈ xs, st.id = id := by
  simp only [List.mem_map]
  constructor
  · rintro ⟨_, ⟨st, hst, rfl⟩, hval⟩
    exact ⟨st, hst, by unfold goalPlanStepOf at hval; scalar_tac⟩
  · rintro ⟨st, hst, hid⟩
    exact ⟨goalPlanStepOf st, ⟨st, hst, rfl⟩, by simp [goalPlanStepOf, hid]⟩

theorem goal_plan_has_step_id_loop_spec (steps : Slice native.goal.plan.GoalPlanStep) (id : U64)
    (i : Usize) (hi : i.val ≤ steps.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < steps.val.length), steps.val[j].id ≠ id) :
    native.goal.plan.has_step_id_loop steps id i ⦃ b =>
      b = decide (id.val ∈ (steps.val.map goalPlanStepOf).map (·.id)) ⦄ := by
  unfold native.goal.plan.has_step_id_loop
  apply loop.spec_decr_nat (fun i : Usize => steps.val.length - i.val)
    (fun i : Usize => i.val ≤ steps.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < steps.val.length), steps.val[j].id ≠ id)
  · intro i ⟨hi, hprefix⟩
    unfold native.goal.plan.has_step_id_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ gps, hgps ⟩
      split
      · rename_i heq
        simp only [WP.spec_ok]
        symm
        rw [decide_eq_true_iff, step_id_mem_iff]
        exact ⟨gps, by rw [hgps]; exact List.getElem_mem _, heq⟩
      · rename_i hne
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this; rw [← hgps]; exact hne
    · rename_i hge
      simp only [WP.spec_ok]
      symm
      rw [decide_eq_false_iff_not, step_id_mem_iff]
      rintro ⟨st, hst, hid⟩
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hst
      exact hprefix j (by scalar_tac) hj hid
  · exact ⟨hi, hprefix⟩

theorem goal_plan_has_step_id_spec (steps : Slice native.goal.plan.GoalPlanStep) (id : U64) :
    native.goal.plan.has_step_id steps id ⦃ b =>
      b = decide (id.val ∈ (steps.val.map goalPlanStepOf).map (·.id)) ⦄ :=
  goal_plan_has_step_id_loop_spec steps id 0#usize (by simp) (by intro j hj; simp at hj)

theorem goal_plan_kept_loop_spec (s : native.goal.plan.GoalPlanSnap)
    (p : native.goal.plan.GoalPlan) (i : Usize) (hi : i.val ≤ s.ids.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < s.ids.val.length),
      s.ids.val[j].val ∈ Calculus.GoalPlan.ids (goalPlanOf p)) :
    native.goal.plan.kept_loop s p i ⦃ b =>
      b = Calculus.GoalPlan.kept (goalPlanSnapOf s) (goalPlanOf p) ⦄ := by
  unfold native.goal.plan.kept_loop
  apply loop.spec_decr_nat (fun i : Usize => s.ids.val.length - i.val)
    (fun i : Usize => i.val ≤ s.ids.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < s.ids.val.length),
        s.ids.val[j].val ∈ Calculus.GoalPlan.ids (goalPlanOf p))
  · intro i ⟨hi, hprefix⟩
    unfold native.goal.plan.kept_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ x, hx ⟩
      step with goal_plan_has_step_id_spec as ⟨ b, hb ⟩
      split
      · rename_i hbt
        have hmem : x.val ∈ Calculus.GoalPlan.ids (goalPlanOf p) := by
          rw [hbt] at hb
          simpa [alloc.vec.Vec.deref, Calculus.GoalPlan.ids, goalPlanOf] using of_decide_eq_true hb.symm
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this; rwa [← hx]
      · rename_i hbf
        have hnmem : x.val ∉ Calculus.GoalPlan.ids (goalPlanOf p) := by
          have : b = false := by cases b <;> simp_all
          rw [this] at hb
          simpa [alloc.vec.Vec.deref, Calculus.GoalPlan.ids, goalPlanOf] using of_decide_eq_false hb.symm
        simp only [WP.spec_ok]
        symm
        unfold Calculus.GoalPlan.kept goalPlanSnapOf
        rw [Bool.eq_false_iff]
        intro hall
        have hmem_x : x.val ∈ s.ids.val.map (·.val) :=
          List.mem_map.mpr ⟨x, by rw [hx]; exact List.getElem_mem _, rfl⟩
        have := (List.all_eq_true.mp hall) x.val hmem_x
        exact hnmem (of_decide_eq_true this)
    · rename_i hge
      simp only [WP.spec_ok]
      symm
      unfold Calculus.GoalPlan.kept goalPlanSnapOf
      rw [List.all_eq_true]
      intro v hv
      obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hv
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hx
      exact decide_eq_true (hprefix j (by scalar_tac) hj)
  · exact ⟨hi, hprefix⟩

theorem goal_plan_kept_spec (s : native.goal.plan.GoalPlanSnap) (p : native.goal.plan.GoalPlan) :
    native.goal.plan.kept s p ⦃ b =>
      b = Calculus.GoalPlan.kept (goalPlanSnapOf s) (goalPlanOf p) ⦄ :=
  goal_plan_kept_loop_spec s p 0#usize (by simp) (by intro j hj; simp at hj)

theorem goal_plan_all_covered_loop_spec (s : native.goal.plan.GoalPlanSnap)
    (steps : Slice native.goal.plan.GoalPlanStep) (i : Usize) (hi : i.val ≤ steps.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < steps.val.length),
      Calculus.GoalPlan.covered (goalPlanSnapOf s) (goalPlanStepOf steps.val[j]) = true) :
    native.goal.plan.all_covered_loop s steps i ⦃ b =>
      b = (steps.val.map goalPlanStepOf).all (Calculus.GoalPlan.covered (goalPlanSnapOf s)) ⦄ := by
  unfold native.goal.plan.all_covered_loop
  apply loop.spec_decr_nat (fun i : Usize => steps.val.length - i.val)
    (fun i : Usize => i.val ≤ steps.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < steps.val.length),
        Calculus.GoalPlan.covered (goalPlanSnapOf s) (goalPlanStepOf steps.val[j]) = true)
  · intro i ⟨hi, hprefix⟩
    unfold native.goal.plan.all_covered_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ gps, hgps ⟩
      split
      · rename_i hgated
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this
          simp [Calculus.GoalPlan.covered, goalPlanStepOf, ← hgps, hgated]
      · rename_i hngated
        step with goal_plan_contains_id_spec as ⟨ b, hb ⟩
        split
        · rename_i hbt
          have hmem : gps.id.val ∈ s.bare.val.map (·.val) := by
            rw [hbt] at hb
            simpa [alloc.vec.Vec.deref] using of_decide_eq_true hb.symm
          step as ⟨ i', hi' ⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'
          by_cases hji : j < i.val
          · exact hprefix j hji hj'
          · have : j = i.val := by scalar_tac
            subst this
            simp [Calculus.GoalPlan.covered, goalPlanStepOf, goalPlanSnapOf, ← hgps, hmem]
        · rename_i hbf
          have hnmem : gps.id.val ∉ s.bare.val.map (·.val) := by
            have : b = false := by cases b <;> simp_all
            rw [this] at hb
            simpa [alloc.vec.Vec.deref] using of_decide_eq_false hb.symm
          have hgf : gps.gated = false := by cases h : gps.gated <;> simp_all
          simp only [WP.spec_ok]
          symm
          rw [Bool.eq_false_iff]
          intro hall
          have hcov := (List.all_eq_true.mp hall) (goalPlanStepOf gps)
            (List.mem_map.mpr ⟨gps, by rw [hgps]; exact List.getElem_mem _, rfl⟩)
          simp [Calculus.GoalPlan.covered, goalPlanStepOf, goalPlanSnapOf, hgf, hnmem] at hcov
    · rename_i hge
      simp only [WP.spec_ok]
      symm
      rw [List.all_eq_true]
      intro st hst
      obtain ⟨gps, hgps, rfl⟩ := List.mem_map.mp hst
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hgps
      exact hprefix j (by scalar_tac) hj
  · exact ⟨hi, hprefix⟩

theorem goal_plan_all_covered_spec (s : native.goal.plan.GoalPlanSnap)
    (steps : Slice native.goal.plan.GoalPlanStep) :
    native.goal.plan.all_covered s steps ⦃ b =>
      b = (steps.val.map goalPlanStepOf).all (Calculus.GoalPlan.covered (goalPlanSnapOf s)) ⦄ :=
  goal_plan_all_covered_loop_spec s steps 0#usize (by simp) (by intro j hj; simp at hj)

private theorem find_drop_eq_none (l : List Calculus.GoalPlan.Step) (k : Nat)
    (h : ∀ j (hj : j < k) (hj' : j < l.length), Calculus.GoalPlan.isOpen l[j] = false) :
    l.find? Calculus.GoalPlan.isOpen = (l.drop k).find? Calculus.GoalPlan.isOpen := by
  induction k generalizing l with
  | zero => simp
  | succ k ih =>
    cases l with
    | nil => simp
    | cons a rest =>
      have ha : Calculus.GoalPlan.isOpen a = false := h 0 (Nat.zero_lt_succ k) (Nat.zero_lt_succ _)
      simp only [List.find?_cons, ha, List.drop_succ_cons]
      exact ih rest (fun j hj hj' => h (j + 1) (Nat.succ_lt_succ hj) (Nat.succ_lt_succ hj'))

theorem goal_plan_first_open_id_loop_spec (steps : Slice native.goal.plan.GoalPlanStep)
    (i : Usize) (hi : i.val ≤ steps.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < steps.val.length),
      Calculus.GoalPlan.isOpen (goalPlanStepOf steps.val[j]) = false) :
    native.goal.plan.first_open_id_loop steps i ⦃ r =>
      r.map (·.val) = (Calculus.GoalPlan.current (steps.val.map goalPlanStepOf)).map (·.id) ⦄ := by
  unfold native.goal.plan.first_open_id_loop
  apply loop.spec_decr_nat (fun i : Usize => steps.val.length - i.val)
    (fun i : Usize => i.val ≤ steps.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < steps.val.length),
        Calculus.GoalPlan.isOpen (goalPlanStepOf steps.val[j]) = false)
  · intro i ⟨hi, hprefix⟩
    unfold native.goal.plan.first_open_id_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ gps, hgps ⟩
      step with goal_plan_is_open_implements as ⟨ b, hb ⟩
      split
      · rename_i hbt
        have hopen : Calculus.GoalPlan.isOpen (goalPlanStepOf gps) = true := by
          rw [← hb]; exact hbt
        simp only [WP.spec_ok, Option.map_some, Calculus.GoalPlan.current]
        rw [find_drop_eq_none (steps.val.map goalPlanStepOf) i.val]
        · have hdrop : (steps.val.map goalPlanStepOf).drop i.val =
              goalPlanStepOf gps :: (steps.val.map goalPlanStepOf).drop (i.val + 1) := by
            rw [List.drop_eq_getElem_cons (by simp; scalar_tac)]
            simp [hgps]
          rw [hdrop, List.find?_cons, hopen]
          simp [goalPlanStepOf]
        · intro j hj hj'
          have hj'' : j < steps.val.length := by simpa using hj'
          simpa [List.getElem_map] using hprefix j hj hj''
      · rename_i hbf
        have hclosed : Calculus.GoalPlan.isOpen (goalPlanStepOf gps) = false := by
          rw [← hb]; cases b <;> simp_all
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this; rwa [← hgps]
    · rename_i hge
      simp only [WP.spec_ok, Option.map_none, Calculus.GoalPlan.current]
      symm
      rw [Option.map_eq_none_iff, List.find?_eq_none]
      intro st hst
      obtain ⟨gps, hgps, rfl⟩ := List.mem_map.mp hst
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hgps
      simp [hprefix j (by scalar_tac) hj]
  · exact ⟨hi, hprefix⟩

theorem goal_plan_first_open_id_spec (steps : Slice native.goal.plan.GoalPlanStep) :
    native.goal.plan.first_open_id steps ⦃ r =>
      r.map (·.val) = (Calculus.GoalPlan.current (steps.val.map goalPlanStepOf)).map (·.id) ⦄ :=
  goal_plan_first_open_id_loop_spec steps 0#usize (by simp) (by intro j hj; simp at hj)

theorem goal_plan_any_open_gated_loop_spec (steps : Slice native.goal.plan.GoalPlanStep)
    (i : Usize) (hi : i.val ≤ steps.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < steps.val.length),
      (Calculus.GoalPlan.isOpen (goalPlanStepOf steps.val[j]) &&
        (goalPlanStepOf steps.val[j]).gated) = false) :
    native.goal.plan.any_open_gated_loop steps i ⦃ b =>
      b = (steps.val.map goalPlanStepOf).any (fun s => Calculus.GoalPlan.isOpen s && s.gated) ⦄ := by
  unfold native.goal.plan.any_open_gated_loop
  apply loop.spec_decr_nat (fun i : Usize => steps.val.length - i.val)
    (fun i : Usize => i.val ≤ steps.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < steps.val.length),
        (Calculus.GoalPlan.isOpen (goalPlanStepOf steps.val[j]) &&
          (goalPlanStepOf steps.val[j]).gated) = false)
  · intro i ⟨hi, hprefix⟩
    unfold native.goal.plan.any_open_gated_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ gps, hgps ⟩
      step with goal_plan_is_open_implements as ⟨ b, hb ⟩
      split
      · rename_i hbt
        split
        · rename_i hgated
          simp only [WP.spec_ok]
          symm
          rw [List.any_eq_true]
          exact ⟨goalPlanStepOf gps,
            List.mem_map.mpr ⟨gps, by rw [hgps]; exact List.getElem_mem _, rfl⟩,
            by rw [← hb, hbt]; simp [goalPlanStepOf, hgated]⟩
        · rename_i hngated
          have hgf : gps.gated = false := by cases h : gps.gated <;> simp_all
          step as ⟨ i', hi' ⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'
          by_cases hji : j < i.val
          · exact hprefix j hji hj'
          · have : j = i.val := by scalar_tac
            subst this; rw [← hgps]; simp [goalPlanStepOf, hgf]
      · rename_i hbf
        have hcf : Calculus.GoalPlan.isOpen (goalPlanStepOf gps) = false := by
          rw [← hb]; cases b <;> simp_all
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this; rw [← hgps, hcf]; rfl
    · rename_i hge
      simp only [WP.spec_ok]
      symm
      rw [Bool.eq_false_iff]
      intro hany
      obtain ⟨st, hst, htrue⟩ := List.any_eq_true.mp hany
      obtain ⟨gps, hgps, rfl⟩ := List.mem_map.mp hst
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hgps
      rw [hprefix j (by scalar_tac) hj] at htrue
      cases htrue
  · exact ⟨hi, hprefix⟩

theorem goal_plan_any_open_gated_spec (steps : Slice native.goal.plan.GoalPlanStep) :
    native.goal.plan.any_open_gated steps ⦃ b =>
      b = (steps.val.map goalPlanStepOf).any (fun s => Calculus.GoalPlan.isOpen s && s.gated) ⦄ :=
  goal_plan_any_open_gated_loop_spec steps 0#usize (by simp) (by intro j hj; simp at hj)

theorem goal_plan_all_open_or_passed_loop_spec (steps : Slice native.goal.plan.GoalPlanStep)
    (i : Usize) (hi : i.val ≤ steps.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < steps.val.length),
      (Calculus.GoalPlan.isOpen (goalPlanStepOf steps.val[j]) ||
        Calculus.GoalPlan.isPassed (goalPlanStepOf steps.val[j])) = true) :
    native.goal.plan.all_open_or_passed_loop steps i ⦃ b =>
      b = (steps.val.map goalPlanStepOf).all
        (fun s => Calculus.GoalPlan.isOpen s || Calculus.GoalPlan.isPassed s) ⦄ := by
  unfold native.goal.plan.all_open_or_passed_loop
  apply loop.spec_decr_nat (fun i : Usize => steps.val.length - i.val)
    (fun i : Usize => i.val ≤ steps.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < steps.val.length),
        (Calculus.GoalPlan.isOpen (goalPlanStepOf steps.val[j]) ||
          Calculus.GoalPlan.isPassed (goalPlanStepOf steps.val[j])) = true)
  · intro i ⟨hi, hprefix⟩
    unfold native.goal.plan.all_open_or_passed_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ gps, hgps ⟩
      step with goal_plan_is_open_implements as ⟨ b, hb ⟩
      split
      · rename_i hbt
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this; rw [← hgps, ← hb, hbt]; rfl
      · rename_i hbf
        have hcf : Calculus.GoalPlan.isOpen (goalPlanStepOf gps) = false := by
          rw [← hb]; cases b <;> simp_all
        step with goal_plan_is_passed_implements as ⟨ b1, hb1 ⟩
        split
        · rename_i hb1t
          step as ⟨ i', hi' ⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'
          by_cases hji : j < i.val
          · exact hprefix j hji hj'
          · have : j = i.val := by scalar_tac
            subst this; rw [← hgps, ← hb1, hb1t]; simp
        · rename_i hb1f
          have hpf : Calculus.GoalPlan.isPassed (goalPlanStepOf gps) = false := by
            rw [← hb1]; cases b1 <;> simp_all
          simp only [WP.spec_ok]
          symm
          rw [Bool.eq_false_iff]
          intro hall
          have hmem := (List.all_eq_true.mp hall) (goalPlanStepOf gps)
            (List.mem_map.mpr ⟨gps, by rw [hgps]; exact List.getElem_mem _, rfl⟩)
          simp [hcf, hpf] at hmem
    · rename_i hge
      simp only [WP.spec_ok]
      symm
      rw [List.all_eq_true]
      intro st hst
      obtain ⟨gps, hgps, rfl⟩ := List.mem_map.mp hst
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hgps
      exact hprefix j (by scalar_tac) hj
  · exact ⟨hi, hprefix⟩

theorem goal_plan_all_open_or_passed_spec (steps : Slice native.goal.plan.GoalPlanStep) :
    native.goal.plan.all_open_or_passed steps ⦃ b =>
      b = (steps.val.map goalPlanStepOf).all
        (fun s => Calculus.GoalPlan.isOpen s || Calculus.GoalPlan.isPassed s) ⦄ :=
  goal_plan_all_open_or_passed_loop_spec steps 0#usize (by simp) (by intro j hj; simp at hj)

theorem goal_plan_closes_of_loop_spec (steps : Slice native.goal.plan.GoalPlanStep)
    (out : alloc.vec.Vec policy.Close) (i : Usize)
    (hi : i.val ≤ steps.val.length)
    (hout : out.val = (steps.val.take i.val).map (·.close)) :
    native.goal.plan.closes_of_loop steps out i ⦃ r => r.val = steps.val.map (·.close) ⦄ := by
  unfold native.goal.plan.closes_of_loop
  apply loop.spec_decr_nat
    (fun st : alloc.vec.Vec policy.Close × Usize => steps.val.length - st.2.val)
    (fun st : alloc.vec.Vec policy.Close × Usize =>
      st.2.val ≤ steps.val.length ∧ st.1.val = (steps.val.take st.2.val).map (·.close))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    dsimp only at hi hout
    unfold native.goal.plan.closes_of_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ gps, hgps ⟩
      have hlen_out : out.val.length < Usize.max := by
        have hlen_s : steps.val.length ≤ Usize.max := steps.property
        have hlt' : i.val < steps.val.length := by scalar_tac
        have hlen_eq : out.val.length = i.val := by
          rw [hout, List.length_map, List.length_take]; omega
        omega
      cases hcl : gps.close <;>
        (simp only [Std.bind_ok]
         step as ⟨ out1, hout1 ⟩
         step as ⟨ i2, hi2 ⟩
         refine ⟨by scalar_tac, ?_, by scalar_tac⟩
         rw [hout1, hout, hi2,
             List.take_add_one, List.getElem?_eq_getElem (by scalar_tac), Option.toList_some,
             List.map_append, List.map_singleton, ← hgps, hcl])
    · rename_i hge
      have hieq : i.val = steps.val.length := by scalar_tac
      simp only [WP.spec_ok, hout, hieq, List.take_length]
  · exact ⟨hi, hout⟩

theorem goal_plan_closes_of_spec (steps : Slice native.goal.plan.GoalPlanStep) :
    native.goal.plan.closes_of steps ⦃ r => r.val = steps.val.map (·.close) ⦄ :=
  goal_plan_closes_of_loop_spec steps (alloc.vec.Vec.new policy.Close) 0#usize
    (by simp) (by simp [alloc.vec.Vec.new])

theorem goal_plan_named_loop_spec (p : native.goal.plan.GoalPlan)
    (out : alloc.vec.Vec U64) (i : Usize)
    (hi : i.val ≤ p.steps.val.length)
    (hout : out.val.map (·.val) =
      (((p.steps.val.take i.val).map goalPlanStepOf).filter (fun st => !st.gated)).map (·.id)) :
    native.goal.plan.named_loop p out i ⦃ r =>
      r.val.map (·.val) = Calculus.GoalPlan.named (goalPlanOf p) ⦄ := by
  unfold native.goal.plan.named_loop
  apply loop.spec_decr_nat
    (fun st : alloc.vec.Vec U64 × Usize => p.steps.val.length - st.2.val)
    (fun st : alloc.vec.Vec U64 × Usize =>
      st.2.val ≤ p.steps.val.length ∧
      st.1.val.map (·.val) =
        (((p.steps.val.take st.2.val).map goalPlanStepOf).filter (fun s => !s.gated)).map (·.id))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    dsimp only at hi hout
    unfold native.goal.plan.named_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ gps, hgps ⟩
      have hlen_out : out.val.length < Usize.max := by
        have hlen_p : p.steps.val.length ≤ Usize.max := p.steps.property
        have hlt' : i.val < p.steps.val.length := by scalar_tac
        have hlen_le : out.val.length ≤ i.val := by
          have h1 : (out.val.map (·.val)).length = out.val.length := List.length_map _
          rw [← h1, hout, List.length_map]
          have h2 := List.length_filter_le (fun s : Calculus.GoalPlan.Step => !s.gated)
            ((p.steps.val.take i.val).map goalPlanStepOf)
          rw [List.length_map, List.length_take] at h2
          omega
        omega
      have hstep : p.steps.val.take (i.val + 1) = p.steps.val.take i.val ++ [gps] := by
        rw [List.take_add_one, List.getElem?_eq_getElem (by scalar_tac), Option.toList_some, hgps]
      split
      · rename_i hgated
        step as ⟨ i2, hi2 ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi2, hstep, List.map_append, List.map_singleton, List.filter_append,
            List.filter_cons, List.filter_nil]
        simp [goalPlanStepOf, hgated, hout]
      · rename_i hngated
        have hgf : gps.gated = false := by cases h : gps.gated <;> simp_all
        step as ⟨ out1, hout1 ⟩
        step as ⟨ i2, hi2 ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi2, hout1, List.map_append, List.map_singleton, hout, hstep, List.map_append,
            List.map_singleton, List.filter_append, List.filter_cons, List.filter_nil]
        simp [goalPlanStepOf, hgf]
    · rename_i hge
      have hieq : i.val = p.steps.val.length := by scalar_tac
      simp only [WP.spec_ok, hout, hieq, List.take_length, Calculus.GoalPlan.named, goalPlanOf]
  · exact ⟨hi, hout⟩

theorem goal_plan_named_implements (p : native.goal.plan.GoalPlan) :
    native.goal.plan.named p ⦃ r =>
      r.val.map (·.val) = Calculus.GoalPlan.named (goalPlanOf p) ⦄ :=
  goal_plan_named_loop_spec p (alloc.vec.Vec.new U64) 0#usize
    (by simp) (by simp [alloc.vec.Vec.new])

theorem goal_plan_snap_loop_spec (p : native.goal.plan.GoalPlan)
    (step_ids : alloc.vec.Vec U64) (opens i : Usize)
    (hi : i.val ≤ p.steps.val.length)
    (hids : step_ids.val.map (·.val) = ((p.steps.val.take i.val).map goalPlanStepOf).map (·.id))
    (hopens : opens.val = (((p.steps.val.take i.val).map goalPlanStepOf).filter
      Calculus.GoalPlan.isOpen).length) :
    native.goal.plan.snap_loop p step_ids opens i ⦃ r =>
      r.1 = p.read ∧ r.2.1 = p.run ∧ r.2.2.1 = p.steps ∧ r.2.2.2.1 = p.facts ∧
      r.2.2.2.2.1.val.map (·.val) = Calculus.GoalPlan.ids (goalPlanOf p) ∧
      r.2.2.2.2.2.val = ((goalPlanOf p).steps.filter Calculus.GoalPlan.isOpen).length ⦄ := by
  unfold native.goal.plan.snap_loop
  apply loop.spec_decr_nat
    (fun st : alloc.vec.Vec U64 × Usize × Usize => p.steps.val.length - st.2.2.val)
    (fun st : alloc.vec.Vec U64 × Usize × Usize =>
      st.2.2.val ≤ p.steps.val.length ∧
      st.1.val.map (·.val) = ((p.steps.val.take st.2.2.val).map goalPlanStepOf).map (·.id) ∧
      st.2.1.val = (((p.steps.val.take st.2.2.val).map goalPlanStepOf).filter
        Calculus.GoalPlan.isOpen).length)
  · rintro ⟨step_ids, opens, i⟩ ⟨hi, hids, hopens⟩
    dsimp only at hi hids hopens
    unfold native.goal.plan.snap_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ gps, hgps ⟩
      have hlen_p : p.steps.val.length ≤ Usize.max := p.steps.property
      have hlen_ids : step_ids.val.length < Usize.max := by
        have h1 : (step_ids.val.map (·.val)).length = step_ids.val.length := List.length_map _
        rw [← h1, hids, List.length_map, List.length_map, List.length_take]
        scalar_tac
      have hopens_lt : opens.val < Usize.max := by
        have hle := List.length_filter_le Calculus.GoalPlan.isOpen
          ((p.steps.val.take i.val).map goalPlanStepOf)
        rw [List.length_map, List.length_take] at hle
        rw [hopens]
        scalar_tac
      step as ⟨ step_ids1, hids1 ⟩
      step with goal_plan_is_open_implements as ⟨ b, hb ⟩
      have hstep : p.steps.val.take (i.val + 1) = p.steps.val.take i.val ++ [gps] := by
        rw [List.take_add_one, List.getElem?_eq_getElem (by scalar_tac), Option.toList_some, hgps]
      split
      · rename_i hbt
        step as ⟨ opens1, hopens1 ⟩
        step as ⟨ i2, hi2 ⟩
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · rw [hi2, hids1, List.map_append, List.map_singleton, hids, hstep,
              List.map_append, List.map_singleton, List.map_append, List.map_singleton]
          rfl
        · rw [hi2, hopens1, hopens, hstep, List.map_append, List.map_singleton,
              List.filter_append, List.filter_cons, List.filter_nil, ← hb, hbt]
          simp
      · rename_i hbf
        have hcf : Calculus.GoalPlan.isOpen (goalPlanStepOf gps) = false := by
          rw [← hb]; cases b <;> simp_all
        step as ⟨ i2, hi2 ⟩
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · rw [hi2, hids1, List.map_append, List.map_singleton, hids, hstep,
              List.map_append, List.map_singleton, List.map_append, List.map_singleton]
          rfl
        · rw [hi2, hopens, hstep, List.map_append, List.map_singleton,
              List.filter_append, List.filter_cons, List.filter_nil, hcf]
          simp
    · rename_i hge
      have hieq : i.val = p.steps.val.length := by scalar_tac
      simp only [WP.spec_ok, hids, hopens, hieq, List.take_length, Calculus.GoalPlan.ids,
                 goalPlanOf, and_self]
  · exact ⟨hi, hids, hopens⟩

theorem goal_plan_snap_implements (p : native.goal.plan.GoalPlan) :
    native.goal.plan.snap p ⦃ r =>
      goalPlanSnapOf r = Calculus.GoalPlan.snap (goalPlanOf p) ⦄ := by
  unfold native.goal.plan.snap
  step with goal_plan_snap_loop_spec p (alloc.vec.Vec.new U64) 0#usize 0#usize
    (by simp) (by simp [alloc.vec.Vec.new]) (by simp) as ⟨ h1, h2, h3, h4, h5, h6 ⟩
  subst h1 h2 h3 h4
  step with goal_plan_named_implements as ⟨ bare, hbare ⟩
  simp only [WP.spec_ok, goalPlanSnapOf, Calculus.GoalPlan.snap, goalPlanOf]
  congr 1

private theorem vec_deref_val {α : Type} (v : alloc.vec.Vec α) :
    (alloc.vec.Vec.deref v).val = v.val := by
  simp [alloc.vec.Vec.deref]

theorem goal_plan_offer_implements (p : native.goal.plan.GoalPlan) :
    native.goal.plan.offer p ⦃ r =>
      goalPlanOfferOf r = Calculus.GoalPlan.offer (goalPlanOf p) ⦄ := by
  unfold native.goal.plan.offer Calculus.GoalPlan.offer goalPlanOf
  cases hread : p.read
  · simp [goalPlanOfferOf]
  · simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte]
    step as ⟨ emp, hemp ⟩
    have hemp_iff : emp = (p.steps.val.map goalPlanStepOf).isEmpty := by
      cases hs : p.steps.val with
      | nil =>
        have : p.steps.length = 0 := by simp [alloc.vec.Vec.length, hs]
        cases emp <;> simp_all
      | cons a rest =>
        have : p.steps.length ≠ 0 := by simp [alloc.vec.Vec.length, hs]
        cases emp <;> simp_all
    split
    · rename_i hempt
      rw [← hemp_iff, hempt]
      simp [goalPlanOfferOf]
    · rename_i hempf
      have hempm : (p.steps.val.map goalPlanStepOf).isEmpty = false := by
        rw [← hemp_iff]; cases emp <;> simp_all
      simp only [hempm, Bool.false_eq_true, ↓reduceIte]
      cases hclosed : p.facts.run_closed
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step with goal_plan_first_open_id_spec as ⟨ o, ho ⟩
        rw [vec_deref_val] at ho
        cases o with
        | none =>
          have hcur : Calculus.GoalPlan.current (p.steps.val.map goalPlanStepOf) = none := by
            simpa [Option.map_eq_none_iff] using ho.symm
          unfold Calculus.GoalPlan.current at hcur
          rw [List.find?_eq_none] at hcur
          have hany : (p.steps.val.map goalPlanStepOf).any Calculus.GoalPlan.isOpen = false := by
            rw [Bool.eq_false_iff]
            intro h
            obtain ⟨st, hst, hop⟩ := List.any_eq_true.mp h
            exact hcur st hst hop
          simp [hany, goalPlanOfferOf]
        | some id =>
          cases hc : Calculus.GoalPlan.current (p.steps.val.map goalPlanStepOf) with
          | none => simp [hc] at ho
          | some st =>
            unfold Calculus.GoalPlan.current at hc
            have hany : (p.steps.val.map goalPlanStepOf).any Calculus.GoalPlan.isOpen = true :=
              List.any_eq_true.mpr ⟨st, List.mem_of_find?_eq_some hc, List.find?_some hc⟩
            simp only [Option.isNone_some, Bool.false_eq_true,
                       ↓reduceIte, hany, Bool.not_true]
            step with goal_plan_any_open_gated_spec as ⟨ g, hg ⟩
            rw [vec_deref_val] at hg
            split
            · rename_i hgt
              rw [← hg, hgt]
              simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte]
              cases hrep : p.facts.repinned
              · simp only [Bool.false_eq_true, ↓reduceIte]
                step with goal_plan_all_open_or_passed_spec as ⟨ a, ha ⟩
                rw [vec_deref_val] at ha
                simp only [WP.spec_ok, goalPlanOfferOf, ha, Bool.not_false, Bool.true_and]
              · simp [goalPlanOfferOf]
            · rename_i hgf
              have hgf' : (p.steps.val.map goalPlanStepOf).any
                  (fun s => Calculus.GoalPlan.isOpen s && s.gated) = false := by
                rw [← hg]; cases g <;> simp_all
              simp [hgf', goalPlanOfferOf]
      · simp [goalPlanOfferOf]

theorem goal_plan_approve_implements (shown now : U64) :
    native.goal.plan.approve shown now ⦃ r =>
      r = Calculus.GoalPlan.approve shown.val now.val ⦄ := by
  unfold native.goal.plan.approve Calculus.GoalPlan.approve
  simp only [WP.spec_ok]
  by_cases h : shown = now
  · subst h; simp
  · have hv : shown.val ≠ now.val := by intro hv; apply h; scalar_tac
    simp [h, hv]

private theorem closes_no_open_of_current_none (steps : List native.goal.plan.GoalPlanStep)
    (hcur : Calculus.GoalPlan.current (steps.map goalPlanStepOf) = none) :
    ¬ ∃ c ∈ steps.map (·.close), c = .Open := by
  unfold Calculus.GoalPlan.current at hcur
  rw [List.find?_eq_none] at hcur
  rintro ⟨c, hc, rfl⟩
  obtain ⟨st, hst, hcl⟩ := List.mem_map.mp hc
  have hnot := hcur (goalPlanStepOf st) (List.mem_map.mpr ⟨st, hst, rfl⟩)
  simp [Calculus.GoalPlan.isOpen, goalPlanStepOf, goalPlanCloseOf, hcl] at hnot

private theorem closes_all_passed_iff (steps : List native.goal.plan.GoalPlanStep) :
    (∀ c ∈ steps.map (·.close), c = .Passed) ↔
      (steps.map goalPlanStepOf).all Calculus.GoalPlan.isPassed = true := by
  rw [List.all_eq_true]
  constructor
  · intro h st hst
    obtain ⟨gps, hgps, rfl⟩ := List.mem_map.mp hst
    have hcl := h gps.close (List.mem_map.mpr ⟨gps, hgps, rfl⟩)
    simp [Calculus.GoalPlan.isPassed, goalPlanStepOf, goalPlanCloseOf, hcl]
  · intro h c hc
    obtain ⟨gps, hgps, rfl⟩ := List.mem_map.mp hc
    have hp := h (goalPlanStepOf gps) (List.mem_map.mpr ⟨gps, hgps, rfl⟩)
    unfold Calculus.GoalPlan.isPassed goalPlanStepOf goalPlanCloseOf at hp
    cases hcl : gps.close <;> simp [hcl] at hp ⊢

theorem goal_plan_verdict_implements (s : native.goal.plan.GoalPlanSnap)
    (p : native.goal.plan.GoalPlan) :
    native.goal.plan.verdict s p ⦃ r =>
      goalPlanVerdictOf r = Calculus.GoalPlan.verdict (goalPlanSnapOf s) (goalPlanOf p) ⦄ := by
  unfold native.goal.plan.verdict Calculus.GoalPlan.verdict goalPlanOf goalPlanSnapOf
  cases hread : p.read
  · simp [goalPlanVerdictOf]
  · simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte]
    split
    · rename_i hne
      have hvne : p.run.val ≠ s.run.val := by
        intro hv
        have heq : p.run = s.run := by scalar_tac
        simp [heq] at hne
      simp [hvne, goalPlanVerdictOf]
    · rename_i heq
      have hveq : p.run.val = s.run.val := by simpa using heq
      simp only [hveq, ne_eq, not_true_eq_false, ↓reduceIte]
      step with goal_plan_kept_spec as ⟨ k, hk ⟩
      split
      · rename_i hkt
        have hkept : Calculus.GoalPlan.kept (goalPlanSnapOf s) (goalPlanOf p) = true := by
          rw [← hk]; exact hkt
        simp only [goalPlanSnapOf, goalPlanOf, hread, hveq] at hkept
        simp only [hkept, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
        step with goal_plan_first_open_id_spec as ⟨ o, ho ⟩
        rw [vec_deref_val] at ho
        cases o with
        | some id =>
          cases hcur : Calculus.GoalPlan.current (p.steps.val.map goalPlanStepOf) with
          | none => simp [hcur] at ho
          | some st =>
            simp only [hcur, Option.map_some, Option.some.injEq] at ho
            simp [goalPlanVerdictOf, ho]
        | none =>
          have hcur : Calculus.GoalPlan.current (p.steps.val.map goalPlanStepOf) = none := by
            simpa [Option.map_eq_none_iff] using ho.symm
          rw [hcur]
          dsimp only
          step with goal_plan_closes_of_spec as ⟨ closes, hcloses ⟩
          rw [vec_deref_val] at hcloses
          step with Writfold.Core.Policy.summary_spec as ⟨ sum, hsum ⟩
          unfold Writfold.Core.Policy.SummarySpec at hsum
          rw [vec_deref_val, hcloses] at hsum
          have hno_open := closes_no_open_of_current_none p.steps.val hcur
          have hnil_iff : p.steps.val.map (·.close) = [] ↔
              (p.steps.val.map goalPlanStepOf).isEmpty = true := by
            cases p.steps.val <;> simp
          by_cases hnil : p.steps.val.map (·.close) = []
          · have hempty := hnil_iff.mp hnil
            simp only [hnil, ↓reduceIte] at hsum
            subst hsum
            simp [hempty, goalPlanVerdictOf]
          · have hnem : (p.steps.val.map goalPlanStepOf).isEmpty = false := by
              cases h : (p.steps.val.map goalPlanStepOf).isEmpty with
              | false => rfl
              | true => exact absurd (hnil_iff.mpr h) hnil
            simp only [hnil, hno_open, false_or, ↓reduceIte] at hsum
            simp only [hnem, Bool.false_eq_true, ↓reduceIte]
            cases hreq : p.facts.required_present
            · simp only [hreq, ↓reduceIte] at hsum
              subst hsum
              cases p.facts.run_closed <;> simp [goalPlanVerdictOf]
            · simp only [hreq, Bool.true_eq_false, Bool.false_eq_true, ↓reduceIte, Bool.not_true] at hsum ⊢
              by_cases hpin : p.facts.pin = .Moved
              · simp only [hpin, ↓reduceIte, decide_true] at hsum ⊢
                subst hsum
                simp [goalPlanVerdictOf]
              · simp only [hpin, ↓reduceIte, decide_false, Bool.false_eq_true] at hsum ⊢
                cases hst : p.facts.stale
                · simp only [hst, Bool.false_eq_true, ↓reduceIte] at hsum ⊢
                  by_cases hex : p.facts.repinned = true ∨
                      ∃ c ∈ p.steps.val.map (·.close), c ≠ .Passed
                  · simp only [hex, ↓reduceIte] at hsum
                    subst hsum
                    have hcond : (p.facts.repinned ||
                        !(p.steps.val.map goalPlanStepOf).all
                          (Calculus.GoalPlan.good (goalPlanSnapOf s))) = true := by
                      rcases hex with hrep | ⟨c, hc, hne⟩
                      · simp [hrep]
                      · rw [Bool.or_eq_true, Bool.not_eq_true', Bool.eq_false_iff]
                        right
                        intro hall
                        have hallp : (p.steps.val.map goalPlanStepOf).all
                            Calculus.GoalPlan.isPassed = true := by
                          rw [List.all_eq_true]
                          intro st hst
                          exact Calculus.GoalPlan.good_passed _ st
                            ((List.all_eq_true.mp hall) st hst)
                        exact hne ((closes_all_passed_iff p.steps.val).mpr hallp c hc)
                    simp only [goalPlanSnapOf] at hcond
                    simp only [WP.spec_ok, hcond, ↓reduceIte, goalPlanVerdictOf]
                  · simp only [hex, ↓reduceIte] at hsum
                    subst hsum
                    push Not at hex
                    have hrepf : p.facts.repinned = false := by
                      cases h : p.facts.repinned <;> simp_all
                    have hallp : (p.steps.val.map goalPlanStepOf).all
                        Calculus.GoalPlan.isPassed = true :=
                      (closes_all_passed_iff p.steps.val).mp hex.2
                    step with goal_plan_all_covered_spec as ⟨ cov, hcov ⟩
                    rw [vec_deref_val] at hcov
                    have hgood_eq : (p.steps.val.map goalPlanStepOf).all
                        (Calculus.GoalPlan.good (goalPlanSnapOf s)) = cov := by
                      rw [hcov]
                      apply Bool.eq_iff_iff.mpr
                      simp only [List.all_eq_true, Calculus.GoalPlan.good, Bool.and_eq_true]
                      constructor
                      · intro h x hx; exact (h x hx).2
                      · intro h x hx; exact ⟨(List.all_eq_true.mp hallp) x hx, h x hx⟩
                    simp only [goalPlanSnapOf] at hgood_eq
                    cases cov
                    · simp [hrepf, hgood_eq, goalPlanVerdictOf]
                    · simp [hrepf, hgood_eq, goalPlanVerdictOf]
                · simp only [hst, ↓reduceIte] at hsum ⊢
                  subst hsum
                  simp [goalPlanVerdictOf]
      · rename_i hkf
        have hkept : Calculus.GoalPlan.kept (goalPlanSnapOf s) (goalPlanOf p) = false := by
          rw [← hk]; cases k <;> simp_all
        simp only [goalPlanSnapOf, goalPlanOf, hread, hveq] at hkept
        simp [hkept, goalPlanVerdictOf]

theorem goal_plan_fact_implements (v : native.goal.plan.GoalPlanVerdict) :
    native.goal.plan.fact v ⦃ r =>
      goalPlanFactOf r = Calculus.GoalPlan.fact (goalPlanVerdictOf v) ⦄ := by
  unfold native.goal.plan.fact Calculus.GoalPlan.fact goalPlanVerdictOf goalPlanFactOf
  cases v <;> simp

theorem goal_plan_reached_implements (s : native.goal.plan.GoalPlanSnap)
    (p : native.goal.plan.GoalPlan) :
    native.goal.plan.reached s p ⦃ r =>
      r = Calculus.GoalPlan.reached (goalPlanSnapOf s) (goalPlanOf p) ⦄ := by
  unfold native.goal.plan.reached Calculus.GoalPlan.reached
  step with goal_plan_verdict_implements as ⟨ v, hv ⟩
  step with goal_plan_fact_implements as ⟨ f, hf ⟩
  rw [← hv, ← hf]
  cases f with
  | Met =>
    simp only [goalPlanFactOf, goalPlanSnapOf, WP.spec_ok, decide_true, Bool.true_and,
               Std.bind_ok, ite_true]
    by_cases h : 0 < s.opens.val
    · have h' : s.opens > 0#usize := by scalar_tac
      simp [h, h']
    · have h' : ¬(s.opens > 0#usize) := by scalar_tac
      simp [h, h']
  | Unmet => simp [goalPlanFactOf]
  | Unknown => simp [goalPlanFactOf]

theorem goal_plan_may_claim_implements (v : native.goal.plan.GoalPlanVerdict) :
    native.goal.plan.may_claim v ⦃ r =>
      r = Calculus.GoalPlan.mayClaim (goalPlanVerdictOf v) ⦄ := by
  unfold native.goal.plan.may_claim Calculus.GoalPlan.mayClaim goalPlanVerdictOf
  cases v <;> simp

theorem goal_plan_claims_implements (check : Option native.goal.plan.GoalPlanSnap)
    (p : native.goal.plan.GoalPlan) :
    native.goal.plan.claims check p ⦃ r =>
      r = Calculus.GoalPlan.claims (check.map goalPlanSnapOf) (goalPlanOf p) ⦄ := by
  unfold native.goal.plan.claims Calculus.GoalPlan.claims
  cases check with
  | none => simp
  | some s =>
    step with goal_plan_verdict_implements as ⟨ v, hv ⟩
    step with goal_plan_may_claim_implements as ⟨ c, hc ⟩
    simp [hc, hv]

private theorem lead_drop_add (l : List Calculus.GoalPlan.Step) (k : Nat)
    (h : ∀ j (hj : j < k) (hj' : j < l.length), Calculus.GoalPlan.isOpen l[j] = false)
    (hke : k ≤ l.length) :
    Calculus.GoalPlan.lead l = k + Calculus.GoalPlan.lead (l.drop k) := by
  induction k generalizing l with
  | zero => simp
  | succ k ih =>
    cases l with
    | nil => simp at hke
    | cons a rest =>
      have ha : Calculus.GoalPlan.isOpen a = false := h 0 (Nat.zero_lt_succ k) (Nat.zero_lt_succ _)
      simp only [Calculus.GoalPlan.lead, ha, Bool.false_eq_true, ↓reduceIte, List.drop_succ_cons]
      have hrec := ih rest (fun j hj hj' => h (j + 1) (Nat.succ_lt_succ hj) (Nat.succ_lt_succ hj'))
        (Nat.le_of_succ_le_succ hke)
      omega

theorem goal_plan_told_loop_spec (p : native.goal.plan.GoalPlan) (i : Usize)
    (hi : i.val ≤ p.steps.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < p.steps.val.length),
      Calculus.GoalPlan.isOpen (goalPlanStepOf p.steps.val[j]) = false) :
    native.goal.plan.told_loop p i ⦃ r =>
      r.map goalPlanPlaceOf = Calculus.GoalPlan.told (goalPlanOf p) ⦄ := by
  unfold native.goal.plan.told_loop
  apply loop.spec_decr_nat (fun i : Usize => p.steps.val.length - i.val)
    (fun i : Usize => i.val ≤ p.steps.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < p.steps.val.length),
        Calculus.GoalPlan.isOpen (goalPlanStepOf p.steps.val[j]) = false)
  · intro i ⟨hi, hprefix⟩
    unfold native.goal.plan.told_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ gps, hgps ⟩
      step with goal_plan_is_open_implements as ⟨ b, hb ⟩
      split
      · rename_i hbt
        have hopen : Calculus.GoalPlan.isOpen (goalPlanStepOf gps) = true := by
          rw [← hb]; exact hbt
        step as ⟨ i2, hi2 ⟩
        simp only [WP.spec_ok, Option.map_some, Calculus.GoalPlan.told, goalPlanOf,
                   Calculus.GoalPlan.current]
        have hp' : ∀ j (hj : j < i.val) (hj' : j < (p.steps.val.map goalPlanStepOf).length),
            Calculus.GoalPlan.isOpen (p.steps.val.map goalPlanStepOf)[j] = false := by
          intro j hj hj'
          have hj'' : j < p.steps.val.length := by simpa using hj'
          simpa [List.getElem_map] using hprefix j hj hj''
        have hdrop : (p.steps.val.map goalPlanStepOf).drop i.val =
            goalPlanStepOf gps :: (p.steps.val.map goalPlanStepOf).drop (i.val + 1) := by
          rw [List.drop_eq_getElem_cons (by simp; scalar_tac)]
          simp [hgps]
        rw [find_drop_eq_none _ i.val hp', hdrop, List.find?_cons, hopen]
        have hlead : Calculus.GoalPlan.lead (p.steps.val.map goalPlanStepOf) = i.val := by
          rw [lead_drop_add _ i.val hp' (by simp; scalar_tac), hdrop]
          simp [Calculus.GoalPlan.lead, hopen]
        simp [goalPlanPlaceOf, goalPlanStepOf, hlead, hi2, alloc.vec.Vec.length]
      · rename_i hbf
        have hclosed : Calculus.GoalPlan.isOpen (goalPlanStepOf gps) = false := by
          rw [← hb]; cases b <;> simp_all
        step as ⟨ i2, hi2 ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this; rwa [← hgps]
    · rename_i hge
      simp only [WP.spec_ok, Option.map_none, Calculus.GoalPlan.told, goalPlanOf,
                 Calculus.GoalPlan.current]
      have hnone : (p.steps.val.map goalPlanStepOf).find? Calculus.GoalPlan.isOpen = none := by
        rw [List.find?_eq_none]
        intro st hst
        obtain ⟨gps, hgps, rfl⟩ := List.mem_map.mp hst
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hgps
        simp [hprefix j (by scalar_tac) hj]
      simp [hnone]
  · exact ⟨hi, hprefix⟩

theorem goal_plan_told_implements (p : native.goal.plan.GoalPlan) :
    native.goal.plan.told p ⦃ r =>
      r.map goalPlanPlaceOf = Calculus.GoalPlan.told (goalPlanOf p) ⦄ :=
  goal_plan_told_loop_spec p 0#usize (by simp) (by intro j hj; simp at hj)

theorem goal_plan_passes_implements (s : Option gate.Standing) :
    native.goal.plan.passes s ⦃ r =>
      r = Calculus.GoalPlan.passes (goalPlanStandingOf s) ⦄ := by
  unfold native.goal.plan.passes Calculus.GoalPlan.passes goalPlanStandingOf
  rcases s with _ | s1
  · simp
  · rcases s1 with st | _ | _
    · cases st <;> simp
    · simp
    · simp

theorem goal_plan_unsure_implements (s : Option gate.Standing) :
    native.goal.plan.unsure s ⦃ r =>
      r = Calculus.GoalPlan.unsure (goalPlanStandingOf s) ⦄ := by
  unfold native.goal.plan.unsure Calculus.GoalPlan.unsure goalPlanStandingOf
  rcases s with _ | s1
  · simp
  · rcases s1 with st | _ | _
    · cases st <;> simp
    · simp
    · simp

theorem goal_plan_gates_fact_loop_spec (standings : Slice (Option gate.Standing))
    (all_pass all_pass_or_unsure : Bool) (i : Usize)
    (hi : i.val ≤ standings.val.length)
    (hp : all_pass = ((standings.val.take i.val).map goalPlanStandingOf).all
      Calculus.GoalPlan.passes)
    (hu : all_pass_or_unsure = ((standings.val.take i.val).map goalPlanStandingOf).all
      (fun s => Calculus.GoalPlan.passes s || Calculus.GoalPlan.unsure s)) :
    native.goal.plan.gates_fact_loop standings all_pass all_pass_or_unsure i ⦃ r =>
      r.1 = (standings.val.map goalPlanStandingOf).all Calculus.GoalPlan.passes ∧
      r.2 = (standings.val.map goalPlanStandingOf).all
        (fun s => Calculus.GoalPlan.passes s || Calculus.GoalPlan.unsure s) ⦄ := by
  unfold native.goal.plan.gates_fact_loop
  apply loop.spec_decr_nat
    (fun st : Bool × Bool × Usize => standings.val.length - st.2.2.val)
    (fun st : Bool × Bool × Usize =>
      st.2.2.val ≤ standings.val.length ∧
      st.1 = ((standings.val.take st.2.2.val).map goalPlanStandingOf).all
        Calculus.GoalPlan.passes ∧
      st.2.1 = ((standings.val.take st.2.2.val).map goalPlanStandingOf).all
        (fun s => Calculus.GoalPlan.passes s || Calculus.GoalPlan.unsure s))
  · rintro ⟨ap, apu, i⟩ ⟨hi, hp, hu⟩
    unfold native.goal.plan.gates_fact_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ o, ho ⟩
      step with goal_plan_passes_implements as ⟨ bp, hbp ⟩
      have hstep : standings.val.take (i.val + 1) = standings.val.take i.val ++ [o] := by
        rw [List.take_add_one, List.getElem?_eq_getElem (by scalar_tac), Option.toList_some, ho]
      split
      · rename_i hbpt
        step as ⟨ i2, hi2 ⟩
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · rw [hi2, hstep, List.map_append, List.map_singleton, List.all_append, List.all_cons,
              List.all_nil, ← hp, ← hbp, hbpt]; simp
        · rw [hi2, hstep, List.map_append, List.map_singleton, List.all_append, List.all_cons,
              List.all_nil, ← hu, ← hbp, hbpt]; simp
      · rename_i hbpf
        have hpf : Calculus.GoalPlan.passes (goalPlanStandingOf o) = false := by
          rw [← hbp]; cases bp <;> simp_all
        step with goal_plan_unsure_implements as ⟨ bu, hbu ⟩
        split
        · rename_i hbut
          have hut : Calculus.GoalPlan.unsure (goalPlanStandingOf o) = true := by
            rw [← hbu]; exact hbut
          step as ⟨ i2, hi2 ⟩
          refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
          · rw [hi2, hstep, List.map_append, List.map_singleton, List.all_append, List.all_cons,
                List.all_nil, hpf]; simp
          · rw [hi2, hstep, List.map_append, List.map_singleton, List.all_append, List.all_cons,
                List.all_nil, ← hu, hpf, hut]; simp
        · rename_i hbuf
          have huf : Calculus.GoalPlan.unsure (goalPlanStandingOf o) = false := by
            rw [← hbu]; cases bu <;> simp_all
          step as ⟨ i2, hi2 ⟩
          refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
          · rw [hi2, hstep, List.map_append, List.map_singleton, List.all_append, List.all_cons,
                List.all_nil, hpf]; simp
          · rw [hi2, hstep, List.map_append, List.map_singleton, List.all_append, List.all_cons,
                List.all_nil, hpf, huf]; simp
    · rename_i hge
      have hieq : i.val = standings.val.length := by scalar_tac
      simp only [WP.spec_ok]
      dsimp only at hp hu
      rw [hp, hu, hieq, List.take_length]
      exact ⟨rfl, rfl⟩
  · exact ⟨hi, hp, hu⟩

theorem goal_plan_gates_fact_implements (standings : Slice (Option gate.Standing)) :
    native.goal.plan.gates_fact standings ⦃ r =>
      goalPlanFactOf r = Calculus.GoalPlan.gatesFact (standings.val.map goalPlanStandingOf) ⦄ := by
  unfold native.goal.plan.gates_fact Calculus.GoalPlan.gatesFact
  step with core.slice.Slice.is_empty_spec as ⟨ emp, hemp ⟩
  have hemp_iff : emp = (standings.val.map goalPlanStandingOf).isEmpty := by
    cases hs : standings.val with
    | nil =>
      have : standings.length = 0 := by simp [Slice.length, hs]
      cases emp <;> simp_all
    | cons a rest =>
      have : standings.length ≠ 0 := by simp [Slice.length, hs]
      cases emp <;> simp_all
  split
  · rename_i hempt
    rw [← hemp_iff, hempt]
    simp [goalPlanFactOf]
  · rename_i hempf
    have hnem : (standings.val.map goalPlanStandingOf).isEmpty = false := by
      rw [← hemp_iff]; cases emp <;> simp_all
    simp only [hnem, Bool.false_eq_true, ↓reduceIte]
    step with goal_plan_gates_fact_loop_spec standings true true 0#usize
      (by simp) (by simp) (by simp) as ⟨ ap, apu, hp, hu ⟩
    cases ap
    · cases apu
      · simp [← hp, ← hu, goalPlanFactOf]
      · simp [← hp, ← hu, goalPlanFactOf]
    · simp [← hp, goalPlanFactOf]

end Writfold.Core.Conform
