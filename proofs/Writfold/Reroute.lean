import Extracted.WritfoldCore.Reroute
import Writfold.Premise
/-! # Named-parent revision admission and deterministic traversal (#110) -/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Reroute

theorem admit_spec (b : reroute.Basis) (e : Slice U8) (p : Option (Slice U8)) :
    reroute.admit b e p ⦃ r => r = true ↔ e.val ≠ [] ∧ p.map (·.val) = some e.val ∧
      b.open ∧ b.clean ∧ b.flat ∧ b.pinned ∧ b.policy_same ∧ b.permutation ∧ b.changed ⦄ := by
  unfold reroute.admit
  step with Premise.revision_held_iff as ⟨q, hq⟩
  simp only [← and_assoc, ← hq]
  cases q <;> simp only [bind_ok, ↓reduceIte, Bool.false_eq_true, WP.spec_ok]
  all_goals (try split_ifs) <;> simp_all

theorem admit_total (b : reroute.Basis) (e : Slice U8) (p : Option (Slice U8)) :
    reroute.admit b e p ⦃ _ => True ⦄ :=
  WP.spec_mono (admit_spec b e p) (fun _ _ => trivial)

theorem next_spec (n k : Usize) (ok : Bool) :
    reroute.next n k ok ⦃ r => r = if n.val = 0 then
      (if k.val = 0 ∧ ok then some false else none)
      else if k.val = 1 then some true else none ⦄ := by
  unfold reroute.next
  split_ifs <;> simp_all [WP.spec_ok]

theorem next_total (n k : Usize) (ok : Bool) : reroute.next n k ok ⦃ _ => True ⦄ :=
  WP.spec_mono (next_spec n k ok) (fun _ _ => trivial)

theorem segment_spec (p s e : U64) (f : Bool) :
    reroute.segment p s e f ⦃ r => r = true ↔ p.val ≤ s.val ∧ s.val ≤ e.val ∧ f ⦄ := by
  unfold reroute.segment
  split_ifs <;> simp_all [WP.spec_ok]

theorem segment_total (p s e : U64) (f : Bool) :
    reroute.segment p s e f ⦃ _ => True ⦄ :=
  WP.spec_mono (segment_spec p s e f) (fun _ _ => trivial)

theorem inherit_spec (a b c : Bool) :
    reroute.inherit a b c ⦃ r => r = true ↔ (a = false ∨ b ∨ c) ⦄ := by
  cases a <;> cases b <;> cases c <;> simp [reroute.inherit, WP.spec_ok]

theorem inherit_total (a b c : Bool) : reroute.inherit a b c ⦃ _ => True ⦄ :=
  WP.spec_mono (inherit_spec a b c) (fun _ _ => trivial)

theorem settled_spec (p r c : Bool) :
    reroute.settled p r c ⦃ v => v = true ↔ (p = false ∨ (r ∧ c = false)) ⦄ := by
  cases p <;> cases r <;> cases c <;> simp [reroute.settled, WP.spec_ok]

theorem settled_total (p r c : Bool) : reroute.settled p r c ⦃ _ => True ⦄ :=
  WP.spec_mono (settled_spec p r c) (fun _ _ => trivial)

end Writfold.Core.Reroute
