import Calculus.Rewind
import Extracted.WritfoldCore.Guard.Rewind

/-!
# What a rewind takes back (#1193)

The translated `guard.rewind` is `Calculus.Rewind` for every list of steps
and every prompt. Which ledger lines are one actor's, and how each is
classified, are the caller's (tested, not proved).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- One of an actor's ledger lines, as a rewind reads it. -/
def rewindStepOf : guard.rewind.Step → Calculus.Rewind.Step
  | .Line => .line
  | .Mark n a => .mark n.val a.val
  | .Rewind o => .rewind (o.map (·.val))

theorem rewind_numbered_spec (s : guard.rewind.Step) (n : U64) (b : Bool) :
    guard.rewind.numbered s n ⦃ r =>
      (b && r) = Calculus.Rewind.numberedAt n.val (rewindStepOf s, b) ⦄ := by
  unfold guard.rewind.numbered
  cases s <;>
    simp [WP.spec_ok, rewindStepOf, Calculus.Rewind.numberedAt, Bool.and_comm, UScalar.eq_equiv,
      beq_eq_decide]

theorem rewind_placed_spec (s : guard.rewind.Step) (a : U64) (b : Bool) :
    guard.rewind.placed s a ⦃ r =>
      (b && r) = Calculus.Rewind.placedAt a.val (rewindStepOf s, b) ⦄ := by
  unfold guard.rewind.placed
  cases s <;>
    simp [WP.spec_ok, rewindStepOf, Calculus.Rewind.placedAt, Bool.and_comm, UScalar.eq_equiv,
      beq_eq_decide]

theorem rewind_marked_loop_spec (steps : Slice guard.rewind.Step) (held : Slice Bool) (n : U64) :
    guard.rewind.marked_loop steps held n 0#usize ⦃ r =>
      r.val = ((steps.val.map rewindStepOf).zip held.val).findIdx
        (Calculus.Rewind.numberedAt n.val) ⦄ := by
  have len : ((steps.val.map rewindStepOf).zip held.val).length =
      min steps.val.length held.val.length := by simp
  unfold guard.rewind.marked_loop
  apply loop.spec_decr_nat (fun i : Usize => held.val.length - i.val)
    (fun i : Usize => i.val ≤ ((steps.val.map rewindStepOf).zip held.val).length ∧
      i.val + (((steps.val.map rewindStepOf).zip held.val).drop i.val).findIdx
          (Calculus.Rewind.numberedAt n.val) =
        ((steps.val.map rewindStepOf).zip held.val).findIdx
          (Calculus.Rewind.numberedAt n.val))
  · rintro i ⟨le, inv⟩
    unfold guard.rewind.marked_loop.body
    dsimp only
    split
    · have hh : i.val < held.val.length := by scalar_tac
      split
      · have hs : i.val < steps.val.length := by scalar_tac
        have hl : i.val < ((steps.val.map rewindStepOf).zip held.val).length := by
          rw [len]; omega
        rw [List.drop_eq_getElem_cons hl, List.findIdx_cons, List.getElem_zip,
          List.getElem_map] at inv
        step as ⟨b, hb⟩
        cases hbv : b
        · have no : Calculus.Rewind.numberedAt n.val
              (rewindStepOf (steps.val[i.val]'hs), held.val[i.val]'hh) = false := by
            simp [Calculus.Rewind.numberedAt, ← hb, hbv]
            cases rewindStepOf (steps.val[i.val]'hs) <;> rfl
          simp only [no, Bool.false_eq_true, ↓reduceIte] at inv
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨j, hj⟩
          refine ⟨by omega, ?_, by omega⟩
          rw [hj]; omega
        · simp only [↓reduceIte]
          step as ⟨s, hs'⟩
          step with rewind_numbered_spec s n true as ⟨f, hf⟩
          have same : held.val[i.val]'hh = true := by rw [← hb, hbv]
          rw [same, ← hs', ← hf] at inv
          cases f
          · simp only [Bool.and_false, Bool.false_eq_true, ↓reduceIte] at inv
            simp only [Bool.false_eq_true, ↓reduceIte]
            step as ⟨j, hj⟩
            refine ⟨by omega, ?_, by omega⟩
            rw [hj]; omega
          · simp only [Bool.and_true, ↓reduceIte] at inv
            simp only [↓reduceIte, WP.spec_ok]
            omega
      · have : steps.val.length ≤ i.val := by scalar_tac
        rw [List.drop_of_length_le (by rw [len]; omega)] at inv
        simpa [WP.spec_ok] using inv
    · have : held.val.length ≤ i.val := by scalar_tac
      rw [List.drop_of_length_le (by rw [len]; omega)] at inv
      simpa [WP.spec_ok] using inv
  · simp

theorem rewind_marked_implements (steps : Slice guard.rewind.Step) (held : Slice Bool) (n : U64) :
    guard.rewind.marked steps held n ⦃ r =>
      r.val = Calculus.Rewind.marked (steps.val.map rewindStepOf) held.val n.val ⦄ := by
  unfold guard.rewind.marked
  step with rewind_marked_loop_spec as ⟨i, hi⟩
  have len : ((steps.val.map rewindStepOf).zip held.val).length =
      min steps.val.length held.val.length := by simp
  unfold Calculus.Rewind.marked
  simp only [← hi, len]
  split
  · split
    · rw [if_pos (by scalar_tac)]; simp [WP.spec_ok]
    · rw [if_neg (by scalar_tac)]; simp [WP.spec_ok]
  · rw [if_neg (by scalar_tac)]; simp [WP.spec_ok]

theorem rewind_taken_getElem (h : List Bool) (k i : Nat) (lt : i < h.length) :
    (Calculus.Rewind.taken h k)[i]'(by rw [Calculus.Rewind.taken_length]; exact lt) =
      (decide (i < k) && h[i]) := by
  unfold Calculus.Rewind.taken
  by_cases c : i < k
  · rw [List.getElem_append_left (by simp; omega)]
    simp [c]
  · rw [List.getElem_append_right (by simp; omega)]
    simp [c]

theorem rewind_taken_loop_spec (held : Slice Bool) (k : Usize) :
    guard.rewind.taken_loop held k (alloc.vec.Vec.new Bool) 0#usize ⦃ r =>
      r.val = Calculus.Rewind.taken held.val k.val ⦄ := by
  unfold guard.rewind.taken_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec Bool × Usize => held.val.length - p.2.val)
    (fun p : alloc.vec.Vec Bool × Usize => p.2.val ≤ held.val.length ∧
      p.1.val = (Calculus.Rewind.taken held.val k.val).take p.2.val)
  · rintro ⟨left, i⟩ ⟨le, inv⟩
    unfold guard.rewind.taken_loop.body
    dsimp only at le inv ⊢
    have whole : (Calculus.Rewind.taken held.val k.val).length = held.val.length :=
      Calculus.Rewind.taken_length _ _
    split
    · have hh : i.val < held.val.length := by scalar_tac
      have size : left.val.length = i.val := by rw [inv, List.length_take]; omega
      have bound : held.val.length ≤ Usize.max := held.property
      have next : (Calculus.Rewind.taken held.val k.val).take (i.val + 1) =
          left.val ++ [decide (i.val < k.val) && held.val[i.val]'hh] := by
        rw [List.take_succ_eq_append_getElem (by omega), ← inv,
          rewind_taken_getElem _ _ _ hh]
      split
      · have c : i.val < k.val := by scalar_tac
        step as ⟨b, hb⟩
        step as ⟨l1, hl⟩
        step as ⟨j, hj⟩
        refine ⟨by omega, ?_, by omega⟩
        rw [hl, hj, next, hb]
        simp [c]
      · have c : ¬ i.val < k.val := by scalar_tac
        step as ⟨l1, hl⟩
        step as ⟨j, hj⟩
        refine ⟨by omega, ?_, by omega⟩
        rw [hl, hj, next]
        simp [c]
    · have : i.val = held.val.length := by scalar_tac
      rw [this, List.take_of_length_le (by omega)] at inv
      simpa [WP.spec_ok] using inv
  · simp

theorem rewind_taken_implements (held : Slice Bool) (k : Usize) :
    guard.rewind.taken held k ⦃ r => r.val = Calculus.Rewind.taken held.val k.val ⦄ := by
  unfold guard.rewind.taken
  exact rewind_taken_loop_spec held k

theorem rewind_read_implements (steps : Slice guard.rewind.Step) (held : alloc.vec.Vec Bool)
    (s : guard.rewind.Step) (room : held.val.length < steps.val.length) :
    guard.rewind.read steps held s ⦃ r =>
      r.val = Calculus.Rewind.step (steps.val.map rewindStepOf) held.val (rewindStepOf s) ⦄ := by
  have bound : steps.val.length ≤ Usize.max := steps.property
  unfold guard.rewind.read
  cases s with
  | Line =>
    simp only
    step as ⟨l, hl⟩
    simp [hl, rewindStepOf, Calculus.Rewind.step]
  | Mark n a =>
    simp only
    step as ⟨l, hl⟩
    simp [hl, rewindStepOf, Calculus.Rewind.step]
  | Rewind o =>
    cases o with
    | none =>
      simp only [Std.bind_ok]
      step with rewind_taken_implements as ⟨l, hl⟩
      have : l.val.length = held.val.length := by
        rw [hl, Calculus.Rewind.taken_length]; simp [alloc.vec.Vec.deref, Slice.from_val]
      step as ⟨l1, hl1⟩
      simp_all [rewindStepOf, Calculus.Rewind.step, alloc.vec.Vec.deref, Slice.from_val]
    | some n =>
      simp only
      step with rewind_marked_implements as ⟨k, hk⟩
      step with rewind_taken_implements as ⟨l, hl⟩
      have : l.val.length = held.val.length := by
        rw [hl, Calculus.Rewind.taken_length]; simp [alloc.vec.Vec.deref, Slice.from_val]
      step as ⟨l1, hl1⟩
      simp_all [rewindStepOf, Calculus.Rewind.step, alloc.vec.Vec.deref, Slice.from_val]

/-- `marked` sees of the steps only as many as there are answers. -/
theorem rewind_step_seen (seen : List Calculus.Rewind.Step) (h : List Bool)
    (s : Calculus.Rewind.Step) :
    Calculus.Rewind.step seen h s = Calculus.Rewind.step (seen.take h.length) h s := by
  have zipped : (seen.take h.length).zip h = seen.zip h := by
    induction seen generalizing h with
    | nil => simp
    | cons x xs ih => cases h <;> simp [ih]
  cases s <;> simp [Calculus.Rewind.step, Calculus.Rewind.marked, zipped]

theorem rewind_held_loop_spec (steps : Slice guard.rewind.Step) :
    guard.rewind.held_loop steps (alloc.vec.Vec.new Bool) 0#usize ⦃ r =>
      r.val = Calculus.Rewind.held (steps.val.map rewindStepOf) ⦄ := by
  unfold guard.rewind.held_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec Bool × Usize => steps.val.length - p.2.val)
    (fun p : alloc.vec.Vec Bool × Usize => p.2.val ≤ steps.val.length ∧
      p.1.val = Calculus.Rewind.held ((steps.val.map rewindStepOf).take p.2.val))
  · rintro ⟨h, i⟩ ⟨le, inv⟩
    unfold guard.rewind.held_loop.body
    dsimp only at le inv ⊢
    split
    · have hil : i.val < steps.val.length := by scalar_tac
      have size : h.val.length = i.val := by
        rw [inv, Calculus.Rewind.held_length, List.length_take, List.length_map]; omega
      step as ⟨s, hs⟩
      step with rewind_read_implements steps h s (by omega) as ⟨h1, h1v⟩
      step as ⟨j, hj⟩
      refine ⟨by omega, ?_, by omega⟩
      rw [h1v, hj, List.take_succ_eq_append_getElem (by simpa using hil),
        Calculus.Rewind.held_snoc, ← inv, rewind_step_seen, size, List.getElem_map, ← hs]
    · have : i.val = steps.val.length := by scalar_tac
      rw [this, List.take_of_length_le (by simp)] at inv
      simpa [WP.spec_ok] using inv
  · simp [Calculus.Rewind.held, Calculus.Rewind.fold]

/-- Which lines are still held, for every list of steps. -/
theorem rewind_held_implements (steps : Slice guard.rewind.Step) :
    guard.rewind.held steps ⦃ r =>
      r.val = Calculus.Rewind.held (steps.val.map rewindStepOf) ⦄ := by
  unfold guard.rewind.held
  exact rewind_held_loop_spec steps

theorem rewind_named_loop_spec (steps : Slice guard.rewind.Step) (a : U64)
    (held : alloc.vec.Vec Bool) :
    guard.rewind.named_loop steps a held 0#usize ⦃ r =>
      r.val = ((steps.val.map rewindStepOf).zip held.val).findIdx
        (Calculus.Rewind.placedAt a.val) ⦄ := by
  have len : ((steps.val.map rewindStepOf).zip held.val).length =
      min steps.val.length held.val.length := by simp
  unfold guard.rewind.named_loop
  apply loop.spec_decr_nat (fun i : Usize => steps.val.length - i.val)
    (fun i : Usize => i.val ≤ ((steps.val.map rewindStepOf).zip held.val).length ∧
      i.val + (((steps.val.map rewindStepOf).zip held.val).drop i.val).findIdx
          (Calculus.Rewind.placedAt a.val) =
        ((steps.val.map rewindStepOf).zip held.val).findIdx
          (Calculus.Rewind.placedAt a.val))
  · rintro i ⟨le, inv⟩
    unfold guard.rewind.named_loop.body
    dsimp only
    split
    · have hs : i.val < steps.val.length := by scalar_tac
      split
      · have hh : i.val < held.val.length := by scalar_tac
        have hl : i.val < ((steps.val.map rewindStepOf).zip held.val).length := by
          rw [len]; omega
        rw [List.drop_eq_getElem_cons hl, List.findIdx_cons, List.getElem_zip,
          List.getElem_map] at inv
        step as ⟨b, hb⟩
        cases hbv : b
        · have no : Calculus.Rewind.placedAt a.val
              (rewindStepOf (steps.val[i.val]'hs), held.val[i.val]'hh) = false := by
            simp [Calculus.Rewind.placedAt, ← hb, hbv]
            cases rewindStepOf (steps.val[i.val]'hs) <;> rfl
          simp only [no, Bool.false_eq_true, ↓reduceIte] at inv
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨j, hj⟩
          refine ⟨by omega, ?_, by omega⟩
          rw [hj]; omega
        · simp only [↓reduceIte]
          step as ⟨s, hs'⟩
          step with rewind_placed_spec s a true as ⟨f, hf⟩
          have same : held.val[i.val]'hh = true := by rw [← hb, hbv]
          rw [same, ← hs', ← hf] at inv
          cases f
          · simp only [Bool.and_false, Bool.false_eq_true, ↓reduceIte] at inv
            simp only [Bool.false_eq_true, ↓reduceIte]
            step as ⟨j, hj⟩
            refine ⟨by omega, ?_, by omega⟩
            rw [hj]; omega
          · simp only [Bool.and_true, ↓reduceIte] at inv
            simp only [↓reduceIte, WP.spec_ok]
            omega
      · have : held.val.length ≤ i.val := by scalar_tac
        rw [List.drop_of_length_le (by rw [len]; omega)] at inv
        simpa [WP.spec_ok] using inv
    · have : steps.val.length ≤ i.val := by scalar_tac
      rw [List.drop_of_length_le (by rw [len]; omega)] at inv
      simpa [WP.spec_ok] using inv
  · simp

/-- The number a rewind names, for every list of steps and every prompt. -/
theorem rewind_named_implements (steps : Slice guard.rewind.Step) (a : U64) :
    guard.rewind.named steps a ⦃ r =>
      r.map (·.val) = Calculus.Rewind.named (steps.val.map rewindStepOf) a.val ⦄ := by
  unfold guard.rewind.named
  step with rewind_held_implements as ⟨h, hh⟩
  step with rewind_named_loop_spec as ⟨i, hi⟩
  have size : h.val.length = steps.val.length := by
    rw [hh, Calculus.Rewind.held_length, List.length_map]
  have len : ((steps.val.map rewindStepOf).zip h.val).length = steps.val.length := by
    simp [size]
  unfold Calculus.Rewind.named
  simp only [← hh, ← hi]
  split
  · split
    · have hs : i.val < steps.val.length := by scalar_tac
      step as ⟨s, hs'⟩
      rw [List.getElem?_eq_getElem (by rw [len]; exact hs)]
      simp only [Option.bind_some, List.getElem_zip, List.getElem_map, ← hs']
      unfold guard.rewind.number_of
      cases s <;> simp [WP.spec_ok, rewindStepOf, Calculus.Rewind.numberOf]
    · rw [List.getElem?_eq_none (by rw [len]; scalar_tac)]
      simp [WP.spec_ok]
  · rw [List.getElem?_eq_none (by rw [len]; scalar_tac)]
    simp [WP.spec_ok]

end Writfold.Core.Conform
