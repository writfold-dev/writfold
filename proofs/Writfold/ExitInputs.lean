import Extracted.WritfoldCore.ExitInputs
import Calculus.ExitInputs
/-!
# Joining one exit declaration to one receipt (#429)

The prefix already emitted has distinct keys, each paired with that key's
recorded revision. Its length bounds every push. The calculus proves why
a first-match search is enough even if the supplied receipt is malformed.
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Calculus (exitInputs exitPairs)

namespace Writfold.Core.ExitInputs

abbrev Row := Usize × Usize

def inputsOf : exit_inputs.Inputs → Option (Option (List Row))
  | .Invalid => none
  | .Unknown => some none
  | .Known pairs => some (some pairs.val)

theorem blob_for_spec (record : Usize) (rows : Slice Row) :
    exit_inputs.blob_for record rows ⦃ r => r = rows.val.lookup record ⦄ := by
  unfold exit_inputs.blob_for exit_inputs.blob_for_loop
  apply loop.spec_decr_nat (fun i : Usize => rows.val.length - i.val)
    (fun i : Usize => (rows.val.drop i.val).lookup record = rows.val.lookup record)
  · intro i hi
    unfold exit_inputs.blob_for_loop.body
    dsimp only
    split
    · have hl : i.val < rows.val.length := by scalar_tac
      step as ⟨k, b, hp⟩
      rw [List.drop_eq_getElem_cons hl, ← hp] at hi
      split
      · rename_i he
        simpa [he] using hi
      · rename_i hn
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        rw [hj]
        have ne : (record == k) = false := beq_eq_false_iff_ne.mpr (Ne.symm hn)
        simpa only [List.lookup_cons, ne] using hi
    · have he : rows.val.length ≤ i.val := by scalar_tac
      rw [List.drop_eq_nil_of_le he] at hi
      simpa only [WP.spec_ok, List.lookup_nil] using hi
  · simp

theorem blob_for_total (record : Usize) (rows : Slice Row) :
    exit_inputs.blob_for record rows ⦃ _ => True ⦄ :=
  WP.spec_mono (blob_for_spec record rows) (fun _ _ => trivial)

private def Valid (ids : List Usize) (rows : List Row) : Prop :=
  ids.Nodup ∧ ∀ k ∈ ids, k ≠ 0#usize ∧ (rows.lookup k).getD 0#usize ≠ 0#usize

private theorem extend_iff (ids : List Usize) (k : Usize) (rows : List Row) :
    Valid (ids ++ [k]) rows ↔ Valid ids rows ∧ k ∉ ids ∧ k ≠ 0#usize ∧
      (rows.lookup k).getD 0#usize ≠ 0#usize := by
  simp only [Valid, List.nodup_append, List.nodup_singleton, List.mem_singleton,
    List.forall_mem_append]
  simp only [forall_eq]
  constructor
  · rintro ⟨⟨h, _, fresh⟩, old, good⟩
    exact ⟨⟨h, old⟩, fun hk => fresh k hk rfl, good⟩
  · rintro ⟨⟨h, old⟩, fresh, good⟩
    exact ⟨⟨h, trivial, fun a ha e => fresh (e ▸ ha)⟩, old, good⟩

private theorem absent (pairs : List Row) (k : Usize) :
    pairs.lookup k = none ↔ k ∉ pairs.map Prod.fst := by
  simp only [List.lookup_eq_none_iff, bne_iff_ne, List.mem_map, not_exists, not_and]
  exact forall_congr' fun _ => forall_congr' fun _ => ne_comm

private def Joined (ids : List Usize) (rows : List Row)
    (p : alloc.vec.Vec Row × Usize) : Prop :=
  p.2.val ≤ ids.length ∧ Valid (ids.take p.2.val) rows ∧
    p.1.val = exitPairs 0#usize (ids.take p.2.val) rows

theorem exit_inputs_loop_spec (ids : Slice Usize) (ordered : Bool) (rows : Slice Row)
    (len : ids.val.length = rows.val.length) :
    exit_inputs.exit_inputs_loop ids ordered rows (alloc.vec.Vec.new Row) 0#usize ⦃ r =>
      inputsOf r = exitInputs 0#usize ids.val ordered rows.val ⦄ := by
  unfold exit_inputs.exit_inputs_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec Row × Usize => ids.val.length - p.2.val)
    (Joined ids.val rows.val)
  · rintro ⟨out, i⟩ ⟨hi, hv, ho⟩
    dsimp only at hi hv ho
    unfold exit_inputs.exit_inputs_loop.body
    dsimp only
    split
    · have hl : i.val < ids.val.length := by scalar_tac
      step as ⟨k, hk⟩
      have check := extend_iff (ids.val.take i.val) k rows.val
      have keys : out.val.map Prod.fst = ids.val.take i.val := by
        simp [ho, exitPairs, Function.comp_def]
      have reject (bad : ¬Valid (ids.val.take i.val ++ [k]) rows.val) :
          inputsOf .Invalid = exitInputs 0#usize ids.val ordered rows.val := by
        unfold exitInputs
        split
        · rename_i h
          exfalso; apply bad
          rw [hk, ← List.take_succ_eq_append_getElem hl]
          have sub := List.take_sublist (i.val + 1) ids.val
          exact ⟨h.2.1.sublist sub, fun a ha => h.2.2 a (sub.subset ha)⟩
        · rfl
      split
      · rename_i h
        simp only [WP.spec_ok]
        exact reject (fun v => (check.mp v).2.2.1 h)
      step with blob_for_spec as ⟨prev, hp⟩
      simp only [alloc.vec.Vec.deref, Slice.from_val] at hp
      have fresh := absent out.val k
      rw [keys, ← hp] at fresh
      cases prev with
      | some b =>
        simp only [bind_ok, ↓reduceIte, WP.spec_ok]
        exact reject (fun v => nomatch fresh.mpr (check.mp v).2.1)
      | none =>
        simp only [bind_ok, Bool.false_eq_true, ↓reduceIte]
        step with blob_for_spec as ⟨blob, hb⟩
        rw [← hb] at check
        cases blob with
        | none => simp only [WP.spec_ok]; exact reject (fun v => (check.mp v).2.2.2 rfl)
        | some b =>
          dsimp only
          split
          · rename_i he
            simp only [WP.spec_ok]
            exact reject (fun v => (check.mp v).2.2.2 he)
          have size : out.val.length = i.val := by simp [ho, exitPairs, Nat.min_eq_left hi]
          have hmax : out.val.length < Usize.max := by scalar_tac
          apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hmax)
          intro out' hout
          step as ⟨j, hj⟩
          refine ⟨⟨by scalar_tac, ?_, ?_⟩, by scalar_tac⟩
          · rw [hj, List.take_succ_eq_append_getElem hl, ← hk]
            exact check.mpr ⟨hv, fresh.mp rfl, by assumption, by assumption⟩
          · rw [hj, List.take_succ_eq_append_getElem hl, ← hk, hout, ho]
            simp [exitPairs, ← hb]
    · have he : i.val = ids.val.length := by scalar_tac
      rw [he, List.take_length] at hv ho
      have pass : exitInputs 0#usize ids.val ordered rows.val =
          some (if ordered then some out.val else none) := by
        rw [exitInputs, ite_eq_left ⟨len, hv⟩, ho]
      rw [pass]
      cases ordered <;> simp [inputsOf]
  · simp [Joined, Valid, exitPairs]

theorem exit_inputs_spec (ids : Slice Usize) (ordered : Bool) (rows : Slice Row) :
    exit_inputs.exit_inputs ids ordered rows ⦃ r =>
      inputsOf r = exitInputs 0#usize ids.val ordered rows.val ⦄ := by
  unfold exit_inputs.exit_inputs
  dsimp only
  split
  · have hn : ids.val.length ≠ rows.val.length := by scalar_tac
    simp [inputsOf, exitInputs, hn]
  · exact exit_inputs_loop_spec ids ordered rows (by scalar_tac)

theorem exit_inputs_total (ids : Slice Usize) (ordered : Bool) (rows : Slice Row) :
    exit_inputs.exit_inputs ids ordered rows ⦃ _ => True ⦄ :=
  WP.spec_mono (exit_inputs_spec ids ordered rows) (fun _ _ => trivial)

end Writfold.Core.ExitInputs
