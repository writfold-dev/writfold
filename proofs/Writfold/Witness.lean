import Extracted.WritfoldCore.Guard
import Extracted.WritfoldCore.Guard.Types
import Writfold.Guard
import Writfold.Outbound

/-!
# A refusal accounts for its call (#392)

Theorems over the Aeneas translation of `writfold_core::guard::call::witness`
and `carried`, the two kernels a refusal's text is built from: which member
is named as the cause, and how many members were refused only because they
share the call.

- `witness_spec`, `carried_loop_spec`, `carried_spec`: the tables, for every
  input.
- `carried_never_witness`: a member that passes alone, which is what
  `carried` counts, is never a witness.
- `decide_all_has_witness`: a guard-rule call that is not passed has a
  judged rule whose effect is a witness of it.
- `outbound_has_witness`: the same for the delivery guard's members.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Guard

/-- The witness rule, as a model. -/
def witnessOf (own call : guard.Decision) : Bool :=
  match call, own with
  | .Pass, _ => false
  | .Deny, .Deny => true
  | .Ask, .Ask => true
  | _, _ => false

theorem witnessOf_iff (own call : guard.Decision) :
    witnessOf own call = true ↔ call ≠ .Pass ∧ own = call := by
  cases own <;> cases call <;> simp [witnessOf]

/-- A member is a witness exactly when the call is not a pass and is the
member's own decision. -/
theorem witness_spec (own call : guard.Decision) :
    guard.call.witness own call ⦃ b => b = witnessOf own call ⦄ := by
  unfold guard.call.witness
  cases own <;> cases call <;> simp [witnessOf]

/-- A member that passes alone (what `carried` counts) is never a witness. -/
theorem carried_never_witness (call : guard.Decision) :
    guard.call.witness .Pass call ⦃ b => b = false ⦄ := by
  unfold guard.call.witness
  cases call <;> simp

/-- A member that passes alone. -/
def isPass : guard.Decision → Bool
  | .Pass => true
  | _ => false

/-- The carried count, as a model. -/
def carriedOf (owns : List guard.Decision) (call : guard.Decision) : Nat :=
  if isPass call then 0 else owns.countP isPass

theorem carried_loop_spec (owns : Slice guard.Decision) (count index : Usize)
    (hi : index.val ≤ owns.val.length)
    (hc : count.val = (owns.val.take index.val).countP isPass) :
    guard.call.carried_loop owns count index ⦃ n => n.val = owns.val.countP isPass ⦄ := by
  unfold guard.call.carried_loop
  apply loop.spec_decr_nat (fun p : Usize × Usize => owns.val.length - p.2.val)
    (fun p : Usize × Usize => p.2.val ≤ owns.val.length ∧
      p.1.val = (owns.val.take p.2.val).countP isPass)
  · rintro ⟨count, index⟩ ⟨hi, hc⟩
    unfold guard.call.carried_loop.body
    dsimp only at hi hc ⊢
    split
    · rename_i hlt
      have hil : index.val < owns.val.length := by scalar_tac
      have hle : count.val ≤ index.val := by
        rw [hc]
        exact List.countP_le_length.trans (by simp)
      have htake : owns.val.take (index.val + 1) = owns.val.take index.val ++ [owns.val[index.val]] := by
        rw [List.take_add_one, List.getElem?_eq_getElem hil, Option.toList_some]
      step as ⟨ x, hx ⟩
      have hx' : x = owns.val[index.val] := by simpa using hx
      cases hxc : x
      · simp only [bind_ok, ↓reduceIte]
        step as ⟨ c', hc' ⟩
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        have hi1 : i'.val = index.val + 1 := by scalar_tac
        rw [hi1, htake, List.countP_append, ← hc, ← hx', hxc, hc']
        simp [isPass]
      · simp only [bind_ok, ↓reduceIte, Bool.false_eq_true]
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        have hi1 : i'.val = index.val + 1 := by scalar_tac
        rw [hi1, htake, List.countP_append, ← hc, ← hx', hxc]
        simp [isPass]
      · simp only [bind_ok, ↓reduceIte, Bool.false_eq_true]
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        have hi1 : i'.val = index.val + 1 := by scalar_tac
        rw [hi1, htake, List.countP_append, ← hc, ← hx', hxc]
        simp [isPass]
    · rename_i hge
      simp only [WP.spec_ok]
      have hlen : index.val = owns.val.length := by scalar_tac
      rw [hc, hlen, List.take_length]
  · exact ⟨hi, hc⟩

/-- `carried` is none when the call passes, else the members that pass
alone, for every input. -/
theorem carried_spec (owns : Slice guard.Decision) (call : guard.Decision) :
    guard.call.carried owns call ⦃ n => n.val = carriedOf owns.val call ⦄ := by
  unfold guard.call.carried
  cases call
  · simp [carriedOf, isPass]
  · simp only [carriedOf, isPass, bind_ok, Bool.false_eq_true, ↓reduceIte]
    exact carried_loop_spec owns 0#usize 0#usize (by simp) (by simp)
  · simp only [carriedOf, isPass, bind_ok, Bool.false_eq_true, ↓reduceIte]
    exact carried_loop_spec owns 0#usize 0#usize (by simp) (by simp)

/-- At the guard rules: a call that is not passed has a judged rule
whose effect is a witness of the call's decision. -/
theorem decide_all_has_witness (rs : Slice guard.call.Ruled) :
    guard.call.decide_all rs ⦃ d => d ≠ .Pass →
      ∃ r ∈ rs.val, guard.call.witness (ruledOf r) d = ok true ⦄ := by
  apply WP.spec_mono (WP.spec_and (decide_all_pass_iff rs) (decide_all_deny_iff rs))
  rintro d ⟨hp, hd⟩ hne
  have hw : ∀ r, ruledOf r = d → d ≠ .Pass → guard.call.witness (ruledOf r) d = ok true := by
    intro r he hn
    rw [he]; cases d <;> simp_all [guard.call.witness]
  cases d with
  | Pass => exact absurd rfl hne
  | Deny =>
    obtain ⟨r, hr, hm, ha, hmet⟩ := hd.mp rfl
    refine ⟨r, hr, hw r ?_ hne⟩
    rcases r with ⟨m, a, met⟩
    simp_all [ruledOf, effectOf, actionOf]
  | Ask =>
    have hno : ¬ ∀ r ∈ rs.val, r.mode = .Audit ∨ r.met = true := fun h => hne (hp.mpr h)
    push Not at hno
    obtain ⟨r, hr, hm, hmet⟩ := hno
    refine ⟨r, hr, hw r ?_ hne⟩
    have hnd : ¬ (r.mode = .Enforce ∧ r.action = .Deny ∧ r.met = false) := fun h =>
      absurd (hd.mpr ⟨r, hr, h⟩) (by simp)
    rcases r with ⟨m, a, met⟩
    cases m <;> cases a <;> cases met <;> simp_all [ruledOf, effectOf, actionOf]

end Writfold.Core.Guard

namespace Writfold.Core.Delivery

open Writfold.Core.Guard (combineOf witnessOf)

theorem foldl_combine_mem (acc : guard.Decision) (xs : List guard.Decision) :
    xs.foldl combineOf acc = acc ∨ xs.foldl combineOf acc ∈ xs := by
  induction xs generalizing acc with
  | nil => exact Or.inl rfl
  | cons x xs ih =>
    rw [List.foldl_cons]
    rcases ih (combineOf acc x) with h | h
    · rw [h]
      cases acc <;> cases x <;> simp [combineOf]
    · exact Or.inr (List.mem_cons_of_mem _ h)

/-- At the delivery guard: a call that is not passed has a member
whose contribution is a witness of the call's decision. -/
theorem outbound_has_witness (cs : Slice delivery.outbound.Class) (p : delivery.outbound.Unclassified) :
    delivery.outbound.outbound cs p ⦃ d => d ≠ .Pass →
      ∃ c ∈ cs.val, guard.call.witness (contributionOf p c) d = ok true ⦄ := by
  apply WP.spec_mono (outbound_spec cs p)
  intro d hd hne
  rcases foldl_combine_mem .Pass (cs.val.map (contributionOf p)) with h | h
  · exact absurd (hd.trans h) hne
  · have h' : d ∈ cs.val.map (contributionOf p) := by rw [hd]; exact h
    obtain ⟨c, hc, he⟩ := List.mem_map.mp h'
    refine ⟨c, hc, ?_⟩
    rw [he]
    cases d <;> simp_all [guard.call.witness]

end Writfold.Core.Delivery
