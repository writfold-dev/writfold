/-!
# `Cells.C4`: Pure-Integer Track, Meter & Window Laws (C4 Readiness, #1923)

Re-opens C4 from `docs/rfcs/2026-12-24-layout-kernel.md` well under the
1,000-line/subsystem complexity budget:
- `trackFill`: meter fill cells (`0` only at `0%`, `n` only at `100%`, monotone).
- `stopAt`: evenly spaced slider stops (ordered, inside `width`).
- `windowFollow`: scroll viewport follow keeping `focus` visible and never past `len`.
-/

namespace Cells.C4

/-- Lit cells of a meter of `n` cells at percentage `pct` (`0..=100`):
    0 only at 0%, all `n` only at 100%, and bounded in `[1, n-1]` for `1..=99` when `n ≥ 2`. -/
def trackFill (n pct : Nat) : Nat :=
  if n == 0 then 0
  else if pct == 0 then 0
  else if pct ≥ 100 then n
  else if n == 1 then 1
  else
    let raw := (pct * n + 50) / 100
    max 1 (min raw (n - 1))

private theorem trackFill_le (n pct : Nat) : trackFill n pct ≤ n := by
  unfold trackFill
  by_cases hn0 : n = 0
  · subst hn0; simp
  · by_cases hp0 : pct = 0
    · subst hp0; simp [hn0]
    · by_cases hp100 : pct ≥ 100
      · simp [hn0, hp0, hp100]
      · by_cases hn1 : n = 1
        · subst hn1; simp [hp0, hp100]
        · simp [hn0, hp0, hp100, hn1]; omega

private theorem trackFill_mono (n p₁ p₂ : Nat) (hle : p₁ ≤ p₂) :
    trackFill n p₁ ≤ trackFill n p₂ := by
  unfold trackFill
  by_cases hn0 : n = 0
  · subst hn0; simp
  · by_cases hp10 : p₁ = 0
    · subst hp10; simp [hn0]
    · have hp20 : p₂ ≠ 0 := by omega
      by_cases hp1_100 : p₁ ≥ 100
      · have hp2_100 : p₂ ≥ 100 := by omega
        simp [hn0, hp10, hp20, hp1_100, hp2_100]
      · by_cases hp2_100 : p₂ ≥ 100
        · simp only [hn0, hp10, hp20, hp1_100, hp2_100, beq_iff_eq, ↓reduceIte]
          by_cases hn1 : n = 1
          · subst hn1; simp
          · simp [hn1]; omega
        · by_cases hn1 : n = 1
          · subst hn1; simp [hp10, hp20, hp1_100, hp2_100]
          · simp only [hn0, hp10, hp20, hp1_100, hp2_100, hn1, beq_iff_eq, ↓reduceIte]
            have hmul : p₁ * n ≤ p₂ * n := Nat.mul_le_mul_right n hle
            have hdiv : (p₁ * n + 50) / 100 ≤ (p₂ * n + 50) / 100 :=
              Nat.div_le_div_right (Nat.add_le_add_right hmul 50)
            omega

/-- Law C4.1: `trackFill` respects endpoints, stays within `[0, n]`, and is monotone in `pct`. -/
theorem trackFill_laws (n p₁ p₂ : Nat) (hle : p₁ ≤ p₂) :
    trackFill n 0 = 0 ∧
    trackFill n 100 = n ∧
    trackFill n p₁ ≤ trackFill n p₂ ∧
    trackFill n p₂ ≤ n := by
  refine ⟨?_, ?_, trackFill_mono n p₁ p₂ hle, trackFill_le n p₂⟩
  · unfold trackFill; by_cases hn : n = 0 <;> simp [hn]
  · unfold trackFill; by_cases hn : n = 0 <;> simp [hn]

/-- Evenly spaced stop positions for `k` stops across `width` cells (`0..width-1`). -/
def stopAt (width k i : Nat) : Nat :=
  if k ≤ 1 || width ≤ 1 then 0
  else (i * (width - 1)) / (k - 1)

/-- Law C4.2: every stop `i < k` stays inside `width` and stops are monotone non-decreasing. -/
theorem stopAt_in_bounds_and_mono (width k i j : Nat)
    (hi : i ≤ j) (hj : j < k) (hw : 0 < width) :
    stopAt width k i ≤ stopAt width k j ∧ stopAt width k j < width := by
  unfold stopAt
  split
  · omega
  · rename_i hcond
    simp only [Bool.or_eq_true, decide_eq_true_eq, not_or] at hcond
    have hk : 1 < k := by omega
    have hw1 : 1 < width := by omega
    have hmul : i * (width - 1) ≤ j * (width - 1) := Nat.mul_le_mul_right (width - 1) hi
    have hmono : (i * (width - 1)) / (k - 1) ≤ (j * (width - 1)) / (k - 1) :=
      Nat.div_le_div_right hmul
    have hjle : j ≤ k - 1 := by omega
    have hbound_mul : j * (width - 1) ≤ (k - 1) * (width - 1) :=
      Nat.mul_le_mul_right (width - 1) hjle
    have hdiv_le : (j * (width - 1)) / (k - 1) ≤ width - 1 := by
      have hpos : 0 < k - 1 := by omega
      calc
        (j * (width - 1)) / (k - 1) ≤ ((k - 1) * (width - 1)) / (k - 1) :=
          Nat.div_le_div_right hbound_mul
        _ = width - 1 := Nat.mul_div_cancel_left (width - 1) hpos
    exact ⟨hmono, by omega⟩

/-- Scroll follow: new `top` keeping `focus` inside `[top, top + height)` and never past `len`. -/
def windowFollow (top focus height len : Nat) : Nat :=
  if len == 0 || height == 0 then 0
  else
    let f := min focus (len - 1)
    let maxTop := len - min height len
    let t := min top maxTop
    if f < t then f
    else if f ≥ t + height then f + 1 - height
    else t

/-- Law C4.3: whenever `len > 0` and `height > 0`, `windowFollow` keeps `min focus (len - 1)`
    inside `[res, res + height)` and never scrolls past `len - min height len`. -/
theorem windowFollow_in_window (top focus height len : Nat)
    (hlen : 0 < len) (hh : 0 < height) :
    let f := min focus (len - 1)
    let res := windowFollow top focus height len
    res ≤ f ∧ f < res + height ∧ res ≤ len - min height len := by
  unfold windowFollow
  have h1 : (len == 0 || height == 0) = false := by
    simp only [Bool.or_eq_false_iff, beq_eq_false_iff_ne]
    exact ⟨by omega, by omega⟩
  simp only [h1, Bool.false_eq_true, ↓reduceIte]
  split
  · omega
  · split <;> omega

end Cells.C4
