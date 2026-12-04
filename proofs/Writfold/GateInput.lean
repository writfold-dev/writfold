import Extracted.WritfoldCore.Gate
import Extracted.WritfoldCore.Gate.Types
import Extracted.WritfoldCore.Types
import Writfold.Gate
import Writfold.GatePremise

/-!
# Gate inputs (#116)

Theorems over the Aeneas translation of `writfold_core::gate::input`
(`docs/rfcs/2026-12-04-gate-inputs.md`): a command gate may declare the
files and directories its checker reads beside its definition; their
membership and bytes enter the definition digest (a tested boundary).

- `every_spec`, `whole_spec`: the inputs read whole exactly when every
  declared input was listed and every member read.
- `gate_input_unlisted_never_whole`, `gate_input_unread_never_whole`: one
  input that was not listed, or one member that did not read, is enough
  (law U): the definition binds nothing.
- `held_spec`: the inputs held across a run exactly when they read whole
  again, with the same member paths and the same bytes, in order.
- `gate_input_membership_drift`, `gate_input_config_drift`,
  `gate_input_unread_after`: a member added, removed or renamed, other
  bytes, or inputs that no longer read: not held.
- `outcome_spec`, `gate_input_moved_never_pass`, `gate_input_held_refines`:
  inputs that did not hold make the outcome never a pass; inputs that held
  change nothing.

Each named theorem unfolds the function it is about, so a mutant of that
function breaks the theorem itself (`proofs/mutants.py`).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.GateInput

/-! ## `every` and `whole` -/

theorem every_loop_spec (fs : Slice Bool) (i : Usize)
    (hi : i.val ≤ fs.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < fs.val.length), fs.val[j] = true) :
    gate.input.every_loop fs i ⦃ b => b = true ↔ ∀ x ∈ fs.val, x = true ⦄ := by
  unfold gate.input.every_loop
  apply loop.spec_decr_nat (fun i : Usize => fs.val.length - i.val)
    (fun i : Usize => i.val ≤ fs.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < fs.val.length), fs.val[j] = true)
  · intro i ⟨hi, hprefix⟩
    unfold gate.input.every_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ x, hx ⟩
      have hmem : fs.val[i.val]'(by scalar_tac) ∈ fs.val := List.getElem_mem _
      split
      · rename_i hbt
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this
          rw [← hx, hbt]
      · rename_i hbt
        simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_forall]
        exact ⟨_, hmem, by rw [← hx]; simpa using hbt⟩
    · rename_i hge
      simp only [WP.spec_ok, true_iff]
      intro x hx
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hx
      exact hprefix j (by scalar_tac) hj
  · exact ⟨hi, hprefix⟩

/-- Every flag holds. -/
theorem every_spec (fs : Slice Bool) :
    gate.input.every fs ⦃ b => b = true ↔ ∀ x ∈ fs.val, x = true ⦄ := by
  unfold gate.input.every
  exact every_loop_spec fs 0#usize (by simp) (by intro j hj; simp at hj)

/-- `every` never fails, for any input. -/
theorem every_total (fs : Slice Bool) : gate.input.every fs ⦃ _ => True ⦄ :=
  WP.spec_mono (every_spec fs) (fun _ _ => trivial)

/-- The inputs read whole exactly when every declared input was listed and
every member read. -/
theorem whole_spec (l m : Slice Bool) :
    gate.input.whole l m ⦃ b => b = true ↔
      (∀ x ∈ l.val, x = true) ∧ ∀ x ∈ m.val, x = true ⦄ := by
  unfold gate.input.whole
  step with every_spec as ⟨ b, hb ⟩
  split
  · rename_i h
    apply WP.spec_mono (every_spec m)
    intro c hc
    rw [hc]
    exact ⟨fun h2 => ⟨hb.mp h, h2⟩, fun h2 => h2.2⟩
  · rename_i h
    simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_and]
    intro hl
    exact absurd (hb.mpr hl) h

/-- `whole` never fails, for any input. -/
theorem whole_total (l m : Slice Bool) : gate.input.whole l m ⦃ _ => True ⦄ :=
  WP.spec_mono (whole_spec l m) (fun _ _ => trivial)

/-- A declared input that was not listed (missing, past the caps, a
listing that failed): the inputs are not whole. -/
theorem gate_input_unlisted_never_whole (l m : Slice Bool) (h : false ∈ l.val) :
    gate.input.whole l m ⦃ b => b = false ⦄ := by
  unfold gate.input.whole
  step with every_spec as ⟨ b, hb ⟩
  split
  · rename_i hbt
    exact absurd (hb.mp hbt false h) (by decide)
  · simp

/-- A member that did not read (a symbolic link, not a regular file, an
error): the inputs are not whole. -/
theorem gate_input_unread_never_whole (l m : Slice Bool) (h : false ∈ m.val) :
    gate.input.whole l m ⦃ b => b = false ⦄ := by
  unfold gate.input.whole
  step with every_spec as ⟨ b, hb ⟩
  split
  · apply WP.spec_mono (every_spec m)
    intro c hc
    cases c
    · rfl
    · exact absurd (hc.mp rfl false h) (by decide)
  · simp

/-! ## `held` -/

/-- The inputs held across a run exactly when they read whole again, with
the same member paths and the same bytes, in order. -/
theorem held_spec (p d pa da : Slice (alloc.vec.Vec U8)) (w : Bool) :
    gate.input.held p d pa da w ⦃ b => b = true ↔ w = true ∧
      p.val.map (·.val) = pa.val.map (·.val) ∧ d.val.map (·.val) = da.val.map (·.val) ⦄ := by
  unfold gate.input.held
  split
  · rename_i hw
    step with GatePremise.same_set_spec as ⟨ b, hb ⟩
    split
    · rename_i hbt
      apply WP.spec_mono (GatePremise.same_set_spec d da)
      intro c hc
      rw [hc]
      exact ⟨fun h => ⟨hw, hb.mp hbt, h⟩, fun h => h.2.2⟩
    · rename_i hbt
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_and]
      intro _ hp
      exact absurd (hb.mpr hp) hbt
  · rename_i hw
    simp [hw]

/-- `held` never fails, for any input. -/
theorem held_total (p d pa da : Slice (alloc.vec.Vec U8)) (w : Bool) :
    gate.input.held p d pa da w ⦃ _ => True ⦄ :=
  WP.spec_mono (held_spec p d pa da w) (fun _ _ => trivial)

/-- A member added, removed or renamed while the command ran: not held,
whatever the bytes say. -/
theorem gate_input_membership_drift (p d pa da : Slice (alloc.vec.Vec U8)) (w : Bool)
    (h : p.val.map (·.val) ≠ pa.val.map (·.val)) :
    gate.input.held p d pa da w ⦃ b => b = false ⦄ := by
  unfold gate.input.held
  split
  · step with GatePremise.same_set_spec as ⟨ b, hb ⟩
    split
    · rename_i hbt
      exact absurd (hb.mp hbt) h
    · simp
  · simp

/-- Other bytes under the same members (a configuration edited while the
command ran): not held. -/
theorem gate_input_config_drift (p d pa da : Slice (alloc.vec.Vec U8)) (w : Bool)
    (h : d.val.map (·.val) ≠ da.val.map (·.val)) :
    gate.input.held p d pa da w ⦃ b => b = false ⦄ := by
  unfold gate.input.held
  split
  · step with GatePremise.same_set_spec as ⟨ b, hb ⟩
    split
    · apply WP.spec_mono (GatePremise.same_set_spec d da)
      intro c hc
      cases c
      · rfl
      · exact absurd (hc.mp rfl) h
    · simp
  · simp

/-- Inputs that no longer read whole after the command: not held. -/
theorem gate_input_unread_after (p d pa da : Slice (alloc.vec.Vec U8)) :
    gate.input.held p d pa da false ⦃ b => b = false ⦄ := by
  unfold gate.input.held
  simp

/-! ## `outcome` -/

/-- `outcome` on the model: `outcome_kept` with inputs that did not hold
counted as a subject that moved. -/
theorem outcome_spec (e : gate.Ending) (moved answered : Bool) (k : gate.Kept) (h : Bool) :
    gate.input.outcome e moved answered k h ⦃ o =>
      o = Gate.keptOf (Gate.outcomeOf e (moved || !h) answered) k ⦄ := by
  unfold gate.input.outcome
  cases h
  · simpa using Gate.outcome_kept_spec e true answered k
  · simpa using Gate.outcome_kept_spec e moved answered k

/-- `outcome` never fails, for any input. -/
theorem outcome_total (e : gate.Ending) (moved answered : Bool) (k : gate.Kept) (h : Bool) :
    gate.input.outcome e moved answered k h ⦃ _ => True ⦄ :=
  WP.spec_mono (outcome_spec e moved answered k h) (fun _ _ => trivial)

/-- Inputs that did not hold while the command ran never let it pass,
whatever its exit status and evidence. -/
theorem gate_input_moved_never_pass (e : gate.Ending) (moved answered : Bool) (k : gate.Kept) :
    gate.input.outcome e moved answered k false ⦃ o => o ≠ .Pass ⦄ := by
  unfold gate.input.outcome
  simp only [Bool.false_eq_true, ite_false]
  apply WP.spec_mono (Gate.outcome_kept_spec e true answered k)
  intro o ho
  rw [ho]
  cases k <;> simp [Gate.keptOf, Gate.outcomeOf]

/-- Inputs that held change nothing: the outcome is `outcome_kept`'s. -/
theorem gate_input_held_refines (e : gate.Ending) (moved answered : Bool) (k : gate.Kept) :
    gate.input.outcome e moved answered k true ⦃ o =>
      o = Gate.keptOf (Gate.outcomeOf e moved answered) k ⦄ := by
  unfold gate.input.outcome
  simp only [ite_true]
  exact Gate.outcome_kept_spec e moved answered k

end Writfold.Core.GateInput
