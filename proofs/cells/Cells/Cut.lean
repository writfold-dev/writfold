import Extracted.WritfoldCells

/-!
# Text-width cutting laws (`writfold_cells::cut`, #1400)

Theorems over the Charon/Aeneas translation of `crates/writfold-cells/src/cut.rs`:
- `keep_total`: `cut::keep` terminates and returns `ok` for every input.
- `keep_whole`: when all widths fit in `room`, every character is kept unmarked.
- `keep_fits`: kept widths plus the mark (when drawn) take at most `room`, and
  the mark is drawn only when `mark ≤ room`.
- `keep_most`: when marked and cut (`count < len`), one more character plus
  `mark` strictly exceeds `room`.
-/

open Aeneas Aeneas.Std Result
open writfold_cells

namespace Cells.Cut

/-- Exact mathematical sum of a list of cell widths. -/
def sumWidths (xs : List Usize) : Nat :=
  (xs.map (·.val)).sum

/-- Sum of the first `k` widths. -/
def prefixSum (xs : List Usize) (k : Nat) : Nat :=
  sumWidths (xs.take k)

/-- Sum of the last `k` widths. -/
def suffixSum (xs : List Usize) (k : Nat) : Nat :=
  sumWidths (xs.drop (xs.length - k))

/-- Sum of the `k` kept widths according to `e`. -/
def keptSum (xs : List Usize) (e : cut.End) (k : Nat) : Nat :=
  match e with
  | .Back => prefixSum xs k
  | .Front => suffixSum xs k

private theorem sumWidths_nil : sumWidths [] = 0 := rfl

private theorem sumWidths_append (a b : List Usize) :
    sumWidths (a ++ b) = sumWidths a + sumWidths b := by
  simp [sumWidths, List.map_append, List.sum_append]

private theorem prefixSum_zero (xs : List Usize) : prefixSum xs 0 = 0 := by
  simp [prefixSum, sumWidths]

private theorem prefixSum_full (xs : List Usize) : prefixSum xs xs.length = sumWidths xs := by
  simp [prefixSum]

private theorem prefixSum_succ (xs : List Usize) (i : Nat) (hi : i < xs.length) :
    prefixSum xs (i + 1) = prefixSum xs i + xs[i].val := by
  unfold prefixSum
  rw [List.take_succ_eq_append_getElem hi, sumWidths_append]
  simp [sumWidths]

private theorem suffixSum_zero (xs : List Usize) : suffixSum xs 0 = 0 := by
  simp [suffixSum, sumWidths]

private theorem suffixSum_full (xs : List Usize) : suffixSum xs xs.length = sumWidths xs := by
  simp [suffixSum]

private theorem suffixSum_succ (xs : List Usize) (c : Nat) (hc : c < xs.length) :
    suffixSum xs (c + 1) = suffixSum xs c + xs[xs.length - 1 - c].val := by
  unfold suffixSum
  have hidx : xs.length - (c + 1) = xs.length - 1 - c := by omega
  have hlt : xs.length - 1 - c < xs.length := by omega
  have hdrop : xs.drop (xs.length - 1 - c) = xs[xs.length - 1 - c] :: xs.drop (xs.length - c) := by
    have h1 := List.drop_eq_getElem_cons hlt
    have h2 : xs.length - 1 - c + 1 = xs.length - c := by omega
    rw [h2] at h1
    exact h1
  rw [hidx, hdrop]
  simp [sumWidths]
  omega

private theorem prefixSum_le_sumWidths (xs : List Usize) (k : Nat) :
    prefixSum xs k ≤ sumWidths xs := by
  have h : xs = xs.take k ++ xs.drop k := (List.take_append_drop k xs).symm
  conv_rhs => rw [h]
  rw [sumWidths_append]
  exact Nat.le_add_right _ _

theorem fits_all_loop_spec (widths : Slice Usize) (room used i : Usize) (ok1 : Bool)
    (hi : i.val ≤ widths.val.length)
    (hused : used.val = prefixSum widths.val i.val)
    (hle : used.val ≤ room.val)
    (hok : ok1 = false → room.val < sumWidths widths.val) :
    cut.fits_all_loop widths room used i ok1 ⦃ r =>
      r = decide (sumWidths widths.val ≤ room.val) ⦄ := by
  unfold cut.fits_all_loop
  apply loop.spec_decr_nat
    (fun s : Usize × Usize × Bool =>
      (if s.2.2 then 1 else 0) + (widths.val.length - s.2.1.val))
    (fun s : Usize × Usize × Bool =>
      s.2.1.val ≤ widths.val.length ∧
      s.1.val = prefixSum widths.val s.2.1.val ∧
      s.1.val ≤ room.val ∧
      (s.2.2 = false → room.val < sumWidths widths.val))
  · intro ⟨u, j, okb⟩ ⟨hj, hu, hle, hfail⟩
    dsimp only at hj hu hle hfail
    unfold cut.fits_all_loop.body
    dsimp only
    cases okb
    · simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
      have hgt := hfail rfl
      simp [Nat.not_le.mpr hgt]
    · simp only [↓reduceIte]
      split
      · rename_i hlt
        have hjlt : j.val < widths.val.length := by scalar_tac
        step as ⟨ w, hw ⟩
        step as ⟨ rem, hrem ⟩
        split
        · rename_i hgt
          simp only [WP.spec_ok]
          refine ⟨hj, hu, hle, ?_, by simp⟩
          intro _
          have h1 : prefixSum widths.val (j.val + 1) ≤ sumWidths widths.val :=
            prefixSum_le_sumWidths widths.val (j.val + 1)
          rw [prefixSum_succ widths.val j.val hjlt] at h1
          have hwv : w.val = widths.val[j.val].val := by simp [hw]
          have hgtv : rem.val < w.val := by scalar_tac
          have hremv : rem.val = room.val - u.val := by scalar_tac
          omega
        · rename_i hnw
          step as ⟨ u1, hu1 ⟩
          step as ⟨ j1, hj1 ⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac, fun h => absurd h (by decide), by scalar_tac⟩
          have hj1v : j1.val = j.val + 1 := by scalar_tac
          rw [hj1v, prefixSum_succ widths.val j.val hjlt]
          have hwv : w.val = widths.val[j.val].val := by simp [hw]
          omega
      · rename_i hge
        have heq : j.val = widths.val.length := by scalar_tac
        simp only [WP.spec_ok]
        rw [heq, prefixSum_full] at hu
        have hsum : sumWidths widths.val ≤ room.val := by omega
        simp [hsum]
  · exact ⟨hi, hused, hle, hok⟩

theorem fits_all_spec (widths : Slice Usize) (room : Usize) :
    cut.fits_all widths room ⦃ r => r = decide (sumWidths widths.val ≤ room.val) ⦄ := by
  unfold cut.fits_all
  exact fits_all_loop_spec widths room 0#usize 0#usize true
    (by scalar_tac) (by simp [prefixSum_zero]) (by scalar_tac) (fun h => absurd h (by decide))

theorem keep_back_loop_spec (widths : Slice Usize) (budget used i : Usize) (go : Bool)
    (hi : i.val ≤ widths.val.length)
    (hused : used.val = prefixSum widths.val i.val)
    (hle : used.val ≤ budget.val)
    (hstop : go = false → i.val < widths.val.length ∧ budget.val < prefixSum widths.val (i.val + 1)) :
    cut.keep_back_loop widths budget used i go ⦃ r =>
      r.val ≤ widths.val.length ∧
      prefixSum widths.val r.val ≤ budget.val ∧
      (r.val < widths.val.length → budget.val < prefixSum widths.val (r.val + 1)) ⦄ := by
  unfold cut.keep_back_loop
  apply loop.spec_decr_nat
    (fun s : Usize × Usize × Bool =>
      (if s.2.2 then 1 else 0) + (widths.val.length - s.2.1.val))
    (fun s : Usize × Usize × Bool =>
      s.2.1.val ≤ widths.val.length ∧
      s.1.val = prefixSum widths.val s.2.1.val ∧
      s.1.val ≤ budget.val ∧
      (s.2.2 = false → s.2.1.val < widths.val.length ∧
        budget.val < prefixSum widths.val (s.2.1.val + 1)))
  · intro ⟨u, j, gob⟩ ⟨hj, hu, hle, hst⟩
    dsimp only at hj hu hle hst
    unfold cut.keep_back_loop.body
    dsimp only
    cases gob
    · simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
      exact ⟨hj, by omega, fun _ => (hst rfl).2⟩
    · simp only [↓reduceIte]
      split
      · rename_i hlt
        have hjlt : j.val < widths.val.length := by scalar_tac
        step as ⟨ w, hw ⟩
        step as ⟨ rem, hrem ⟩
        split
        · rename_i hgt
          simp only [WP.spec_ok]
          refine ⟨hj, hu, hle, ?_, by simp⟩
          intro _
          refine ⟨hjlt, ?_⟩
          rw [prefixSum_succ widths.val j.val hjlt]
          have hwv : w.val = widths.val[j.val].val := by simp [hw]
          have hgtv : rem.val < w.val := by scalar_tac
          have hremv : rem.val = budget.val - u.val := by scalar_tac
          omega
        · rename_i hnw
          step as ⟨ u1, hu1 ⟩
          step as ⟨ j1, hj1 ⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac, fun h => absurd h (by decide), by scalar_tac⟩
          have hj1v : j1.val = j.val + 1 := by scalar_tac
          rw [hj1v, prefixSum_succ widths.val j.val hjlt]
          have hwv : w.val = widths.val[j.val].val := by simp [hw]
          omega
      · rename_i hge
        have heq : j.val = widths.val.length := by scalar_tac
        simp only [WP.spec_ok]
        exact ⟨hj, by omega, fun h => by omega⟩
  · exact ⟨hi, hused, hle, hstop⟩

theorem keep_back_spec (widths : Slice Usize) (budget : Usize) :
    cut.keep_back widths budget ⦃ r =>
      r.val ≤ widths.val.length ∧
      prefixSum widths.val r.val ≤ budget.val ∧
      (r.val < widths.val.length → budget.val < prefixSum widths.val (r.val + 1)) ⦄ := by
  unfold cut.keep_back
  exact keep_back_loop_spec widths budget 0#usize 0#usize true
    (by scalar_tac) (by simp [prefixSum_zero]) (by scalar_tac) (fun h => absurd h (by decide))

theorem keep_front_loop_spec (widths : Slice Usize) (budget len used count : Usize) (go : Bool)
    (hlen : len.val = widths.val.length)
    (hc : count.val ≤ widths.val.length)
    (hused : used.val = suffixSum widths.val count.val)
    (hle : used.val ≤ budget.val)
    (hstop : go = false → count.val < widths.val.length ∧
      budget.val < suffixSum widths.val (count.val + 1)) :
    cut.keep_front_loop widths budget len used count go ⦃ r =>
      r.val ≤ widths.val.length ∧
      suffixSum widths.val r.val ≤ budget.val ∧
      (r.val < widths.val.length → budget.val < suffixSum widths.val (r.val + 1)) ⦄ := by
  unfold cut.keep_front_loop
  apply loop.spec_decr_nat
    (fun s : Usize × Usize × Bool =>
      (if s.2.2 then 1 else 0) + (widths.val.length - s.2.1.val))
    (fun s : Usize × Usize × Bool =>
      s.2.1.val ≤ widths.val.length ∧
      s.1.val = suffixSum widths.val s.2.1.val ∧
      s.1.val ≤ budget.val ∧
      (s.2.2 = false → s.2.1.val < widths.val.length ∧
        budget.val < suffixSum widths.val (s.2.1.val + 1)))
  · intro ⟨u, c, gob⟩ ⟨hc, hu, hle, hst⟩
    dsimp only at hc hu hle hst
    unfold cut.keep_front_loop.body
    dsimp only
    cases gob
    · simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
      exact ⟨hc, by omega, fun _ => (hst rfl).2⟩
    · simp only [↓reduceIte]
      split
      · rename_i hlt
        have hclt : c.val < widths.val.length := by scalar_tac
        step as ⟨ lm1, hlm1 ⟩
        step as ⟨ idx, hidx ⟩
        step as ⟨ w, hw ⟩
        step as ⟨ rem, hrem ⟩
        split
        · rename_i hgt
          simp only [WP.spec_ok]
          refine ⟨hc, hu, hle, ?_, by simp⟩
          intro _
          refine ⟨hclt, ?_⟩
          rw [suffixSum_succ widths.val c.val hclt]
          have hidxv : idx.val = widths.val.length - 1 - c.val := by scalar_tac
          have hwv : w.val = widths.val[widths.val.length - 1 - c.val].val := by
            simp [hw, hidxv]
          have hgtv : rem.val < w.val := by scalar_tac
          have hremv : rem.val = budget.val - u.val := by scalar_tac
          omega
        · rename_i hnw
          step as ⟨ u1, hu1 ⟩
          step as ⟨ c1, hc1 ⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac, fun h => absurd h (by decide), by scalar_tac⟩
          have hc1v : c1.val = c.val + 1 := by scalar_tac
          rw [hc1v, suffixSum_succ widths.val c.val hclt]
          have hidxv : idx.val = widths.val.length - 1 - c.val := by scalar_tac
          have hwv : w.val = widths.val[widths.val.length - 1 - c.val].val := by
            simp [hw, hidxv]
          omega
      · rename_i hge
        have heq : c.val = widths.val.length := by scalar_tac
        simp only [WP.spec_ok]
        exact ⟨hc, by omega, fun h => by omega⟩
  · exact ⟨hc, hused, hle, hstop⟩

theorem keep_front_spec (widths : Slice Usize) (budget : Usize) :
    cut.keep_front widths budget ⦃ r =>
      r.val ≤ widths.val.length ∧
      suffixSum widths.val r.val ≤ budget.val ∧
      (r.val < widths.val.length → budget.val < suffixSum widths.val (r.val + 1)) ⦄ := by
  unfold cut.keep_front
  exact keep_front_loop_spec widths budget (Slice.len widths) 0#usize 0#usize true
    (by simp) (by scalar_tac) (by simp [suffixSum_zero]) (by scalar_tac)
    (fun h => absurd h (by decide))

/-- Full specification of `cut::keep`, from which `keep_total`, `keep_whole`,
`keep_fits`, and `keep_most` follow. -/
theorem keep_spec (widths : Slice Usize) (room mark : Usize) (e : cut.End) :
    cut.keep widths room mark e ⦃ r =>
      r.count.val ≤ widths.val.length ∧
      keptSum widths.val e r.count.val + (if r.marked then mark.val else 0) ≤ room.val ∧
      (r.marked = true → mark.val ≤ room.val) ∧
      (sumWidths widths.val ≤ room.val → r.count.val = widths.val.length ∧ r.marked = false) ∧
      (r.marked = true → r.count.val < widths.val.length →
        room.val < keptSum widths.val e (r.count.val + 1) + mark.val) ⦄ := by
  unfold cut.keep
  apply WP.spec_bind (fits_all_spec widths room)
  intro b hb
  split
  · rename_i hbt
    have hfit : sumWidths widths.val ≤ room.val := by
      rw [hbt] at hb; exact of_decide_eq_true hb.symm
    simp only [WP.spec_ok]
    refine ⟨by simp, ?_, fun h => absurd h (by decide), fun _ => ⟨by simp, trivial⟩,
            fun h => absurd h (by decide)⟩
    cases e <;> simp [keptSum, prefixSum_full, suffixSum_full, hfit]
  · rename_i hbf
    have hnofit : room.val < sumWidths widths.val := by
      have hnb : b = false := by cases b <;> simp_all
      rw [hnb] at hb
      exact Nat.lt_of_not_le (of_decide_eq_false hb.symm)
    split
    · rename_i hgt
      simp only [WP.spec_ok]
      refine ⟨by scalar_tac, ?_, fun h => absurd h (by decide), fun h => by omega,
              fun h => absurd h (by decide)⟩
      cases e <;> simp [keptSum, prefixSum_zero, suffixSum_zero]
    · rename_i hle
      step as ⟨ budget, hbudget ⟩
      cases e
      · apply WP.spec_bind (keep_back_spec widths budget)
        intro c ⟨hcl, hcsum, hcmost⟩
        simp only [WP.spec_ok]
        refine ⟨hcl, ?_, fun _ => by scalar_tac, fun h => by omega, ?_⟩
        · simp [keptSum]; omega
        · intro _ hlt; simp [keptSum]; have := hcmost hlt; omega
      · apply WP.spec_bind (keep_front_spec widths budget)
        intro c ⟨hcl, hcsum, hcmost⟩
        simp only [WP.spec_ok]
        refine ⟨hcl, ?_, fun _ => by scalar_tac, fun h => by omega, ?_⟩
        · simp [keptSum]; omega
        · intro _ hlt; simp [keptSum]; have := hcmost hlt; omega

/-- `cut::keep` terminates for every input. -/
theorem keep_total (widths : Slice Usize) (room mark : Usize) (e : cut.End) :
    cut.keep widths room mark e ⦃ _ => True ⦄ :=
  WP.spec_mono (keep_spec widths room mark e) (fun _ _ => trivial)

/-- A text that fits in `room` is kept whole and unmarked. -/
theorem keep_whole (widths : Slice Usize) (room mark : Usize) (e : cut.End)
    (hfit : sumWidths widths.val ≤ room.val) :
    cut.keep widths room mark e ⦃ r => r.count.val = widths.val.length ∧ r.marked = false ⦄ :=
  WP.spec_mono (keep_spec widths room mark e) (fun _ ⟨_, _, _, hw, _⟩ => hw hfit)

/-- What is kept and the cut mark (when drawn) take at most `room`, and the
mark is drawn only when it fits in `room`. -/
theorem keep_fits (widths : Slice Usize) (room mark : Usize) (e : cut.End) :
    cut.keep widths room mark e ⦃ r =>
      r.count.val ≤ widths.val.length ∧
      keptSum widths.val e r.count.val + (if r.marked then mark.val else 0) ≤ room.val ∧
      (r.marked = true → mark.val ≤ room.val) ⦄ :=
  WP.spec_mono (keep_spec widths room mark e) (fun _ ⟨h1, h2, h3, _, _⟩ => ⟨h1, h2, h3⟩)

/-- When cut and marked, one more character plus the mark would exceed `room`. -/
theorem keep_most (widths : Slice Usize) (room mark : Usize) (e : cut.End) :
    cut.keep widths room mark e ⦃ r =>
      r.marked = true → r.count.val < widths.val.length →
        room.val < keptSum widths.val e (r.count.val + 1) + mark.val ⦄ :=
  WP.spec_mono (keep_spec widths room mark e) (fun _ ⟨_, _, _, _, hm⟩ => hm)

end Cells.Cut
