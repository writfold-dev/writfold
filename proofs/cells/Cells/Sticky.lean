import Extracted.WritfoldCells

/-!
# Sticky prompt header laws (`writfold_cells::sticky`, #1907)

Theorems over the Charon/Aeneas translation of `crates/writfold-cells/src/sticky.rs`:
1. `resolve_total`: `sticky::resolve` terminates for every `top + 2 ≤ Usize.max`.
2. `height_conserved`: `sticky_rows + body_rows = vp`, with `pinned.isSome ↔ sticky_rows = 2`
   and `pinned.isNone ↔ sticky_rows = 0`.
3. `body_floor`: whenever pinned, `6 ≤ body_rows` and `8 ≤ vp`.
4. `pinned_is_strictly_above`: pinned span ends at or before `top` with
   `scrolled_past = top - span.start ≥ 1`.
5. `no_duplicate_with_visible_prompt`: pinned span ends at or before `body_start`.
6. `never_occludes_any_prompt`: whenever pinned (`sticky_rows > 0`), every span
   either ends at or before `top` or starts at or after `top + sticky_rows`.
7. `nearest_above_maximality`: pinned index is the largest span ending `≤ top`.
8. `monotone_in_scroll`: pinned index is monotone non-decreasing in `top`.
9. `zero_jitter_stability`: `body_start = top + sticky_rows`, and any prompt
   starting at `≤ top + 1` with `end > top` forces `pinned = none`.
10. `empty_and_top_unpinned`: empty spans, `top = 0`, or `vp < 8` always yield
    `pinned = none` and `sticky_rows = 0`.
11. `jump_lands_unpinned` and `pre_cut_iff`: `prev_prompt` / `next_prompt` land
    strictly before / after `top` with `resolve` unpinned, and
    `is_pre_cut span (some c) = true ↔ span.end ≤ c`.
-/

open Aeneas Aeneas.Std Result
open writfold_cells

namespace Cells.Sticky

/-- Sorted, non-empty, non-overlapping transcript row spans for user prompts. -/
def ValidSpans (spans : List sticky.Span) : Prop :=
  (∀ i (hi : i < spans.length), spans[i].start.val < spans[i].«end».val) ∧
  (∀ i j (hij : i < j) (hj : j < spans.length), spans[i].«end».val ≤ spans[j].start.val)

private theorem valid_start_mono {spans : List sticky.Span} (hv : ValidSpans spans)
    {i j : Nat} (hij : i ≤ j) (hj : j < spans.length) :
    spans[i].start.val ≤ spans[j].start.val := by
  by_cases heq : i = j
  · subst heq; exact Nat.le_refl _
  · have hlt : i < j := Nat.lt_of_le_of_ne hij heq
    have h1 := hv.1 i (by omega)
    have h2 := hv.2 i j hlt hj
    omega

private theorem valid_end_mono {spans : List sticky.Span} (hv : ValidSpans spans)
    {i j : Nat} (hij : i ≤ j) (hj : j < spans.length) :
    spans[i].«end».val ≤ spans[j].«end».val := by
  by_cases heq : i = j
  · subst heq; exact Nat.le_refl _
  · have hlt : i < j := Nat.lt_of_le_of_ne hij heq
    have h1 := hv.2 i j hlt hj
    have h2 := hv.1 j hj
    omega

private theorem bind_ok_spec {α β : Type} (x : α) (f : α → Result β) (P : β → Prop)
    (h : f x ⦃ P ⦄) : (Std.bind (ok x) f) ⦃ P ⦄ :=
  WP.spec_bind ((WP.spec_ok x).mpr rfl) fun y hy => by rw [← hy]; exact h

private theorem saturating_sub_val (a b : Usize) :
    (core.num.Usize.saturating_sub a b).val = a.val - b.val := by
  have hlt : a.val - b.val < 2 ^ System.Platform.numBits := by scalar_tac
  have hdef : (core.num.Usize.saturating_sub a b).val =
      (BitVec.ofNat (UScalarTy.numBits UScalarTy.Usize) (max 0 (a.val - b.val))).toNat := rfl
  rw [hdef, BitVec.toNat_ofNat]
  have hmax : max 0 (a.val - b.val) = a.val - b.val := Nat.max_eq_right (Nat.zero_le _)
  rw [hmax]
  exact Nat.mod_eq_of_lt hlt

private theorem min_viewport_val : sticky.MIN_VIEWPORT.val = 8 := by
  simp [sticky.MIN_VIEWPORT]

private theorem sticky_height_val : sticky.STICKY_HEIGHT.val = 2 := by
  simp [sticky.STICKY_HEIGHT]

/-- Loop invariant specification of `sticky.latest_above_loop`. -/
theorem latest_above_loop_spec (spans : Slice sticky.Span) (top : Usize)
    (best : Option Usize) (i : Usize)
    (hi : i.val ≤ spans.val.length)
    (hbest : match best with
      | none => ∀ j, j < i.val → ∀ (hjl : j < spans.val.length),
          top.val < spans.val[j].«end».val
      | some idx =>
        ∃ (hidx : idx.val < spans.val.length),
          idx.val < i.val ∧
          spans.val[idx.val].«end».val ≤ top.val ∧
          ∀ j, j < i.val → ∀ (hjl : j < spans.val.length),
            spans.val[j].«end».val ≤ top.val → j ≤ idx.val) :
    sticky.latest_above_loop spans top best i ⦃ r =>
      match r with
      | none => ∀ j (hj : j < spans.val.length), top.val < spans.val[j].«end».val
      | some idx =>
        ∃ (hidx : idx.val < spans.val.length),
          spans.val[idx.val].«end».val ≤ top.val ∧
          ∀ j (hj : j < spans.val.length), spans.val[j].«end».val ≤ top.val → j ≤ idx.val ⦄ := by
  unfold sticky.latest_above_loop
  apply loop.spec_decr_nat
    (fun s : Option Usize × Usize => spans.val.length - s.2.val)
    (fun s : Option Usize × Usize =>
      s.2.val ≤ spans.val.length ∧
      match s.1 with
      | none => ∀ j (hj : j < s.2.val) (hjl : j < spans.val.length),
          top.val < spans.val[j].«end».val
      | some idx =>
        ∃ (hidx : idx.val < spans.val.length),
          idx.val < s.2.val ∧
          spans.val[idx.val].«end».val ≤ top.val ∧
          ∀ j (hj : j < s.2.val) (hjl : j < spans.val.length),
            spans.val[j].«end».val ≤ top.val → j ≤ idx.val)
  · intro ⟨b, k⟩ ⟨hk, hb⟩
    dsimp only at hk hb
    unfold sticky.latest_above_loop.body
    dsimp only
    split
    · rename_i hlt
      have hklt : k.val < spans.val.length := by scalar_tac
      step as ⟨ sp, hsp ⟩
      have hsp_eq : sp = spans.val[k.val]'hklt := by simpa using hsp
      split
      · rename_i hle
        apply bind_ok_spec
        step as ⟨ k1, hk1 ⟩
        have hk1v : k1.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        refine ⟨hklt, by omega, ?_, ?_⟩
        · have h1 : sp.«end».val ≤ top.val := by scalar_tac
          simpa [hsp_eq] using h1
        · intro j hj _ _
          omega
      · rename_i hgt
        apply bind_ok_spec
        step as ⟨ k1, hk1 ⟩
        have hk1v : k1.val = k.val + 1 := by scalar_tac
        have hspgt : top.val < (spans.val[k.val]'hklt).«end».val := by
          have : top.val < sp.«end».val := by scalar_tac
          simpa [hsp_eq] using this
        refine ⟨by omega, ?_, by omega⟩
        cases b with
        | none =>
          intro j hj hjl
          by_cases hjk : j < k.val
          · exact hb j hjk hjl
          · have hjeq : j = k.val := by omega
            subst hjeq; exact hspgt
        | some idx =>
          rcases hb with ⟨hidx, hidxk, hend, hmax⟩
          refine ⟨hidx, by omega, hend, ?_⟩
          intro j hj hjl hje
          by_cases hjk : j < k.val
          · exact hmax j hjk hjl hje
          · have hjeq : j = k.val := by omega
            subst hjeq; omega
    · rename_i hge
      have hkeq : k.val = spans.val.length := by scalar_tac
      simp only [WP.spec_ok]
      cases b with
      | none =>
        intro j hj
        exact hb j (by omega) hj
      | some idx =>
        rcases hb with ⟨hidx, _, hend, hmax⟩
        exact ⟨hidx, hend, fun j hj hje => hmax j (by omega) hj hje⟩
  · exact ⟨hi, hbest⟩

/-- Full specification of `sticky.latest_above`. -/
theorem latest_above_spec (spans : Slice sticky.Span) (top : Usize) :
    sticky.latest_above spans top ⦃ r =>
      match r with
      | none => ∀ j (hj : j < spans.val.length), top.val < spans.val[j].«end».val
      | some idx =>
        ∃ (hidx : idx.val < spans.val.length),
          spans.val[idx.val].«end».val ≤ top.val ∧
          ∀ j (hj : j < spans.val.length), spans.val[j].«end».val ≤ top.val → j ≤ idx.val ⦄ := by
  unfold sticky.latest_above
  exact latest_above_loop_spec spans top none 0#usize (by scalar_tac) (fun j hj _ => by scalar_tac)

/-- Full specification of `sticky.resolve`, from which all resolve laws follow. -/
theorem resolve_spec (spans : Slice sticky.Span) (top vp : Usize)
    (htop : top.val + 2 ≤ Usize.max) :
    sticky.resolve spans top vp ⦃ r =>
      r.sticky_rows.val + r.body_rows.val = vp.val ∧
      r.body_start.val = top.val + r.sticky_rows.val ∧
      match r.pinned with
      | none =>
        r.sticky_rows.val = 0 ∧
        r.scrolled_past.val = 0 ∧
        (vp.val < 8 ∨ top.val = 0 ∨
          (∀ j (hj : j < spans.val.length), top.val < spans.val[j].«end».val) ∨
          (∃ i, ∃ (hi : i < spans.val.length), ∃ (hn : i + 1 < spans.val.length),
            spans.val[i].«end».val ≤ top.val ∧
            (∀ j (hj : j < spans.val.length), spans.val[j].«end».val ≤ top.val → j ≤ i) ∧
            spans.val[i + 1].start.val < top.val + 2))
      | some idx =>
        8 ≤ vp.val ∧
        0 < top.val ∧
        r.sticky_rows.val = 2 ∧
        6 ≤ r.body_rows.val ∧
        ∃ (hi : idx.val < spans.val.length),
          spans.val[idx.val].«end».val ≤ top.val ∧
          r.scrolled_past.val = top.val - spans.val[idx.val].start.val ∧
          (∀ j (hj : j < spans.val.length), spans.val[j].«end».val ≤ top.val → j ≤ idx.val) ∧
          (∀ (hn : idx.val + 1 < spans.val.length), top.val + 2 ≤ spans.val[idx.val + 1].start.val) ⦄ := by
  unfold sticky.resolve
  have hmv := min_viewport_val
  have hsh := sticky_height_val
  split
  · rename_i hvplt
    simp only [WP.spec_ok]
    have hv : vp.val < 8 := by scalar_tac
    exact ⟨by scalar_tac, by scalar_tac, by scalar_tac, by scalar_tac, Or.inl hv⟩
  · rename_i hvpge
    have hvp8 : 8 ≤ vp.val := by scalar_tac
    split
    · rename_i htop0
      simp only [WP.spec_ok]
      have ht0 : top.val = 0 := by scalar_tac
      exact ⟨by scalar_tac, by scalar_tac, by scalar_tac, by scalar_tac, Or.inr (Or.inl ht0)⟩
    · rename_i htopne
      have htop_pos : 0 < top.val := by
        have hne : top.val ≠ 0 := by
          intro h
          apply htopne
          apply UScalar.eq_of_val_eq
          simpa using h
        omega
      apply WP.spec_bind (latest_above_spec spans top)
      intro o ho
      cases o with
      | none =>
        simp only [WP.spec_ok]
        exact ⟨by scalar_tac, by scalar_tac, by scalar_tac, by scalar_tac, Or.inr (Or.inr (Or.inl ho))⟩
      | some idx =>
        rcases ho with ⟨hidx, hend, hmax⟩
        step as ⟨ body_start, hbs ⟩
        have hbsv : body_start.val = top.val + 2 := by scalar_tac
        step as ⟨ next_idx, hni ⟩
        have hniv : next_idx.val = idx.val + 1 := by scalar_tac
        have hblocked :
            (if next_idx < Slice.len spans then do
                let s ← Slice.index_usize spans next_idx
                ok (decide (s.start < body_start))
              else ok false) ⦃ (b : Bool) =>
              b = true ↔ ∃ (hn : idx.val + 1 < spans.val.length),
                spans.val[idx.val + 1].start.val < top.val + 2 ⦄ := by
          split
          · rename_i hnlt
            have hn : idx.val + 1 < spans.val.length := by scalar_tac
            step as ⟨ sn, hsn ⟩
            have hsn_eq : sn = spans.val[idx.val + 1]'hn := by
              have : sn = spans.val[next_idx.val]'(by omega) := by simpa using hsn
              simpa [hniv] using this
            simp only [decide_eq_true_eq]
            constructor
            · intro hlt
              have : sn.start.val < body_start.val := by scalar_tac
              exact ⟨hn, by rw [← hsn_eq]; omega⟩
            · rintro ⟨_, hlt⟩
              have : sn.start.val < body_start.val := by rw [hsn_eq]; omega
              scalar_tac
          · rename_i hnge
            have hge : spans.val.length ≤ idx.val + 1 := by scalar_tac
            simp only [WP.spec_ok]
            constructor
            · intro h; exact absurd h (by decide)
            · rintro ⟨hn, _⟩; omega
        apply WP.spec_bind hblocked
        intro blocked hblk
        split
        · rename_i hbt
          simp only [WP.spec_ok]
          rcases hblk.mp hbt with ⟨hn, hlt⟩
          refine ⟨by scalar_tac, by scalar_tac, by scalar_tac, by scalar_tac,
            Or.inr (Or.inr (Or.inr ⟨idx.val, hidx, hn, hend, hmax, hlt⟩))⟩
        · rename_i hbf
          have hnb : blocked = false := by cases blocked <;> simp_all
          have hclear : ∀ (hn : idx.val + 1 < spans.val.length),
              top.val + 2 ≤ spans.val[idx.val + 1].start.val := by
            intro hn
            by_contra hlt
            have h1 : spans.val[idx.val + 1].start.val < top.val + 2 := by omega
            have h2 := hblk.mpr ⟨hn, h1⟩
            rw [hnb] at h2
            exact Bool.false_ne_true h2
          step as ⟨ br, hbr ⟩
          have hbrv : br.val = vp.val - 2 := by scalar_tac
          step as ⟨ sp, hsp ⟩
          have hsp_eq : sp = spans.val[idx.val]'hidx := by simpa using hsp
          unfold lift; apply bind_ok_spec
          simp only [WP.spec_ok]
          refine ⟨by omega, by omega, hvp8, htop_pos, hsh, by omega, hidx, hend, ?_, hmax, hclear⟩
          rw [saturating_sub_val, hsp_eq]

/-- 1. `sticky::resolve` terminates for every `top + 2 ≤ Usize.max`. -/
theorem resolve_total (spans : Slice sticky.Span) (top vp : Usize)
    (htop : top.val + 2 ≤ Usize.max) :
    sticky.resolve spans top vp ⦃ _ => True ⦄ :=
  WP.spec_mono (resolve_spec spans top vp htop) (fun _ _ => trivial)

/-- 2. Viewport height is conserved, and `pinned` agrees with `sticky_rows ∈ {0, 2}`. -/
theorem height_conserved (spans : Slice sticky.Span) (top vp : Usize)
    (htop : top.val + 2 ≤ Usize.max) :
    sticky.resolve spans top vp ⦃ r =>
      r.sticky_rows.val + r.body_rows.val = vp.val ∧
      (r.pinned.isSome ↔ r.sticky_rows.val = 2) ∧
      (r.pinned.isNone ↔ r.sticky_rows.val = 0) ⦄ := by
  refine WP.spec_mono (resolve_spec spans top vp htop) ?_
  intro r ⟨hsum, _, hcase⟩
  cases hp : r.pinned with
  | none =>
    rw [hp] at hcase
    rcases hcase with ⟨hs0, _, _⟩
    exact ⟨hsum, by simp [hs0], by simp [hs0]⟩
  | some idx =>
    rw [hp] at hcase
    rcases hcase with ⟨_, _, hs2, _, _⟩
    exact ⟨hsum, by simp [hs2], by simp [hs2]⟩

/-- 3. Whenever pinned, at least 6 body rows remain and the viewport has at least 8 rows. -/
theorem body_floor (spans : Slice sticky.Span) (top vp : Usize)
    (htop : top.val + 2 ≤ Usize.max) :
    sticky.resolve spans top vp ⦃ r =>
      r.pinned.isSome → 6 ≤ r.body_rows.val ∧ 8 ≤ vp.val ⦄ := by
  refine WP.spec_mono (resolve_spec spans top vp htop) ?_
  intro r ⟨_, _, hcase⟩ hsome
  cases hp : r.pinned with
  | none => simp [hp] at hsome
  | some idx =>
    rw [hp] at hcase
    rcases hcase with ⟨hvp8, _, _, hbr6, _⟩
    exact ⟨hbr6, hvp8⟩

/-- 4. A pinned prompt lies strictly above `top` with `scrolled_past = top - start ≥ 1`. -/
theorem pinned_is_strictly_above (spans : Slice sticky.Span) (top vp : Usize)
    (hvalid : ValidSpans spans.val) (htop : top.val + 2 ≤ Usize.max) :
    sticky.resolve spans top vp ⦃ r =>
      ∀ i, r.pinned = some i →
        ∃ (hi : i.val < spans.val.length),
          spans.val[i.val].«end».val ≤ top.val ∧
          r.scrolled_past.val = top.val - spans.val[i.val].start.val ∧
          1 ≤ r.scrolled_past.val ⦄ := by
  refine WP.spec_mono (resolve_spec spans top vp htop) ?_
  intro r ⟨_, _, hcase⟩ i hi_eq
  rw [hi_eq] at hcase
  rcases hcase with ⟨_, _, _, _, hi, hend, hsp, _, _⟩
  have hlt := hvalid.1 i.val hi
  exact ⟨hi, hend, hsp, by omega⟩

/-- 5. A pinned prompt ends at or before `body_start` (never duplicated in the visible body). -/
theorem no_duplicate_with_visible_prompt (spans : Slice sticky.Span) (top vp : Usize)
    (htop : top.val + 2 ≤ Usize.max) :
    sticky.resolve spans top vp ⦃ r =>
      ∀ i, r.pinned = some i →
        ∃ (hi : i.val < spans.val.length),
          spans.val[i.val].«end».val ≤ r.body_start.val ⦄ := by
  refine WP.spec_mono (resolve_spec spans top vp htop) ?_
  intro r ⟨_, hbs, hcase⟩ i hi_eq
  rw [hi_eq] at hcase
  rcases hcase with ⟨_, _, hs2, _, hi, hend, _, _, _⟩
  exact ⟨hi, by omega⟩

/-- 6. Whenever the sticky bar is shown (`sticky_rows > 0`), no prompt overlaps
`[top, top + sticky_rows)`: every prompt either ends `≤ top` or starts `≥ top + sticky_rows`. -/
theorem never_occludes_any_prompt (spans : Slice sticky.Span) (top vp : Usize)
    (hvalid : ValidSpans spans.val) (htop : top.val + 2 ≤ Usize.max) :
    sticky.resolve spans top vp ⦃ r =>
      ∀ j (hj : j < spans.val.length),
        r.sticky_rows.val = 0 ∨
        spans.val[j].«end».val ≤ top.val ∨
        top.val + r.sticky_rows.val ≤ spans.val[j].start.val ⦄ := by
  refine WP.spec_mono (resolve_spec spans top vp htop) ?_
  intro r ⟨_, _, hcase⟩ j hj
  cases hp : r.pinned with
  | none =>
    rw [hp] at hcase
    exact Or.inl hcase.1
  | some idx =>
    rw [hp] at hcase
    rcases hcase with ⟨_, _, hs2, _, hi, hend, _, _, hclear⟩
    by_cases hji : j ≤ idx.val
    · have hle := valid_end_mono hvalid hji hi
      exact Or.inr (Or.inl (by omega))
    · have hn : idx.val + 1 < spans.val.length := by omega
      have h1 := hclear hn
      have h2 := valid_start_mono hvalid (show idx.val + 1 ≤ j by omega) hj
      exact Or.inr (Or.inr (by omega))

/-- 7. A pinned prompt is the largest index whose span ends at or before `top`. -/
theorem nearest_above_maximality (spans : Slice sticky.Span) (top vp : Usize)
    (htop : top.val + 2 ≤ Usize.max) :
    sticky.resolve spans top vp ⦃ r =>
      ∀ i, r.pinned = some i →
        ∀ j (hj : j < spans.val.length), spans.val[j].«end».val ≤ top.val → j ≤ i.val ⦄ := by
  refine WP.spec_mono (resolve_spec spans top vp htop) ?_
  intro r ⟨_, _, hcase⟩ i hi_eq j hj hje
  rw [hi_eq] at hcase
  rcases hcase with ⟨_, _, _, _, _, _, _, hmax, _⟩
  exact hmax j hj hje

/-- 8. Scrolling downward never decreases the pinned prompt index. -/
theorem monotone_in_scroll (spans : Slice sticky.Span) (top₁ top₂ vp : Usize)
    (hle : top₁.val ≤ top₂.val)
    (htop₁ : top₁.val + 2 ≤ Usize.max) (htop₂ : top₂.val + 2 ≤ Usize.max) :
    sticky.resolve spans top₁ vp ⦃ r₁ =>
      sticky.resolve spans top₂ vp ⦃ r₂ =>
        ∀ i₁ i₂, r₁.pinned = some i₁ → r₂.pinned = some i₂ → i₁.val ≤ i₂.val ⦄ ⦄ := by
  refine WP.spec_mono (resolve_spec spans top₁ vp htop₁) ?_
  intro r₁ ⟨_, _, hcase₁⟩
  refine WP.spec_mono (resolve_spec spans top₂ vp htop₂) ?_
  intro r₂ ⟨_, _, hcase₂⟩ i₁ i₂ hp₁ hp₂
  rw [hp₁] at hcase₁
  rw [hp₂] at hcase₂
  rcases hcase₁ with ⟨_, _, _, _, hi₁, hend₁, _, _, _⟩
  rcases hcase₂ with ⟨_, _, _, _, _, _, _, hmax₂, _⟩
  exact hmax₂ i₁.val hi₁ (by omega)

/-- 9. Fixed-coordinate projection (`body_start = top + sticky_rows`) and 2-row
arrival clearance (any prompt starting at `≤ top + 1` with `end > top` unpins). -/
theorem zero_jitter_stability (spans : Slice sticky.Span) (top vp : Usize)
    (hvalid : ValidSpans spans.val) (htop : top.val + 2 ≤ Usize.max) :
    sticky.resolve spans top vp ⦃ r =>
      r.body_start.val = top.val + r.sticky_rows.val ∧
      (∀ k (hk : k < spans.val.length),
        spans.val[k].start.val ≤ top.val + 1 →
        top.val < spans.val[k].«end».val →
        r.pinned = none) ⦄ := by
  refine WP.spec_mono (resolve_spec spans top vp htop) ?_
  intro r ⟨_, hbs, hcase⟩
  refine ⟨hbs, ?_⟩
  intro k hk hks hke
  cases hp : r.pinned with
  | none => rfl
  | some idx =>
    rw [hp] at hcase
    rcases hcase with ⟨_, _, _, _, hi, hend, _, _, hclear⟩
    by_cases hki : k ≤ idx.val
    · have hle := valid_end_mono hvalid hki hi
      omega
    · have hn : idx.val + 1 < spans.val.length := by omega
      have h1 := hclear hn
      have h2 := valid_start_mono hvalid (show idx.val + 1 ≤ k by omega) hk
      omega

/-- 10. Empty spans, `top = 0`, or a viewport shorter than 8 rows always yield unpinned. -/
theorem empty_and_top_unpinned (spans : Slice sticky.Span) (top vp : Usize)
    (htop : top.val + 2 ≤ Usize.max)
    (hcond : spans.val = [] ∨ top.val = 0 ∨ vp.val < 8) :
    sticky.resolve spans top vp ⦃ r => r.pinned = none ∧ r.sticky_rows.val = 0 ⦄ := by
  refine WP.spec_mono (resolve_spec spans top vp htop) ?_
  intro r ⟨_, _, hcase⟩
  cases hp : r.pinned with
  | none =>
    rw [hp] at hcase
    exact ⟨rfl, hcase.1⟩
  | some idx =>
    rw [hp] at hcase
    rcases hcase with ⟨hvp8, htop_pos, _, _, hi, _, _, _, _⟩
    rcases hcond with hemp | ht0 | hvp
    · simp [hemp] at hi
    · omega
    · omega

/-- Loop invariant specification of `sticky.prev_prompt_loop`. -/
theorem prev_prompt_loop_spec (spans : Slice sticky.Span) (top : Usize)
    (best : Option Usize) (i : Usize)
    (hi : i.val ≤ spans.val.length)
    (hbest : match best with
      | none => ∀ j, j < i.val → ∀ (hjl : j < spans.val.length),
          top.val ≤ spans.val[j].start.val
      | some s =>
        ∃ k, ∃ (hk : k < spans.val.length),
          k < i.val ∧
          spans.val[k].start = s ∧
          s.val < top.val ∧
          ∀ j, j < i.val → ∀ (hjl : j < spans.val.length),
            spans.val[j].start.val < top.val → j ≤ k) :
    sticky.prev_prompt_loop spans top best i ⦃ r =>
      match r with
      | none => ∀ j (hj : j < spans.val.length), top.val ≤ spans.val[j].start.val
      | some s =>
        ∃ k, ∃ (hk : k < spans.val.length),
          spans.val[k].start = s ∧
          s.val < top.val ∧
          ∀ j (hj : j < spans.val.length), spans.val[j].start.val < top.val → j ≤ k ⦄ := by
  unfold sticky.prev_prompt_loop
  apply loop.spec_decr_nat
    (fun s : Option Usize × Usize => spans.val.length - s.2.val)
    (fun s : Option Usize × Usize =>
      s.2.val ≤ spans.val.length ∧
      match s.1 with
      | none => ∀ j (hj : j < s.2.val) (hjl : j < spans.val.length),
          top.val ≤ spans.val[j].start.val
      | some v =>
        ∃ k, ∃ (hk : k < spans.val.length),
          k < s.2.val ∧
          spans.val[k].start = v ∧
          v.val < top.val ∧
          ∀ j (hj : j < s.2.val) (hjl : j < spans.val.length),
            spans.val[j].start.val < top.val → j ≤ k)
  · intro ⟨b, idx⟩ ⟨hidx, hb⟩
    dsimp only at hidx hb
    unfold sticky.prev_prompt_loop.body
    dsimp only
    split
    · rename_i hlt
      have hidxlt : idx.val < spans.val.length := by scalar_tac
      step as ⟨ sp, hsp ⟩
      have hsp_eq : sp = spans.val[idx.val]'hidxlt := by simpa using hsp
      split
      · rename_i hstlt
        apply bind_ok_spec
        step as ⟨ idx1, hidx1 ⟩
        have hidx1v : idx1.val = idx.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        refine ⟨idx.val, hidxlt, by omega, ?_, by scalar_tac, fun j hj _ _ => by omega⟩
        simp [hsp_eq]
      · rename_i hstge
        apply bind_ok_spec
        step as ⟨ idx1, hidx1 ⟩
        have hidx1v : idx1.val = idx.val + 1 := by scalar_tac
        have hspge : top.val ≤ (spans.val[idx.val]'hidxlt).start.val := by
          have : top.val ≤ sp.start.val := by scalar_tac
          simpa [hsp_eq] using this
        refine ⟨by omega, ?_, by omega⟩
        cases b with
        | none =>
          intro j hj hjl
          by_cases hji : j < idx.val
          · exact hb j hji hjl
          · have hjeq : j = idx.val := by omega
            subst hjeq; exact hspge
        | some v =>
          rcases hb with ⟨k, hk, hki, hks, hvt, hmax⟩
          refine ⟨k, hk, by omega, hks, hvt, ?_⟩
          intro j hj hjl hjs
          by_cases hji : j < idx.val
          · exact hmax j hji hjl hjs
          · have hjeq : j = idx.val := by omega
            subst hjeq; omega
    · rename_i hge
      have hieq : idx.val = spans.val.length := by scalar_tac
      simp only [WP.spec_ok]
      cases b with
      | none =>
        intro j hj
        exact hb j (by omega) hj
      | some v =>
        rcases hb with ⟨k, hk, _, hks, hvt, hmax⟩
        exact ⟨k, hk, hks, hvt, fun j hj hjs => hmax j (by omega) hj hjs⟩
  · exact ⟨hi, hbest⟩

/-- Full specification of `sticky.prev_prompt`. -/
theorem prev_prompt_spec (spans : Slice sticky.Span) (top : Usize) :
    sticky.prev_prompt spans top ⦃ r =>
      match r with
      | none => ∀ j (hj : j < spans.val.length), top.val ≤ spans.val[j].start.val
      | some s =>
        ∃ k, ∃ (hk : k < spans.val.length),
          spans.val[k].start = s ∧
          s.val < top.val ∧
          ∀ j (hj : j < spans.val.length), spans.val[j].start.val < top.val → j ≤ k ⦄ := by
  unfold sticky.prev_prompt
  exact prev_prompt_loop_spec spans top none 0#usize (by scalar_tac) (fun j hj _ => by scalar_tac)

/-- Loop invariant specification of `sticky.next_prompt_loop`. -/
theorem next_prompt_loop_spec (spans : Slice sticky.Span) (top : Usize)
    (found : Option Usize) (go : Bool) (i : Usize)
    (hi : i.val ≤ spans.val.length)
    (hinv :
      (go = true → found = none ∧
        ∀ j, j < i.val → ∀ (hjl : j < spans.val.length),
          spans.val[j].start.val ≤ top.val) ∧
      (go = false → ∃ s, ∃ k, ∃ (hk : k < spans.val.length),
        k < i.val ∧
        found = some s ∧
        spans.val[k].start = s ∧
        top.val < s.val ∧
        ∀ j, j < k → ∀ (hjl : j < spans.val.length),
          spans.val[j].start.val ≤ top.val)) :
    sticky.next_prompt_loop spans top found go i ⦃ r =>
      match r with
      | none => ∀ j (hj : j < spans.val.length), spans.val[j].start.val ≤ top.val
      | some s =>
        ∃ k, ∃ (hk : k < spans.val.length),
          spans.val[k].start = s ∧
          top.val < s.val ∧
          ∀ j (hj : j < spans.val.length), top.val < spans.val[j].start.val → k ≤ j ⦄ := by
  unfold sticky.next_prompt_loop
  apply loop.spec_decr_nat
    (fun s : Option Usize × Bool × Usize =>
      (if s.2.1 then 1 else 0) + (spans.val.length - s.2.2.val))
    (fun s : Option Usize × Bool × Usize =>
      s.2.2.val ≤ spans.val.length ∧
      (s.2.1 = true → s.1 = none ∧
        ∀ j (hj : j < s.2.2.val) (hjl : j < spans.val.length),
          spans.val[j].start.val ≤ top.val) ∧
      (s.2.1 = false → ∃ v, ∃ k, ∃ (hk : k < spans.val.length),
        k < s.2.2.val ∧
        s.1 = some v ∧
        spans.val[k].start = v ∧
        top.val < v.val ∧
        ∀ j (hj : j < k) (hjl : j < spans.val.length),
          spans.val[j].start.val ≤ top.val))
  · intro ⟨f, gob, idx⟩ ⟨hidx, hgo, hstop⟩
    dsimp only at hidx hgo hstop
    unfold sticky.next_prompt_loop.body
    dsimp only
    cases gob
    · simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
      rcases hstop rfl with ⟨v, k, hk, _, hf, hks, htv, hmin⟩
      rw [hf]
      refine ⟨k, hk, hks, htv, ?_⟩
      intro j hj hgt
      by_contra hlt
      have hjk : j < k := by omega
      have := hmin j hjk hj
      omega
    · simp only [↓reduceIte]
      rcases hgo rfl with ⟨hf_none, hprev⟩
      split
      · rename_i hlt
        have hidxlt : idx.val < spans.val.length := by scalar_tac
        step as ⟨ sp, hsp ⟩
        have hsp_eq : sp = spans.val[idx.val]'hidxlt := by simpa using hsp
        split
        · rename_i hgt
          apply bind_ok_spec
          step as ⟨ idx1, hidx1 ⟩
          have hidx1v : idx1.val = idx.val + 1 := by scalar_tac
          refine ⟨by omega, fun h => absurd h (by decide), ?_, by simp; omega⟩
          intro _
          refine ⟨sp.start, idx.val, hidxlt, by omega, rfl, ?_, by scalar_tac, hprev⟩
          simp [hsp_eq]
        · rename_i hle
          apply bind_ok_spec
          step as ⟨ idx1, hidx1 ⟩
          have hidx1v : idx1.val = idx.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, fun h => absurd h (by decide), by simp; omega⟩
          intro _
          refine ⟨hf_none, ?_⟩
          intro j hj hjl
          by_cases hji : j < idx.val
          · exact hprev j hji hjl
          · have hjeq : j = idx.val := by omega
            subst hjeq
            have : sp.start.val ≤ top.val := by scalar_tac
            simpa [hsp_eq] using this
      · rename_i hge
        have hieq : idx.val = spans.val.length := by scalar_tac
        simp only [WP.spec_ok, hf_none]
        intro j hj
        exact hprev j (by omega) hj
  · exact ⟨hi, hinv⟩

/-- Full specification of `sticky.next_prompt`. -/
theorem next_prompt_spec (spans : Slice sticky.Span) (top : Usize) :
    sticky.next_prompt spans top ⦃ r =>
      match r with
      | none => ∀ j (hj : j < spans.val.length), spans.val[j].start.val ≤ top.val
      | some s =>
        ∃ k, ∃ (hk : k < spans.val.length),
          spans.val[k].start = s ∧
          top.val < s.val ∧
          ∀ j (hj : j < spans.val.length), top.val < spans.val[j].start.val → k ≤ j ⦄ := by
  unfold sticky.next_prompt
  exact next_prompt_loop_spec spans top none true 0#usize (by scalar_tac)
    ⟨fun _ => ⟨rfl, fun j hj _ => by scalar_tac⟩, fun h => absurd h (by decide)⟩

/-- 11a. Both `prev_prompt` and `next_prompt` land strictly before / after `top`
at a row where `resolve` is unpinned (revealing the jumped-to prompt at row 0). -/
theorem jump_lands_unpinned (spans : Slice sticky.Span) (top vp : Usize)
    (hvalid : ValidSpans spans.val) :
    sticky.prev_prompt spans top ⦃ p =>
      ∀ s, p = some s → s.val < top.val ∧
        (s.val + 2 ≤ Usize.max → sticky.resolve spans s vp ⦃ r => r.pinned = none ⦄) ⦄ ∧
    sticky.next_prompt spans top ⦃ n =>
      ∀ s, n = some s → top.val < s.val ∧
        (s.val + 2 ≤ Usize.max → sticky.resolve spans s vp ⦃ r => r.pinned = none ⦄) ⦄ := by
  have unpinned_at : ∀ (k : Nat) (hk : k < spans.val.length) (s : Usize),
      spans.val[k].start = s → s.val + 2 ≤ Usize.max →
      sticky.resolve spans s vp ⦃ r => r.pinned = none ⦄ := by
    intro k hk s hks hsmax
    refine WP.spec_mono (zero_jitter_stability spans s vp hvalid hsmax) ?_
    intro r ⟨_, hunpin⟩
    have hlt := hvalid.1 k hk
    exact hunpin k hk (by rw [hks]; omega) (by rw [hks] at hlt; omega)
  constructor
  · refine WP.spec_mono (prev_prompt_spec spans top) ?_
    intro p hp s hps
    rw [hps] at hp
    rcases hp with ⟨k, hk, hks, hst, _⟩
    exact ⟨hst, fun hsmax => unpinned_at k hk s hks hsmax⟩
  · refine WP.spec_mono (next_prompt_spec spans top) ?_
    intro n hn s hns
    rw [hns] at hn
    rcases hn with ⟨k, hk, hks, hts, _⟩
    exact ⟨hts, fun hsmax => unpinned_at k hk s hks hsmax⟩

/-- 11b. `is_pre_cut` holds iff `latest_cut` is `some c` and `span.end ≤ c`. -/
theorem pre_cut_iff (span : sticky.Span) (latest_cut : Option Usize) :
    sticky.is_pre_cut span latest_cut ⦃ b =>
      match latest_cut with
      | none => b = false
      | some c => b = true ↔ span.«end».val ≤ c.val ⦄ := by
  unfold sticky.is_pre_cut
  cases latest_cut with
  | none => simp only [WP.spec_ok]
  | some c =>
    simp only [WP.spec_ok]
    constructor
    · intro h; scalar_tac
    · intro h; scalar_tac

end Cells.Sticky
