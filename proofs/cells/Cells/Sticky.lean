/-!
# `Cells.Sticky`: Pure-Integer Sticky Prompt Header Laws (#1907, #1923)

Pure `Nat` specification and proofs matching `crates/writfold-cells/src/sticky.rs`
(zero Aeneas/monadic WP boilerplate; standard Lean axioms only):
- `height_conserved`, `body_floor`, `pinned_is_strictly_above`,
  `no_duplicate_with_visible_prompt`, `never_occludes_any_prompt`,
  `nearest_above_maximality`, `monotone_in_scroll`, `zero_jitter_stability`,
  `empty_and_top_unpinned`, `prev_prompt_spec`, `next_prompt_spec`,
  `jump_lands_unpinned`, and `pre_cut_iff`.
-/

namespace Cells.Sticky

/-- Minimum viewport rows required before the sticky prompt bar may appear. -/
def MIN_VIEWPORT : Nat := 8

/-- Height in screen rows of the sticky prompt bar (prompt band + hairline rule). -/
def STICKY_HEIGHT : Nat := 2

/-- Inclusive-start, exclusive-end transcript row span of a single user prompt. -/
structure Span where
  start : Nat
  «end» : Nat
  deriving Repr, DecidableEq

/-- Pure sticky layout decision for `(spans, top, viewportRows)`. -/
structure Layout where
  pinned : Option Nat
  stickyRows : Nat
  bodyStart : Nat
  bodyRows : Nat
  scrolledPast : Nat
  deriving Repr, DecidableEq

/-- Well-formed prompt spans: non-empty, sorted, non-overlapping. -/
def ValidSpans (spans : List Span) : Prop :=
  (∀ i (hi : i < spans.length), spans[i].start < spans[i].«end») ∧
  (∀ i j (hi : i < spans.length) (hj : j < spans.length), i < j →
    spans[i].«end» ≤ spans[j].start)

private theorem valid_start_mono {spans : List Span} (hv : ValidSpans spans)
    {i j : Nat} (hi : i < spans.length) (hj : j < spans.length) (hlt : i < j) :
    spans[i].start < spans[j].start :=
  Nat.lt_of_lt_of_le (hv.1 i hi) (hv.2 i j hi hj hlt)

private theorem valid_end_mono {spans : List Span} (hv : ValidSpans spans)
    {i j : Nat} (hi : i < spans.length) (hj : j < spans.length) (hlt : i < j) :
    spans[i].«end» < spans[j].«end» :=
  Nat.lt_of_le_of_lt (hv.2 i j hi hj hlt) (hv.1 j hj)

/-- Auxiliary scan tracking largest index `i < idx + rest.length` with `span.end ≤ top`. -/
def latestAboveAux (top idx : Nat) (best : Option Nat) : List Span → Option Nat
  | [] => best
  | s :: rest =>
    let best' := if s.«end» ≤ top then some idx else best
    latestAboveAux top (idx + 1) best' rest

/-- Largest index `i < spans.length` with `spans[i].end ≤ top`. -/
def latestAbove (spans : List Span) (top : Nat) : Option Nat :=
  latestAboveAux top 0 none spans

/-- Whether the prompt immediately after `idx` begins inside the 2-row sticky clearance zone. -/
def isBlocked (spans : List Span) (idx top : Nat) : Bool :=
  match spans[idx + 1]? with
  | some nextSpan => decide (nextSpan.start < top + STICKY_HEIGHT)
  | none => false

/-- Pure sticky layout decision matching `writfold_cells::sticky::resolve`. -/
def resolve (spans : List Span) (top vp : Nat) : Layout :=
  let unpinned : Layout := {
    pinned := none,
    stickyRows := 0,
    bodyStart := top,
    bodyRows := vp,
    scrolledPast := 0,
  }
  if vp < MIN_VIEWPORT || top == 0 then
    unpinned
  else
    match latestAbove spans top with
    | none => unpinned
    | some idx =>
      if isBlocked spans idx top then
        unpinned
      else
        let start := match spans[idx]? with
          | some sp => sp.start
          | none => 0
        {
          pinned := some idx,
          stickyRows := STICKY_HEIGHT,
          bodyStart := top + STICKY_HEIGHT,
          bodyRows := vp - STICKY_HEIGHT,
          scrolledPast := top - start,
        }

/-- Auxiliary scan for latest `span.start < top`. -/
def prevPromptAux (top : Nat) (best : Option Nat) : List Span → Option Nat
  | [] => best
  | s :: rest =>
    let best' := if s.start < top then some s.start else best
    prevPromptAux top best' rest

/-- Jump target for `Alt+Up` / `[`: latest `span.start < top`. -/
def prevPrompt (spans : List Span) (top : Nat) : Option Nat :=
  prevPromptAux top none spans

/-- Jump target for `Alt+Down` / `]`: earliest `span.start > top`. -/
def nextPrompt (spans : List Span) (top : Nat) : Option Nat :=
  match spans with
  | [] => none
  | s :: rest =>
    if s.start > top then some s.start else nextPrompt rest top

/-- Whether a prompt predates the latest compaction cut (`span.end ≤ cut`). -/
def isPreCut (span : Span) (latestCut : Option Nat) : Bool :=
  match latestCut with
  | some cut => decide (span.«end» ≤ cut)
  | none => false

private theorem latestAboveAux_spec (spans : List Span) (top idx : Nat) (best : Option Nat)
    (all : List Span)
    (hdrop : spans = all.drop idx)
    (hbest_lt : ∀ b, best = some b → b < idx)
    (hbest_le : ∀ b, best = some b →
      ∃ _ : b < all.length, all[b].«end» ≤ top)
    (hbest_max : ∀ j, j < idx → ∀ (hja : j < all.length),
      all[j].«end» ≤ top → ∃ b, best = some b ∧ j ≤ b) :
    let res := latestAboveAux top idx best spans
    (∀ b, res = some b → ∃ h : b < all.length, all[b].«end» ≤ top) ∧
    (∀ j (hj : j < all.length), all[j].«end» ≤ top → ∃ b, res = some b ∧ j ≤ b) := by
  induction spans generalizing idx best with
  | nil =>
    have hge : all.length ≤ idx := by
      have := congrArg List.length hdrop
      simp at this
      omega
    refine ⟨hbest_le, ?_⟩
    intro j hj hle
    exact hbest_max j (by omega) hj hle
  | cons s rest ih =>
    have hidx_lt : idx < all.length := by
      have := congrArg List.length hdrop
      simp at this
      omega
    have hs_eq : s = all[idx] := by
      have h1 : (all.drop idx)[0]? = some s := by rw [← hdrop]; rfl
      rw [List.getElem?_drop, Nat.add_zero, List.getElem?_eq_getElem hidx_lt] at h1
      exact (Option.some.inj h1).symm
    have hrest_drop : rest = all.drop (idx + 1) := by
      have := congrArg List.tail hdrop
      simpa [List.tail_drop] using this
    unfold latestAboveAux
    dsimp only
    split
    · rename_i hle
      apply ih (idx + 1) (some idx) hrest_drop
      · intro b hb; simp only [Option.some.injEq] at hb; omega
      · intro b hb
        simp only [Option.some.injEq] at hb
        subst hb
        exact ⟨hidx_lt, by rw [← hs_eq]; exact hle⟩
      · intro j hj hja _
        exact ⟨idx, rfl, by omega⟩
    · rename_i hgt
      apply ih (idx + 1) best hrest_drop
      · intro b hb; have := hbest_lt b hb; omega
      · exact hbest_le
      · intro j hj hja hjle
        by_cases heq : j = idx
        · subst heq
          rw [← hs_eq] at hjle
          exact absurd hjle hgt
        · exact hbest_max j (by omega) hja hjle

/-- `latestAbove` returns the largest index whose span ends at or before `top`. -/
theorem latest_above_spec (spans : List Span) (top : Nat) :
    (∀ b, latestAbove spans top = some b → ∃ h : b < spans.length, spans[b].«end» ≤ top) ∧
    (∀ j (hj : j < spans.length), spans[j].«end» ≤ top →
      ∃ b, latestAbove spans top = some b ∧ j ≤ b) := by
  apply latestAboveAux_spec spans top 0 none spans (by simp)
  · intro _ h; cases h
  · intro _ h; cases h
  · intro _ hj; omega

/-- Law S1: `stickyRows + bodyRows = vp` and `pinned.isSome ↔ stickyRows = 2`. -/
theorem height_conserved (spans : List Span) (top vp : Nat) :
    (resolve spans top vp).stickyRows + (resolve spans top vp).bodyRows = vp ∧
    ((resolve spans top vp).pinned.isSome = true ↔ (resolve spans top vp).stickyRows = STICKY_HEIGHT) := by
  unfold resolve MIN_VIEWPORT STICKY_HEIGHT
  split
  · simp
  · rename_i hcond
    have hvp : 8 ≤ vp := by
      simp only [Bool.or_eq_true, decide_eq_true_eq, beq_iff_eq, not_or] at hcond
      omega
    cases latestAbove spans top with
    | none => simp
    | some idx =>
      dsimp only
      split
      · simp
      · dsimp only
        refine ⟨by omega, ?_⟩
        simp

/-- Law S2: whenever pinned, `bodyRows ≥ 6` and `vp ≥ 8`. -/
theorem body_floor (spans : List Span) (top vp : Nat) :
    (resolve spans top vp).pinned.isSome = true →
    (resolve spans top vp).bodyRows ≥ 6 ∧ vp ≥ MIN_VIEWPORT := by
  unfold resolve MIN_VIEWPORT STICKY_HEIGHT
  split
  · intro h; simp at h
  · rename_i hcond
    have hvp : 8 ≤ vp := by
      simp only [Bool.or_eq_true, decide_eq_true_eq, beq_iff_eq, not_or] at hcond
      omega
    cases latestAbove spans top with
    | none => intro h; simp at h
    | some idx =>
      dsimp only
      split
      · intro h; simp at h
      · intro _; dsimp only; omega

/-- Law S3: any pinned span lies strictly above `top` with `scrolledPast = top - start ≥ 1`. -/
theorem pinned_is_strictly_above (spans : List Span) (top vp : Nat) (hv : ValidSpans spans) :
    ∀ i, (resolve spans top vp).pinned = some i →
      ∃ hi : i < spans.length,
        spans[i].«end» ≤ top ∧
        (resolve spans top vp).scrolledPast = top - spans[i].start ∧
        (resolve spans top vp).scrolledPast ≥ 1 := by
  unfold resolve
  split
  · intro _ h; cases h
  · cases hlat : latestAbove spans top with
    | none => intro _ h; cases h
    | some idx =>
      dsimp only
      split
      · intro _ h; cases h
      · intro i hi_eq
        dsimp only at hi_eq ⊢
        simp only [Option.some.injEq] at hi_eq
        subst hi_eq
        have ⟨hidx, hend⟩ := (latest_above_spec spans top).1 idx hlat
        have hlt := hv.1 idx hidx
        refine ⟨hidx, hend, ?_, ?_⟩
        · simp [List.getElem?_eq_getElem hidx]
        · simp [List.getElem?_eq_getElem hidx]
          omega

private theorem resolve_bodyStart (spans : List Span) (top vp : Nat) :
    (resolve spans top vp).bodyStart = top + (resolve spans top vp).stickyRows := by
  unfold resolve
  split
  · simp
  · cases latestAbove spans top with
    | none => simp
    | some _ => dsimp only; split <;> simp

/-- Law S4: pinned prompt never duplicates a visible prompt (`end ≤ bodyStart`). -/
theorem no_duplicate_with_visible_prompt (spans : List Span) (top vp : Nat)
    (hv : ValidSpans spans) :
    ∀ i, (resolve spans top vp).pinned = some i →
      ∃ hi : i < spans.length, spans[i].«end» ≤ (resolve spans top vp).bodyStart := by
  intro i hi
  have ⟨hidx, hend, _, _⟩ := pinned_is_strictly_above spans top vp hv i hi
  have hbody := resolve_bodyStart spans top vp
  exact ⟨hidx, by omega⟩

/-- Law S5: the sticky bar never occludes any prompt span. -/
theorem never_occludes_any_prompt (spans : List Span) (top vp : Nat) (hv : ValidSpans spans) :
    ∀ j (hj : j < spans.length),
      (resolve spans top vp).stickyRows = 0 ∨
      spans[j].«end» ≤ top ∨
      top + (resolve spans top vp).stickyRows ≤ spans[j].start := by
  unfold resolve
  split
  · intro _ _; left; rfl
  · cases hlat : latestAbove spans top with
    | none => intro _ _; left; rfl
    | some idx =>
      dsimp only
      split
      · intro _ _; left; rfl
      · rename_i hnotblk
        intro j hj
        by_cases hjle : spans[j].«end» ≤ top
        · right; left; exact hjle
        · right; right
          have ⟨hidx, hend⟩ := (latest_above_spec spans top).1 idx hlat
          have hidx_lt_j : idx < j := by
            by_cases hle : j ≤ idx
            · by_cases heq : j = idx
              · subst heq; exact absurd hend hjle
              · have hmono := valid_end_mono hv hj hidx (by omega)
                omega
            · omega
          have hnext_lt : idx + 1 < spans.length := by omega
          have hnext_ge : top + STICKY_HEIGHT ≤ spans[idx + 1].start := by
            unfold isBlocked at hnotblk
            rw [List.getElem?_eq_getElem hnext_lt] at hnotblk
            simp only [decide_eq_true_eq] at hnotblk
            omega
          by_cases hjeq : j = idx + 1
          · subst hjeq; dsimp only; exact hnext_ge
          · have hmono := valid_start_mono hv hnext_lt hj (by omega)
            dsimp only
            omega

/-- Law S6: any pinned index is the largest span ending at or before `top`. -/
theorem nearest_above_maximality (spans : List Span) (top vp : Nat) :
    ∀ i, (resolve spans top vp).pinned = some i →
      ∀ j (hj : j < spans.length), spans[j].«end» ≤ top → j ≤ i := by
  unfold resolve
  split
  · intro _ h; cases h
  · cases hlat : latestAbove spans top with
    | none => intro _ h; cases h
    | some idx =>
      dsimp only
      split
      · intro _ h; cases h
      · intro i hi_eq j hj hjle
        dsimp only at hi_eq
        simp only [Option.some.injEq] at hi_eq
        subst hi_eq
        have ⟨b, hb, hjb⟩ := (latest_above_spec spans top).2 j hj hjle
        rw [hlat] at hb
        simp only [Option.some.injEq] at hb
        omega

/-- Law S7: pinned index is monotone non-decreasing in scroll offset `top`. -/
theorem monotone_in_scroll (spans : List Span) (top₁ top₂ vp : Nat)
    (hle : top₁ ≤ top₂) :
    ∀ i₁ i₂,
      (resolve spans top₁ vp).pinned = some i₁ →
      (resolve spans top₂ vp).pinned = some i₂ →
      i₁ ≤ i₂ := by
  intro i₁ i₂ h1 h2
  have h1_lat : latestAbove spans top₁ = some i₁ := by
    unfold resolve at h1
    split at h1
    · cases h1
    · cases hl : latestAbove spans top₁ with
      | none => rw [hl] at h1; cases h1
      | some idx =>
        rw [hl] at h1; dsimp only at h1
        split at h1
        · cases h1
        · dsimp only at h1
          simp only [Option.some.injEq] at h1; subst h1; rfl
  have ⟨hi₁, hend₁⟩ := (latest_above_spec spans top₁).1 i₁ h1_lat
  exact nearest_above_maximality spans top₂ vp i₂ h2 i₁ hi₁ (Nat.le_trans hend₁ hle)

/-- Law S8: `bodyStart = top + stickyRows`, and any prompt arriving within `[top, top+2)` unpins. -/
theorem zero_jitter_stability (spans : List Span) (top vp : Nat) (hv : ValidSpans spans) :
    (resolve spans top vp).bodyStart = top + (resolve spans top vp).stickyRows ∧
    (∀ j (hj : j < spans.length),
      spans[j].start ≤ top + 1 → top < spans[j].«end» → (resolve spans top vp).pinned = none) := by
  refine ⟨resolve_bodyStart spans top vp, ?_⟩
  intro j hj hstart hend
  cases hpin : (resolve spans top vp).pinned with
  | none => rfl
  | some i =>
    have hsr : (resolve spans top vp).stickyRows = STICKY_HEIGHT :=
      (height_conserved spans top vp).2.mp (by rw [hpin]; rfl)
    have hno := never_occludes_any_prompt spans top vp hv j hj
    unfold STICKY_HEIGHT at hsr
    omega

/-- Law S9: empty spans, `top = 0`, or `vp < MIN_VIEWPORT` always unpin. -/
theorem empty_and_top_unpinned (spans : List Span) (top vp : Nat) :
    (spans = [] ∨ top = 0 ∨ vp < MIN_VIEWPORT) →
    (resolve spans top vp).pinned = none ∧ (resolve spans top vp).stickyRows = 0 := by
  intro h
  rcases h with rfl | rfl | hlt
  · unfold resolve latestAbove latestAboveAux
    split <;> simp
  · unfold resolve
    simp
  · unfold resolve
    simp [hlt]

private theorem prevPromptAux_spec (spans : List Span) (top : Nat) (best : Option Nat)
    (hbest_lt : ∀ b, best = some b → b < top) :
    let res := prevPromptAux top best spans
    (∀ b, res = some b → b < top) ∧
    (∀ b, res = some b → best = some b ∨ ∃ s ∈ spans, s.start = b) := by
  induction spans generalizing best with
  | nil =>
    exact ⟨hbest_lt, fun _ h => Or.inl h⟩
  | cons s rest ih =>
    unfold prevPromptAux
    dsimp only
    split
    · rename_i hlt
      have hih := ih (some s.start) (fun b hb => by simp only [Option.some.injEq] at hb; omega)
      refine ⟨hih.1, ?_⟩
      intro b hb
      rcases hih.2 b hb with h0 | ⟨x, hx, hxb⟩
      · simp only [Option.some.injEq] at h0
        exact Or.inr ⟨s, List.mem_cons_self .., h0⟩
      · exact Or.inr ⟨x, List.mem_cons_of_mem s hx, hxb⟩
    · have hih := ih best hbest_lt
      refine ⟨hih.1, ?_⟩
      intro b hb
      rcases hih.2 b hb with h0 | ⟨x, hx, hxb⟩
      · exact Or.inl h0
      · exact Or.inr ⟨x, List.mem_cons_of_mem s hx, hxb⟩

/-- `prevPrompt` lands strictly before `top` at an existing span start. -/
theorem prev_prompt_spec (spans : List Span) (top : Nat) :
    ∀ s, prevPrompt spans top = some s → s < top ∧ ∃ sp ∈ spans, sp.start = s := by
  intro s hs
  have h := prevPromptAux_spec spans top none (fun _ h => by cases h)
  refine ⟨h.1 s hs, ?_⟩
  rcases h.2 s hs with hnone | hex
  · cases hnone
  · exact hex

/-- `nextPrompt` lands strictly after `top` at an existing span start. -/
theorem next_prompt_spec (spans : List Span) (top : Nat) :
    ∀ s, nextPrompt spans top = some s → top < s ∧ ∃ sp ∈ spans, sp.start = s := by
  induction spans with
  | nil => intro _ h; cases h
  | cons sp rest ih =>
    intro s hs
    unfold nextPrompt at hs
    split at hs
    · rename_i hgt
      simp only [Option.some.injEq] at hs
      subst hs
      exact ⟨hgt, sp, List.mem_cons_self .., rfl⟩
    · rcases ih s hs with ⟨hgt, x, hx, hxs⟩
      exact ⟨hgt, x, List.mem_cons_of_mem sp hx, hxs⟩

/-- Law S10: jumping via `prevPrompt` or `nextPrompt` always lands unpinned. -/
theorem jump_lands_unpinned (spans : List Span) (top vp : Nat) (hv : ValidSpans spans) :
    (∀ s, prevPrompt spans top = some s → s < top ∧ (resolve spans s vp).pinned = none) ∧
    (∀ s, nextPrompt spans top = some s → top < s ∧ (resolve spans s vp).pinned = none) := by
  have unpin_at : ∀ s, (∃ sp ∈ spans, sp.start = s) → (resolve spans s vp).pinned = none := by
    intro s ⟨sp, hmem, hst⟩
    rw [List.mem_iff_getElem] at hmem
    rcases hmem with ⟨j, hj, hjeq⟩
    have hlt : s < spans[j].«end» := by
      have h1 := hv.1 j hj
      rw [hjeq] at h1
      rw [hjeq, ← hst]
      exact h1
    exact (zero_jitter_stability spans s vp hv).2 j hj (by rw [hjeq, hst]; omega) hlt
  refine ⟨?_, ?_⟩
  · intro s hs
    rcases prev_prompt_spec spans top s hs with ⟨hlt, hex⟩
    exact ⟨hlt, unpin_at s hex⟩
  · intro s hs
    rcases next_prompt_spec spans top s hs with ⟨hgt, hex⟩
    exact ⟨hgt, unpin_at s hex⟩

/-- Law S11: `isPreCut span (some cut)` holds iff `span.end ≤ cut` (and false for `none`). -/
theorem pre_cut_iff (span : Span) (latestCut : Option Nat) :
    (latestCut = none → isPreCut span latestCut = false) ∧
    (∀ cut, latestCut = some cut → (isPreCut span latestCut = true ↔ span.«end» ≤ cut)) := by
  cases latestCut with
  | none => simp [isPreCut]
  | some cut => simp [isPreCut]

end Cells.Sticky
