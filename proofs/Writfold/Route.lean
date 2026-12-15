import Extracted.WritfoldCore.Route
import Calculus.Route
/-!
# Exact route permutation (#110)

At each destination we have checked both the placement there and the
presence of its original occupant somewhere in the proposal.
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Calculus (replan replanAt)

namespace Writfold.Core.Route

abbrev Slot := Usize × Bool

def indices (order : Slice Usize) : List Nat := order.val.map (·.val)

theorem listed_spec (order : Slice Usize) (source : Usize) :
    route.listed order source ⦃ r => r = true ↔ source.val ∈ indices order ⦄ := by
  unfold route.listed route.listed_loop
  apply loop.spec_decr_nat (fun i : Usize => order.val.length - i.val)
    (fun i : Usize => source.val ∈ (order.val.drop i.val).map (·.val) ↔ source.val ∈ indices order)
  · intro i hi
    unfold route.listed_loop.body
    dsimp only
    split
    · have hl : i.val < order.val.length := by scalar_tac
      step as ⟨k, hk⟩
      rw [List.drop_eq_getElem_cons hl, ← hk, List.map_cons, List.mem_cons] at hi
      split
      · rename_i he
        simp [← hi, he]
      · have ne : source.val ≠ k.val := by scalar_tac
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        rw [hj]
        simpa only [ne, false_or] using hi
    · have he : order.val.length ≤ i.val := by scalar_tac
      rw [List.drop_eq_nil_of_le he] at hi
      simp [← hi]
  · simp [indices]

theorem listed_total (order : Slice Usize) (source : Usize) :
    route.listed order source ⦃ _ => True ⦄ :=
  WP.spec_mono (listed_spec order source) (fun _ _ => trivial)

theorem permutation_loop_spec (slots : Slice Slot) (order : Slice Usize)
    (len : slots.val.length = order.val.length) :
    route.permutation_loop slots order 0#usize ⦃ r => r = true ↔ replan slots.val (indices order) ⦄ := by
  unfold route.permutation_loop
  apply loop.spec_decr_nat (fun i : Usize => slots.val.length - i.val)
    (fun i : Usize => ∀ k hk, k < i.val → replanAt slots.val (indices order) k hk)
  · intro i hi
    unfold route.permutation_loop.body
    dsimp only
    split
    · have hl : i.val < slots.val.length := by scalar_tac
      have reject (bad : ¬ replanAt slots.val (indices order) i.val hl) :
          false = true ↔ replan slots.val (indices order) :=
        ⟨by simp, fun h => (bad (h.2 i.val hl)).elim⟩
      have advance (ok : replanAt slots.val (indices order) i.val hl) (j : Usize)
          (hj : j.val = i.val + 1) :
          (∀ k hk, k < j.val → replanAt slots.val (indices order) k hk) ∧
          slots.val.length - j.val < slots.val.length - i.val := by
        refine ⟨?_, by omega⟩
        intro k hk lt
        by_cases he : k = i.val
        · subst k; exact ok
        · exact hi k hk (by omega)
      step with listed_spec as ⟨found, hf⟩
      split
      case isFalse h =>
        simp only [WP.spec_ok]
        exact reject (fun v => h (hf.mpr v.1))
      have mem := hf.mp (by assumption)
      step as ⟨src, hs⟩
      have at_i : (indices order)[i.val]? = some src.val := by
        simp [indices, List.getElem?_eq_getElem (show i.val < order.val.length by omega), hs]
      split
      · have bound : slots.val.length ≤ src.val := by scalar_tac
        simp only [WP.spec_ok]
        apply reject
        simp [replanAt, at_i, List.getElem?_eq_none bound]
      have bound : src.val < slots.val.length := by scalar_tac
      step as ⟨p, hp⟩
      obtain ⟨root, fixed⟩ := p
      step as ⟨other, _, ho⟩
      have check : replanAt slots.val (indices order) i.val hl ↔
          other = root ∧ (fixed = true → src.val = i.val) := by
        simp only [replanAt, mem, true_and, at_i, Option.some.injEq, exists_eq_left',
          List.getElem?_eq_getElem bound, ← hp, ← ho, Option.map_some]
      split
      · simp only [WP.spec_ok]
        exact reject (fun v => (by scalar_tac : other ≠ root) (check.mp v).1)
      have eq : other = root := by scalar_tac
      split
      · split
        · simp only [WP.spec_ok]
          exact reject (fun v => (by scalar_tac : src.val ≠ i.val) ((check.mp v).2 (by assumption)))
        · step as ⟨j, hj⟩
          exact advance (check.mpr ⟨eq, fun _ => by scalar_tac⟩) j hj
      · rename_i free
        step as ⟨j, hj⟩
        exact advance (check.mpr ⟨eq, fun h => (free h).elim⟩) j hj
    · have he : slots.val.length ≤ i.val := by scalar_tac
      simp only [WP.spec_ok, true_iff]
      exact ⟨by simp [indices, len], fun k hk => hi k hk (by omega)⟩
  · simp

theorem permutation_spec (slots : Slice Slot) (order : Slice Usize) :
    route.permutation slots order ⦃ r => r = true ↔ replan slots.val (indices order) ⦄ := by
  unfold route.permutation
  dsimp only
  split
  · have bad : slots.val.length ≠ order.val.length := by scalar_tac
    simp [replan, indices, bad]
  · exact permutation_loop_spec slots order (by scalar_tac)

theorem permutation_total (slots : Slice Slot) (order : Slice Usize) :
    route.permutation slots order ⦃ _ => True ⦄ :=
  WP.spec_mono (permutation_spec slots order) (fun _ _ => trivial)

end Writfold.Core.Route
