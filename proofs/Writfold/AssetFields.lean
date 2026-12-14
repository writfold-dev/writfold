import Extracted.WritfoldCore.Ontology.AssetFields
import Writfold.Ontology
import Calculus.AssetFields
/-!
# Admission of extra asset keys (#419)

The search compares each argument with all three lists, even the prefix
already cleared. The suffix invariant keeps the original indices.
-/
open Aeneas Aeneas.Std Result
open writfold_core ontology.asset_fields
open Calculus (FieldProblem keyProblem assetFields)

namespace Writfold.Core.AssetFields

def problemOf : Problem → FieldProblem
  | .Unresolved => .unresolved
  | .Unchecked => .unchecked
  | .Invalid => .invalid
  | .Protected i => .reserved i.val
  | .Duplicate i => .duplicate i.val
  | .Undeclared i => .undeclared i.val

def InRange (n : Nat) : Option Problem → Prop
  | some (.Protected i) | some (.Duplicate i) | some (.Undeclared i) => i.val < n
  | _ => True

theorem field_problem_loop_spec (keys reserved declared : Slice Usize) :
    field_problem_loop keys reserved declared 0#usize ⦃ r =>
      r.map problemOf = keys.val.zipIdx.findSome? (keyProblem keys.val reserved.val declared.val) ∧
      InRange keys.val.length r ⦄ := by
  let check := keyProblem keys.val reserved.val declared.val
  unfold field_problem_loop
  apply loop.spec_decr_nat (fun i : Usize => keys.val.length - i.val)
    (fun i : Usize => keys.val.zipIdx.findSome? check =
      ((keys.val.drop i.val).zipIdx i.val).findSome? check)
  · intro i hi
    unfold field_problem_loop.body
    dsimp only
    split
    · rename_i hlt
      have hl : i.val < keys.val.length := by scalar_tac
      step as ⟨k, hk⟩
      rw [List.drop_eq_getElem_cons hl, List.zipIdx_cons, List.findSome?_cons, ← hk] at hi
      step with Ontology.count_id_spec as ⟨p, hp⟩
      change p.val = reserved.val.count k at hp
      split
      · have h : k ∈ reserved.val := List.count_pos_iff.mp (by scalar_tac)
        simp [check, keyProblem, h] at hi
        simp only [WP.spec_ok]
        exact ⟨hi.symm, hl⟩
      have hr : k ∉ reserved.val := List.count_eq_zero.mp (by scalar_tac)
      step with Ontology.count_id_spec as ⟨s, hs⟩
      change s.val = keys.val.count k at hs
      split
      · have h : 1 < keys.val.count k := by scalar_tac
        simp [check, keyProblem, hr, h] at hi
        simp only [WP.spec_ok]
        exact ⟨hi.symm, hl⟩
      have hs' : ¬ 1 < keys.val.count k := by scalar_tac
      step with Ontology.count_id_spec as ⟨d, hd⟩
      change d.val = declared.val.count k at hd
      split
      · have h : k ∉ declared.val := List.count_eq_zero.mp (by scalar_tac)
        simp [check, keyProblem, hr, hs', h] at hi
        simp only [WP.spec_ok]
        exact ⟨hi.symm, hl⟩
      have h : k ∈ declared.val := List.count_pos_iff.mp (by scalar_tac)
      step as ⟨j, hj⟩
      refine ⟨?_, by scalar_tac⟩
      rw [hj]
      simpa [check, keyProblem, hr, hs', h] using hi
    · have he : keys.val.length ≤ i.val := by scalar_tac
      rw [List.drop_eq_nil_of_le he] at hi
      simp only [WP.spec_ok]
      exact ⟨hi.symm, trivial⟩
  · simp

/-- Exact result and safe diagnostic indices, without assumptions on the facts. -/
theorem field_problem_spec (listed : Bool) (hits : Usize) (rooted : Bool) (errors : Option Usize)
    (keys reserved declared : Slice Usize) :
    field_problem listed hits rooted errors keys reserved declared ⦃ r =>
      r.map problemOf = assetFields listed hits.val rooted (errors.map (·.val))
        keys.val reserved.val declared.val ∧ InRange keys.val.length r ⦄ := by
  unfold field_problem
  step with core.slice.Slice.is_empty_spec as ⟨e, he⟩
  split
  · have h : keys.val = [] := by simp_all [Slice.length]
    simp [assetFields, h, InRange]
  rename_i hne
  have hn : keys.val ≠ [] := by
    intro h; apply hne; rw [he]; simp [Slice.length, h]
  cases listed
  · simp [assetFields, hn, problemOf, InRange]
  simp only [↓reduceIte]
  split
  · have h : hits.val ≠ 1 := by scalar_tac
    simp [assetFields, hn, h, problemOf, InRange]
  have h : hits.val = 1 := by scalar_tac
  cases rooted
  · simp [assetFields, hn, problemOf, InRange]
  cases errors with
  | none => simp [assetFields, hn, h, problemOf, InRange]
  | some n =>
    cases hz : n.val with
    | zero => simpa [assetFields, hn, h, hz] using field_problem_loop_spec keys reserved declared
    | succ m => simp [assetFields, hn, h, hz, problemOf, InRange]

theorem field_problem_total (listed : Bool) (hits : Usize) (rooted : Bool) (errors : Option Usize)
    (keys reserved declared : Slice Usize) :
    field_problem listed hits rooted errors keys reserved declared ⦃ _ => True ⦄ :=
  WP.spec_mono (field_problem_spec listed hits rooted errors keys reserved declared) (fun _ _ => trivial)

end Writfold.Core.AssetFields
