import Calculus.PlanSet
import Writfold.Guard
import Writfold.Conform.Words

/-!
# `plan.set`, the requirement that a run has a plan (#1722)

Links `guard::require::{want_has, names_wanted, holds, plan_set}` to
`Calculus.PlanSet`, and proves the cross-kernel theorems beside
`guard::require::step_fact` (`step_met_without_plan`, `planned_step_met`).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def planLookedOf : guard.require.Looked → Calculus.PlanSet.Looked
  | .No => .no
  | .Failed => .failed
  | .Read => .read

def planOriginOf : guard.require.Origin → Calculus.PlanSet.Origin
  | .Project => .project
  | .Given => .given

def planSpliceOf (s : guard.require.Spliced) : Calculus.PlanSet.Splice :=
  ⟨s.template.val, planOriginOf s.origin, s.required, s.reads, s.snapshot⟩

theorem want_has_loop_spec (want : Slice U32) (t : U32) (i : Usize)
    (hi : i.val ≤ want.val.length)
    (hpre : ∀ j (hj : j < i.val) (hj' : j < want.val.length), want.val[j].val ≠ t.val) :
    guard.require.want_has_loop want t i ⦃ b =>
      b = (want.val.map (·.val)).contains t.val ⦄ := by
  unfold guard.require.want_has_loop
  apply loop.spec_decr_nat (fun i : Usize => want.val.length - i.val)
    (fun i : Usize => i.val ≤ want.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < want.val.length), want.val[j].val ≠ t.val)
  · intro k ⟨hk, hpk⟩
    unfold guard.require.want_has_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < want.val.length := by scalar_tac
      step as ⟨x, hx⟩
      split
      · rename_i heq
        simp only [WP.spec_ok]
        have hmem : t.val ∈ want.val.map (·.val) :=
          List.mem_map.mpr ⟨x, by rw [hx]; exact List.getElem_mem hkl, by scalar_tac⟩
        simp [List.contains_iff_mem, hmem]
      · rename_i hne
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this
          rw [← hx]
          intro hv
          apply hne
          scalar_tac
    · rename_i hge
      simp only [WP.spec_ok]
      have hlen : k.val = want.val.length := by scalar_tac
      have hnot : t.val ∉ want.val.map (·.val) := by
        intro hm
        obtain ⟨x, hx, hxv⟩ := List.mem_map.mp hm
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hx
        exact hpk j (by omega) hj hxv
      simp [List.contains_iff_mem, hnot]
  · exact ⟨hi, hpre⟩

theorem want_has_spec (want : Slice U32) (t : U32) :
    guard.require.want_has want t ⦃ b => b = (want.val.map (·.val)).contains t.val ⦄ :=
  want_has_loop_spec want t 0#usize (by simp) (by intro j hj; simp at hj)

theorem names_wanted_implements (want : Slice U32) (s : guard.require.Spliced) :
    guard.require.names_wanted want s ⦃ b =>
      b = Calculus.PlanSet.names (want.val.map (·.val)) (planSpliceOf s) ⦄ := by
  unfold guard.require.names_wanted
  rcases s with ⟨t, o, r, rd, sn⟩
  cases o with
  | Given => simp [WP.spec_ok, Calculus.PlanSet.names, planSpliceOf, planOriginOf]
  | Project =>
    cases r with
    | true => simp [WP.spec_ok, Calculus.PlanSet.names, planSpliceOf, planOriginOf]
    | false =>
      simp only [bind_ok, ↓reduceIte, Bool.false_eq_true]
      apply WP.spec_mono (want_has_spec want t)
      intro b hb
      simp [hb, Calculus.PlanSet.names, planSpliceOf, planOriginOf]

theorem plan_set_holds_implements (want : Slice U32) (s : guard.require.Spliced) :
    guard.require.holds want s ⦃ f =>
      factTri f = Calculus.PlanSet.holds (want.val.map (·.val)) (planSpliceOf s) ⦄ := by
  unfold guard.require.holds
  rcases s with ⟨t, o, r, rd, sn⟩
  cases rd with
  | false => simp [WP.spec_ok, Calculus.PlanSet.holds, factTri, planSpliceOf]
  | true =>
    simp only [↓reduceIte]
    step with names_wanted_implements as ⟨b, hb⟩
    unfold Calculus.PlanSet.holds
    rw [← hb]
    cases b <;> cases sn <;> simp [WP.spec_ok, factTri, planSpliceOf]

theorem plan_set_loop_spec (want : Slice U32) (ss : Slice guard.require.Spliced)
    (saw : Bool) (i : Usize) (hi : i.val ≤ ss.val.length)
    (hnoMet : ∀ j (hj : j < i.val) (hj' : j < ss.val.length),
      Calculus.PlanSet.holds (want.val.map (·.val)) (planSpliceOf ss.val[j]) ≠ .yes)
    (hsaw : saw = true ↔ ∃ j, ∃ hj : j < i.val, ∃ hj' : j < ss.val.length,
      Calculus.PlanSet.holds (want.val.map (·.val)) (planSpliceOf ss.val[j]) = .unknown) :
    guard.require.plan_set_loop want ss saw i ⦃ f =>
      factTri f = Calculus.PlanSet.anyFact
        ((ss.val.map planSpliceOf).map (Calculus.PlanSet.holds (want.val.map (·.val)))) ⦄ := by
  unfold guard.require.plan_set_loop
  apply loop.spec_decr_nat (fun x : Bool × Usize => ss.val.length - x.2.val)
    (fun x : Bool × Usize => x.2.val ≤ ss.val.length ∧
      (∀ j (hj : j < x.2.val) (hj' : j < ss.val.length),
        Calculus.PlanSet.holds (want.val.map (·.val)) (planSpliceOf ss.val[j]) ≠ .yes) ∧
      (x.1 = true ↔ ∃ j, ∃ hj : j < x.2.val, ∃ hj' : j < ss.val.length,
        Calculus.PlanSet.holds (want.val.map (·.val)) (planSpliceOf ss.val[j]) = .unknown))
  · rintro ⟨saw', k⟩ ⟨hk, hnm, hsw⟩
    dsimp only at hk hnm hsw
    unfold guard.require.plan_set_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < ss.val.length := by scalar_tac
      step as ⟨s, hs⟩
      step with plan_set_holds_implements as ⟨f, hf⟩
      cases f with
      | Met =>
        simp only [WP.spec_ok]
        have hmem : Calculus.Tri.yes ∈
            (ss.val.map planSpliceOf).map (Calculus.PlanSet.holds (want.val.map (·.val))) :=
          List.mem_map.mpr ⟨planSpliceOf s,
            List.mem_map.mpr ⟨s, by rw [hs]; exact List.getElem_mem hkl, rfl⟩,
            by simpa [factTri] using hf.symm⟩
        have hany : ((ss.val.map planSpliceOf).map
            (Calculus.PlanSet.holds (want.val.map (·.val)))).any Calculus.PlanSet.isYes = true :=
          List.any_eq_true.mpr ⟨.yes, hmem, rfl⟩
        unfold Calculus.PlanSet.anyFact
        rw [hany]
        rfl
      | Unmet =>
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · intro j hj hj'
          by_cases hjk : j < k.val
          · exact hnm j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hs, ← hf]; simp [factTri]
        · rw [hsw]
          constructor
          · rintro ⟨j, hj, hj', hu⟩; exact ⟨j, by scalar_tac, hj', hu⟩
          · rintro ⟨j, hj, hj', hu⟩
            by_cases hjk : j < k.val
            · exact ⟨j, hjk, hj', hu⟩
            · have : j = k.val := by scalar_tac
              subst this; rw [← hs, ← hf] at hu; simp [factTri] at hu
      | Unknown =>
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · intro j hj hj'
          by_cases hjk : j < k.val
          · exact hnm j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hs, ← hf]; simp [factTri]
        · simp only [true_iff]
          exact ⟨k.val, by scalar_tac, hkl, by rw [← hs, ← hf]; rfl⟩
    · rename_i hge
      have hlen : k.val = ss.val.length := by scalar_tac
      have hnoYes : ((ss.val.map planSpliceOf).map
          (Calculus.PlanSet.holds (want.val.map (·.val)))).any Calculus.PlanSet.isYes = false := by
        cases ha : ((ss.val.map planSpliceOf).map
            (Calculus.PlanSet.holds (want.val.map (·.val)))).any Calculus.PlanSet.isYes
        · rfl
        · rw [List.any_eq_true] at ha
          obtain ⟨t, ht, hiy⟩ := ha
          obtain ⟨sp, hsp, rfl⟩ := List.mem_map.mp ht
          obtain ⟨s, hs, rfl⟩ := List.mem_map.mp hsp
          obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hs
          have hty : Calculus.PlanSet.holds (want.val.map (·.val)) (planSpliceOf ss.val[j]) = .yes := by
            cases hv : Calculus.PlanSet.holds (want.val.map (·.val)) (planSpliceOf ss.val[j]) <;>
              simp [hv, Calculus.PlanSet.isYes] at hiy ⊢
          exact absurd hty (hnm j (by omega) hj)
      cases saw' with
      | true =>
        simp only [↓reduceIte, WP.spec_ok]
        obtain ⟨j, _, hj', hu⟩ := hsw.mp rfl
        have hanyU : ((ss.val.map planSpliceOf).map
            (Calculus.PlanSet.holds (want.val.map (·.val)))).any Calculus.PlanSet.isUnknown = true :=
          List.any_eq_true.mpr ⟨.unknown,
            List.mem_map.mpr ⟨planSpliceOf ss.val[j],
              List.mem_map.mpr ⟨ss.val[j], List.getElem_mem hj', rfl⟩, hu⟩, rfl⟩
        unfold Calculus.PlanSet.anyFact
        rw [hnoYes, hanyU]
        rfl
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
        have hnoU : ((ss.val.map planSpliceOf).map
            (Calculus.PlanSet.holds (want.val.map (·.val)))).any Calculus.PlanSet.isUnknown = false := by
          cases ha : ((ss.val.map planSpliceOf).map
              (Calculus.PlanSet.holds (want.val.map (·.val)))).any Calculus.PlanSet.isUnknown
          · rfl
          · rw [List.any_eq_true] at ha
            obtain ⟨t, ht, hiu⟩ := ha
            obtain ⟨sp, hsp, rfl⟩ := List.mem_map.mp ht
            obtain ⟨s, hs, rfl⟩ := List.mem_map.mp hsp
            obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hs
            have htu : Calculus.PlanSet.holds (want.val.map (·.val)) (planSpliceOf ss.val[j]) = .unknown := by
              cases hv : Calculus.PlanSet.holds (want.val.map (·.val)) (planSpliceOf ss.val[j]) <;>
                simp [hv, Calculus.PlanSet.isUnknown] at hiu ⊢
            have hbad := hsw.mpr ⟨j, by omega, hj, htu⟩
            cases hbad
        unfold Calculus.PlanSet.anyFact
        rw [hnoYes, hnoU]
        rfl
  · exact ⟨hi, hnoMet, hsaw⟩

/-- `guard::require::plan_set` implements `Calculus.PlanSet.planSet`. -/
theorem plan_set_implements (read : guard.require.Looked) (want : Slice U32)
    (ss : Slice guard.require.Spliced) :
    guard.require.plan_set read want ss ⦃ f =>
      factTri f = Calculus.PlanSet.planSet (planLookedOf read)
        (want.val.map (·.val)) (ss.val.map planSpliceOf) ⦄ := by
  unfold guard.require.plan_set
  cases read with
  | No => simp [WP.spec_ok, factTri, Calculus.PlanSet.planSet, planLookedOf]
  | Failed => simp [WP.spec_ok, factTri, Calculus.PlanSet.planSet, planLookedOf]
  | Read =>
    apply WP.spec_mono (plan_set_loop_spec want ss false 0#usize (by simp)
      (by intro j hj; simp at hj) (by simp))
    intro f hf
    simpa [Calculus.PlanSet.planSet, planLookedOf] using hf

/-- A run without a plan meets `step.met`, whatever it did. -/
theorem step_met_without_plan (cur : Bool) (owed : Usize) :
    guard.require.step_fact .Read false cur owed ⦃ f => f = .Met ⦄ := by
  apply WP.spec_mono (Core.Guard.step_fact_met_iff .Read false cur owed)
  intro f hf
  exact hf.mpr ⟨rfl, Or.inl rfl⟩

/-- Beside a met `plan.set`, `step.met` is met only when the plan has no
current step or the step owes nothing: never for want of a plan. -/
theorem planned_step_met (l : guard.require.Looked) (want : Slice U32)
    (ss : Slice guard.require.Spliced) (cur : Bool) (owed : Usize)
    (h : guard.require.plan_set l want ss = ok .Met) :
    guard.require.step_fact l (Calculus.PlanSet.planned (ss.val.map planSpliceOf)) cur owed ⦃ f =>
      f = .Met ↔ (cur = false ∨ owed.val = 0) ⦄ := by
  have hps := plan_set_implements l want ss
  rw [h] at hps
  simp only [WP.spec_ok, factTri] at hps
  have hcal : Calculus.PlanSet.planSet (planLookedOf l)
      (want.val.map (·.val)) (ss.val.map planSpliceOf) = .yes := hps.symm
  have hl : l = .Read := by
    have := ((Calculus.PlanSet.plan_set_met_iff _ _ _).mp hcal).1
    cases l <;> simp [planLookedOf] at this ⊢
  have hp := Calculus.PlanSet.set_is_planned _ _ _ hcal
  apply WP.spec_mono (Core.Guard.step_fact_met_iff l
    (Calculus.PlanSet.planned (ss.val.map planSpliceOf)) cur owed)
  intro f hf
  rw [hf, hp, hl]
  simp

end Writfold.Core.Conform
