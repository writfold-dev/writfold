/-!
# `Cells.Cut`: Pure-Integer Layout Cutting Laws (#1400, #1923)

Pure `Nat` specification and proofs matching `crates/writfold-cells/src/cut.rs`
(zero Aeneas/monadic WP boilerplate; standard Lean axioms only):
- `fits_all_iff`: `fitsAll widths room = true ↔ sumWidths widths ≤ room`.
- `keep_whole`: a sequence that fits is kept whole and unmarked.
- `keep_fits`: kept widths plus the mark (when drawn) take at most `room`.
- `keep_most`: when marked and cut, one more character would exceed `room`.
-/

namespace Cells.Cut

/-- Which end of the sequence is cut when it does not fit whole. -/
inductive End where
  | back
  | front
  deriving Repr, DecidableEq

/-- How many characters stay and whether the cut mark is drawn. -/
structure Kept where
  count : Nat
  marked : Bool
  deriving Repr, DecidableEq

/-- Sum of a list of cell widths. -/
def sumWidths : List Nat → Nat
  | [] => 0
  | w :: ws => w + sumWidths ws

/-- Sum of the first `k` widths. -/
def prefixSum (xs : List Nat) (k : Nat) : Nat :=
  sumWidths (xs.take k)

/-- Sum of the last `k` widths. -/
def suffixSum (xs : List Nat) (k : Nat) : Nat :=
  sumWidths (xs.drop (xs.length - k))

/-- Sum of the `k` kept widths from the chosen end. -/
def keptSum (xs : List Nat) (e : End) (k : Nat) : Nat :=
  match e with
  | .back => prefixSum xs k
  | .front => suffixSum xs k

private theorem sumWidths_append (a b : List Nat) :
    sumWidths (a ++ b) = sumWidths a + sumWidths b := by
  induction a with
  | nil => simp [sumWidths]
  | cons x xs ih => simp [sumWidths, ih, Nat.add_assoc]

private theorem sumWidths_reverse (xs : List Nat) :
    sumWidths xs.reverse = sumWidths xs := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    simp [List.reverse_cons, sumWidths_append, sumWidths, ih, Nat.add_comm]

private theorem prefixSum_full (xs : List Nat) :
    prefixSum xs xs.length = sumWidths xs := by
  simp [prefixSum]

private theorem suffixSum_eq_prefix_reverse (xs : List Nat) (k : Nat) :
    suffixSum xs k = prefixSum xs.reverse k := by
  unfold suffixSum prefixSum
  rw [← sumWidths_reverse (xs.drop (xs.length - k)), List.reverse_drop]
  by_cases hk : k ≤ xs.length
  · have h1 : xs.length - (xs.length - k) = k := by omega
    rw [h1]
  · have h1 : xs.length - k = 0 := by omega
    have h2 : xs.length - 0 = xs.length := by omega
    rw [h1, h2]
    have hlen : xs.reverse.length ≤ k := by simp; omega
    rw [List.take_of_length_le (by simp), List.take_of_length_le hlen]

/-- Whether all widths fit inside `room` without cutting. -/
def fitsAll (widths : List Nat) (room : Nat) : Bool :=
  decide (sumWidths widths ≤ room)

/-- Longest prefix of `widths` whose sum is at most `budget`. -/
def keepBackAux : List Nat → Nat → Nat
  | [], _ => 0
  | w :: ws, rem =>
    if w ≤ rem then keepBackAux ws (rem - w) + 1 else 0

/-- Longest prefix of `widths` whose sum is at most `budget`. -/
def keepBack (widths : List Nat) (budget : Nat) : Nat :=
  keepBackAux widths budget

/-- Longest suffix of `widths` whose sum is at most `budget`. -/
def keepFront (widths : List Nat) (budget : Nat) : Nat :=
  keepBackAux widths.reverse budget

/-- How many characters of `widths` stay in `room` with cut mark width `mark`. -/
def keep (widths : List Nat) (room mark : Nat) (e : End) : Kept :=
  if fitsAll widths room then
    { count := widths.length, marked := false }
  else if mark > room then
    { count := 0, marked := false }
  else
    let budget := room - mark
    let count := match e with
      | .back => keepBack widths budget
      | .front => keepFront widths budget
    { count := count, marked := true }

/-- `fitsAll` holds iff the total width is at most `room`. -/
theorem fits_all_iff (widths : List Nat) (room : Nat) :
    fitsAll widths room = true ↔ sumWidths widths ≤ room := by
  simp [fitsAll]

private theorem keepBackAux_spec (ws : List Nat) (rem : Nat) :
    let k := keepBackAux ws rem
    k ≤ ws.length ∧
    prefixSum ws k ≤ rem ∧
    (k < ws.length → prefixSum ws (k + 1) > rem) := by
  induction ws generalizing rem with
  | nil =>
    simp [keepBackAux, prefixSum, sumWidths]
  | cons w rest ih =>
    unfold keepBackAux
    split
    · rename_i hle
      have hih := ih (rem - w)
      rcases hih with ⟨hlen, hsum, hmost⟩
      refine ⟨by simp; omega, ?_, ?_⟩
      · simp only [prefixSum, List.take_succ_cons, sumWidths]
        unfold prefixSum at hsum
        omega
      · intro hlt
        simp only [List.length_cons] at hlt
        have hlt' : keepBackAux rest (rem - w) < rest.length := by omega
        have hm := hmost hlt'
        simp only [prefixSum, List.take_succ_cons, sumWidths] at hm ⊢
        omega
    · rename_i hgt
      refine ⟨by simp, by simp [prefixSum, sumWidths], ?_⟩
      intro _
      simp only [prefixSum, List.take_succ_cons, List.take_zero, sumWidths]
      omega

/-- `keepBack` returns a valid count, fits `budget`, and is maximal. -/
theorem keep_back_spec (widths : List Nat) (budget : Nat) :
    let k := keepBack widths budget
    k ≤ widths.length ∧
    prefixSum widths k ≤ budget ∧
    (k < widths.length → prefixSum widths (k + 1) > budget) :=
  keepBackAux_spec widths budget

/-- `keepFront` returns a valid count, fits `budget`, and is maximal. -/
theorem keep_front_spec (widths : List Nat) (budget : Nat) :
    let k := keepFront widths budget
    k ≤ widths.length ∧
    suffixSum widths k ≤ budget ∧
    (k < widths.length → suffixSum widths (k + 1) > budget) := by
  have h := keepBackAux_spec widths.reverse budget
  simp only [keepFront, suffixSum_eq_prefix_reverse, List.length_reverse] at h ⊢
  exact h

/-- Law C1 (Whole): a sequence that fits is kept whole and unmarked. -/
theorem keep_whole (widths : List Nat) (room mark : Nat) (e : End)
    (hfit : sumWidths widths ≤ room) :
    keep widths room mark e = { count := widths.length, marked := false } := by
  unfold keep fitsAll
  simp [hfit]

/-- Law C2 (Fits): kept widths plus the mark (when drawn) take at most `room`. -/
theorem keep_fits (widths : List Nat) (room mark : Nat) (e : End) :
    let r := keep widths room mark e
    r.count ≤ widths.length ∧
    keptSum widths e r.count + (if r.marked then mark else 0) ≤ room := by
  dsimp only
  unfold keep
  split
  · rename_i hfit
    have hsum : sumWidths widths ≤ room := (fits_all_iff widths room).mp hfit
    cases e with
    | back =>
      simp [keptSum, prefixSum_full, hsum]
    | front =>
      have hrev : prefixSum widths.reverse widths.length = sumWidths widths := by
        unfold prefixSum
        rw [List.take_of_length_le (by simp), sumWidths_reverse]
      simp [keptSum, suffixSum_eq_prefix_reverse, hrev, hsum]
  · split
    · cases e <;> simp [keptSum, prefixSum, suffixSum, sumWidths]
    · rename_i _ hmark
      cases e with
      | back =>
        have h := keep_back_spec widths (room - mark)
        rcases h with ⟨hlen, hsum, _⟩
        refine ⟨hlen, ?_⟩
        simp only [keptSum, ↓reduceIte]
        omega
      | front =>
        have h := keep_front_spec widths (room - mark)
        rcases h with ⟨hlen, hsum, _⟩
        refine ⟨hlen, ?_⟩
        simp only [keptSum, ↓reduceIte]
        omega

/-- Law C3 (Most): when marked and cut, one more character would exceed `room`. -/
theorem keep_most (widths : List Nat) (room mark : Nat) (e : End) :
    (keep widths room mark e).marked = true →
    (keep widths room mark e).count < widths.length →
    keptSum widths e ((keep widths room mark e).count + 1) + mark > room := by
  unfold keep
  split
  · intro hm; cases hm
  · split
    · intro hm; cases hm
    · rename_i _ hmark
      cases e with
      | back =>
        have h := keep_back_spec widths (room - mark)
        rcases h with ⟨_, _, hmost⟩
        intro _ hlt
        have hm := hmost hlt
        simp only [keptSum]
        omega
      | front =>
        have h := keep_front_spec widths (room - mark)
        rcases h with ⟨_, _, hmost⟩
        intro _ hlt
        have hm := hmost hlt
        simp only [keptSum]
        omega

end Cells.Cut
