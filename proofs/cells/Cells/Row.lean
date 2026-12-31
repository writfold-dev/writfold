/-!
# `Cells.Row`: Pure-Integer Row Placement Laws (#1400, #1923)

Pure `Nat` specification and proofs matching `crates/writfold-cells/src/row.rs`
(zero Aeneas/monadic WP boilerplate; standard Lean axioms only):
- `place_total`: `(place width parts).length = parts.length`.
- `place_within`: every placed span ends at or before `width`.
- `place_apart`: placed spans are ordered, disjoint, and separated by `gap`.
- `place_stays`: every staying part is placed whenever staying parts alone fit.
- `place_order`: a part is shortened or dropped only when every strictly
  lower-rank part has already given way.
- `place_still`: changing `want` within a part's `reserve` moves no span.
-/

namespace Cells.Row

/-- How a part responds to tight or spare room. -/
inductive Kind where
  | fixed
  | grows
  | yields
  deriving Repr, DecidableEq

/-- One candidate part of a row. -/
structure Part where
  want : Nat
  least : Nat
  reserve : Nat
  gap : Nat
  kind : Kind
  rank : Nat
  stays : Bool
  deriving Repr, DecidableEq

/-- Where a placed part stands on the row. -/
structure Span where
  start : Nat
  width : Nat
  deriving Repr, DecidableEq

/-- Full slot width of `part`: the larger of `want` and `reserve`. -/
def slotWidth (p : Part) : Nat :=
  if p.want ≥ p.reserve then p.want else p.reserve

/-- Minimum width of `part` when kept: `min(least, slot)` for `yields`, else `slot`. -/
def minWidth (p : Part) : Nat :=
  let slot := slotWidth p
  match p.kind with
  | .yields => if p.least ≤ slot then p.least else slot
  | .fixed | .grows => slot

/-- Whether `part` at `current` width can still give way (shorten or drop). -/
def canGiveWay (p : Part) (cur : Option Nat) : Bool :=
  match cur with
  | none => false
  | some w =>
    if p.kind == .yields && w > minWidth p then true
    else !p.stays

/-- Total cells used by `widths` (with gaps between placed parts). -/
def measureAux : List Part → List (Option Nat) → Bool → Nat
  | p :: ps, some w :: ws, hasPrev =>
    (if hasPrev then p.gap else 0) + w + measureAux ps ws true
  | _ :: ps, none :: ws, hasPrev =>
    measureAux ps ws hasPrev
  | _, _, _ => 0

/-- Total cells used if `widths.length = parts.length` and total ≤ `width`. -/
def measure (width : Nat) (parts : List Part) (widths : List (Option Nat)) : Option Nat :=
  if widths.length != parts.length then none
  else
    let used := measureAux parts widths false
    if used ≤ width then some used else none

/-- Minimum cells required by staying parts alone. -/
def staysMinAux : List Part → Bool → Nat
  | [], _ => 0
  | p :: ps, hasPrev =>
    if p.stays then
      (if hasPrev then p.gap else 0) + minWidth p + staysMinAux ps true
    else
      staysMinAux ps hasPrev

/-- Minimum cells required by staying parts alone. -/
def staysMinWidth (ps : List Part) : Nat :=
  staysMinAux ps false

/-- Starting widths: every part placed at its full slot width. -/
def initialWidths (parts : List Part) : List (Option Nat) :=
  parts.map (fun p => some (slotWidth p))

/-- Copy `widths` with position `idx` replaced by `val`. -/
def setAt (widths : List (Option Nat)) (idx : Nat) (val : Option Nat) : List (Option Nat) :=
  widths.set idx val

/-- Auxiliary scan for the rightmost part of strictly minimal rank that can give way. -/
def pickVictimAux (idx : Nat) (best : Option (Nat × Nat)) :
    List Part → List (Option Nat) → Option (Nat × Nat)
  | p :: ps, w :: ws =>
    let best' :=
      if canGiveWay p w then
        match best with
        | none => some (idx, p.rank)
        | some (_, br) => if p.rank ≤ br then some (idx, p.rank) else best
      else best
    pickVictimAux (idx + 1) best' ps ws
  | _, _ => best

/-- Index of the next part to give way: rightmost part of strictly minimal rank. -/
def pickVictim (parts : List Part) (widths : List (Option Nat)) : Option Nat :=
  if widths.length != parts.length then none
  else (pickVictimAux 0 none parts widths).map Prod.fst

/-- Apply one giving-way step to `victim`. -/
def stepVictim (width : Nat) (parts : List Part) (widths : List (Option Nat))
    (victim : Nat) : List (Option Nat) :=
  if widths.length != parts.length then widths
  else
    match parts[victim]?, widths[victim]? with
    | some part, some (some w) =>
      let minW := minWidth part
      if part.kind == .yields && w > minW then
        let shrunk := setAt widths victim (some minW)
        match measure width parts shrunk with
        | some usedAtMin =>
          let slack := width - usedAtMin
          let diff := w - minW
          let add := if slack < diff then slack else 0
          setAt widths victim (some (minW + add))
        | none => shrunk
      else
        setAt widths victim none
    | _, _ => widths

/-- Convert a fitting `widths` list into placed spans, giving leftover slack to the first `grows` part. -/
def emitSpansAux (width slack cursor : Nat) (hasPrev grew : Bool) :
    List Part → List (Option Nat) → List (Option Span)
  | [], _ => []
  | _ :: ps, [] => none :: emitSpansAux width slack cursor hasPrev grew ps []
  | _ :: ps, none :: ws => none :: emitSpansAux width slack cursor hasPrev grew ps ws
  | p :: ps, some w :: ws =>
    let g := if hasPrev then p.gap else 0
    let start := if g ≤ width - cursor then cursor + g else width
    let isGrows := !grew && p.kind == .grows
    let extra := if isGrows then slack else 0
    let avail := width - start
    let target := min (w + extra) avail
    some { start := start, width := target } ::
      emitSpansAux width slack (start + target) true (grew || isGrows) ps ws

/-- Convert a fitting `widths` list into placed spans. -/
def emitSpans (width : Nat) (parts : List Part) (widths : List (Option Nat))
    (used : Nat) : List (Option Span) :=
  emitSpansAux width (width - used) 0 false false parts widths

/-- Fallback when even staying parts alone exceed `width`. -/
def fallbackStaysAux (width cursor : Nat) (hasPrev : Bool) :
    List Part → List (Option Span)
  | [] => []
  | p :: ps =>
    if !p.stays then
      none :: fallbackStaysAux width cursor hasPrev ps
    else
      let g := if hasPrev then p.gap else 0
      if g ≤ width - cursor then
        let start := cursor + g
        let avail := width - start
        let minW := minWidth p
        if minW ≤ avail then
          let take := min (slotWidth p) avail
          some { start := start, width := take } ::
            fallbackStaysAux width (start + take) true ps
        else if p.kind == .yields then
          some { start := start, width := avail } ::
            fallbackStaysAux width (start + avail) true ps
        else
          none :: fallbackStaysAux width cursor hasPrev ps
      else
        none :: fallbackStaysAux width cursor hasPrev ps

/-- Fallback placement when staying parts alone exceed `width`. -/
def fallbackStays (width : Nat) (parts : List Part) : List (Option Span) :=
  fallbackStaysAux width 0 false parts

/-- Termination fuel: each part can shrink at most once and drop at most once (`2 * n + 1`). -/
def placeLoop (width : Nat) (parts : List Part) (widths : List (Option Nat)) :
    Nat → Option (List (Option Nat) × Nat)
  | 0 =>
    match measure width parts widths with
    | some used => some (widths, used)
    | none => none
  | fuel + 1 =>
    match measure width parts widths with
    | some used => some (widths, used)
    | none =>
      match pickVictim parts widths with
      | some v => placeLoop width parts (stepVictim width parts widths v) fuel
      | none => none

/-- Place `parts` into a row of `width` cells. -/
def place (width : Nat) (parts : List Part) : List (Option Span) :=
  match placeLoop width parts (initialWidths parts) (2 * parts.length + 1) with
  | some (ws, used) => emitSpans width parts ws used
  | none => fallbackStays width parts

/-! ### Structural Validity Predicate (`SpansOk`) -/

/-- Valid placed spans starting at or after `cursor`: proves length, within, and apart in one pass. -/
def SpansOk (width cursor : Nat) (hasPrev : Bool) :
    List Part → List (Option Span) → Prop
  | [], [] => True
  | _ :: ps, none :: ss => SpansOk width cursor hasPrev ps ss
  | p :: ps, some s :: ss =>
    (if hasPrev then cursor + p.gap ≤ s.start else cursor ≤ s.start) ∧
    s.start + s.width ≤ width ∧
    SpansOk width (s.start + s.width) true ps ss
  | _, _ => False

private theorem spansOk_len {width cursor : Nat} {hasPrev : Bool}
    {ps : List Part} {ss : List (Option Span)} (h : SpansOk width cursor hasPrev ps ss) :
    ss.length = ps.length := by
  induction ps generalizing cursor hasPrev ss with
  | nil => cases ss with | nil => rfl | cons _ _ => exact False.elim h
  | cons _ rest ih =>
    cases ss with
    | nil => exact False.elim h
    | cons s stail =>
      cases s with
      | none => simp [ih h]
      | some _ => simp [ih h.2.2]

private theorem spansOk_within {width cursor : Nat} {hasPrev : Bool}
    {ps : List Part} {ss : List (Option Span)} (h : SpansOk width cursor hasPrev ps ss) :
    ∀ i (hi : i < ss.length) s, ss[i] = some s → s.start + s.width ≤ width := by
  induction ps generalizing cursor hasPrev ss with
  | nil => cases ss with | nil => intro _ hi; cases hi | cons _ _ => exact False.elim h
  | cons _ rest ih =>
    cases ss with
    | nil => exact False.elim h
    | cons s0 stail =>
      intro i hi s hs
      cases s0 with
      | none =>
        cases i with
        | zero => simp at hs
        | succ k => exact ih h k (by simpa using hi) s hs
      | some sp =>
        cases i with
        | zero =>
          simp only [List.getElem_cons_zero, Option.some.injEq] at hs
          subst hs; exact h.2.1
        | succ k => exact ih h.2.2 k (by simpa using hi) s hs

private theorem spansOk_ge {width cursor : Nat} {hasPrev : Bool}
    {ps : List Part} {ss : List (Option Span)} (h : SpansOk width cursor hasPrev ps ss) :
    ∀ i (hi : i < ss.length) (hip : i < ps.length) s,
      ss[i] = some s → (if hasPrev then cursor + ps[i].gap ≤ s.start else cursor ≤ s.start) := by
  induction ps generalizing cursor hasPrev ss with
  | nil => cases ss with | nil => intro _ hi; cases hi | cons _ _ => exact False.elim h
  | cons p rest ih =>
    cases ss with
    | nil => exact False.elim h
    | cons s0 stail =>
      intro i hi hip s hs
      cases s0 with
      | none =>
        cases i with
        | zero => simp at hs
        | succ k => exact ih h k (by simpa using hi) (Nat.lt_of_succ_lt_succ hip) s hs
      | some sp =>
        cases i with
        | zero =>
          simp only [List.getElem_cons_zero, Option.some.injEq] at hs
          subst hs; exact h.1
        | succ k =>
          have hrec := ih h.2.2 k (by simpa using hi) (Nat.lt_of_succ_lt_succ hip) s hs
          simp only [↓reduceIte, List.getElem_cons_succ] at hrec ⊢
          have h1 := h.1
          cases hasPrev <;> simp at h1 ⊢ <;> omega

private theorem spansOk_apart {width cursor : Nat} {hasPrev : Bool}
    {ps : List Part} {ss : List (Option Span)} (h : SpansOk width cursor hasPrev ps ss) :
    ∀ i j (hi : i < ss.length) (hj : j < ss.length) (hjp : j < ps.length) si sj,
      i < j → ss[i] = some si → ss[j] = some sj →
      si.start + si.width + ps[j].gap ≤ sj.start := by
  induction ps generalizing cursor hasPrev ss with
  | nil => cases ss with | nil => intro _ _ hi; cases hi | cons _ _ => exact False.elim h
  | cons p rest ih =>
    cases ss with
    | nil => exact False.elim h
    | cons s0 stail =>
      intro i j hi hj hjp si sj hlt hsi hsj
      cases s0 with
      | none =>
        cases i with
        | zero => simp at hsi
        | succ ki =>
          cases j with
          | zero => omega
          | succ kj =>
            exact ih h ki kj (by simpa using hi) (by simpa using hj) (Nat.lt_of_succ_lt_succ hjp)
              si sj (Nat.lt_of_succ_lt_succ hlt) hsi hsj
      | some sp =>
        cases j with
        | zero => omega
        | succ kj =>
          cases i with
          | zero =>
            simp only [List.getElem_cons_zero, Option.some.injEq] at hsi
            subst hsi
            simpa using spansOk_ge h.2.2 kj (by simpa using hj) (Nat.lt_of_succ_lt_succ hjp) sj hsj
          | succ ki =>
            exact ih h.2.2 ki kj (by simpa using hi) (by simpa using hj) (Nat.lt_of_succ_lt_succ hjp)
              si sj (Nat.lt_of_succ_lt_succ hlt) hsi hsj

private theorem emitSpansAux_ok (width slack cursor : Nat) (hasPrev grew : Bool)
    (ps : List Part) (ws : List (Option Nat))
    (hlen : ws.length = ps.length)
    (hfit : cursor + measureAux ps ws hasPrev + (if grew then 0 else slack) ≤ width) :
    SpansOk width cursor hasPrev ps (emitSpansAux width slack cursor hasPrev grew ps ws) := by
  induction ps generalizing cursor hasPrev grew ws with
  | nil => cases ws <;> simp [emitSpansAux, SpansOk]
  | cons p rest ih =>
    cases ws with
    | nil => simp at hlen
    | cons w wtail =>
      have hlen' : wtail.length = rest.length := by simpa using hlen
      cases w with
      | none =>
        exact ih cursor hasPrev grew wtail hlen' (by simpa [measureAux] using hfit)
      | some wv =>
        have hmeas : measureAux (p :: rest) (some wv :: wtail) hasPrev =
            (if hasPrev then p.gap else 0) + wv + measureAux rest wtail true := rfl
        rw [hmeas] at hfit
        let g := if hasPrev then p.gap else 0
        have hg_le : g ≤ width - cursor := by omega
        let start := cursor + g
        let isGrows := !grew && p.kind == .grows
        let extra := if isGrows then slack else 0
        have htarget_le : wv + extra ≤ width - start := by
          cases grew <;> cases hk : p.kind <;>
            simp [isGrows, extra, start, g, hk] at hfit ⊢ <;> omega
        have hnext_fit :
            start + (wv + extra) + measureAux rest wtail true +
            (if (grew || isGrows) then 0 else slack) ≤ width := by
          cases grew <;> cases hk : p.kind <;>
            simp [isGrows, extra, start, g, hk] at hfit ⊢ <;> omega
        unfold emitSpansAux
        have hstep : (if g ≤ width - cursor then cursor + g else width) = start := by
          simp [hg_le, start]
        have hmin : min (wv + extra) (width - start) = wv + extra := Nat.min_eq_left htarget_le
        dsimp only
        change SpansOk width cursor hasPrev (p :: rest)
          (some { start := if g ≤ width - cursor then cursor + g else width,
                  width := min (wv + extra) (width - if g ≤ width - cursor then cursor + g else width) } ::
            emitSpansAux width slack
              ((if g ≤ width - cursor then cursor + g else width) +
                min (wv + extra) (width - if g ≤ width - cursor then cursor + g else width))
              true (grew || isGrows) rest wtail)
        rw [hstep, hmin]
        refine ⟨by cases hasPrev <;> simp [start, g], by dsimp only; omega, ?_⟩
        exact ih (start + (wv + extra)) true (grew || isGrows) wtail hlen' hnext_fit

private theorem fallbackStaysAux_ok (width cursor : Nat) (hasPrev : Bool)
    (ps : List Part) (hcur : cursor ≤ width) :
    SpansOk width cursor hasPrev ps (fallbackStaysAux width cursor hasPrev ps) := by
  induction ps generalizing cursor hasPrev with
  | nil => simp [fallbackStaysAux, SpansOk]
  | cons p rest ih =>
    unfold fallbackStaysAux
    by_cases hst : p.stays = true
    · simp only [hst, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
      by_cases hg : (if hasPrev then p.gap else 0) ≤ width - cursor
      · simp only [hg, ↓reduceIte]
        by_cases hm : minWidth p ≤ width - (cursor + if hasPrev then p.gap else 0)
        · simp only [hm, ↓reduceIte, SpansOk]
          refine ⟨by cases hasPrev <;> simp, by omega, ih _ true (by omega)⟩
        · simp only [hm, ↓reduceIte]
          by_cases hy : (p.kind == .yields) = true
          · simp only [hy, ↓reduceIte, SpansOk]
            refine ⟨by cases hasPrev <;> simp, by omega, ih _ true (by omega)⟩
          · simp only [hy]
            exact ih cursor hasPrev hcur
      · simp only [hg, ↓reduceIte, SpansOk]
        exact ih cursor hasPrev hcur
    · simp only [hst, Bool.not_false, ↓reduceIte, SpansOk]
      exact ih cursor hasPrev hcur

/-! ### Core Theorems (R1–R6) -/

theorem min_le_slot (p : Part) : minWidth p ≤ slotWidth p := by
  unfold minWidth
  cases p.kind <;> simp only
  · omega
  · omega
  · split <;> omega

theorem measure_le_width (width : Nat) (parts : List Part) (ws : List (Option Nat))
    (used : Nat) (h : measure width parts ws = some used) : used ≤ width := by
  unfold measure at h
  split at h
  · cases h
  · dsimp only at h
    split at h
    · simp only [Option.some.injEq] at h; subst h; assumption
    · cases h

private theorem placeLoop_measure (width : Nat) (parts : List Part)
    (ws : List (Option Nat)) (fuel : Nat) (res : List (Option Nat) × Nat)
    (h : placeLoop width parts ws fuel = some res) :
    measure width parts res.1 = some res.2 := by
  induction fuel generalizing ws with
  | zero =>
    unfold placeLoop at h
    cases hm : measure width parts ws with
    | none => rw [hm] at h; cases h
    | some u => rw [hm] at h; simp only [Option.some.injEq] at h; subst h; exact hm
  | succ f ih =>
    unfold placeLoop at h
    cases hm : measure width parts ws with
    | some u => rw [hm] at h; simp only [Option.some.injEq] at h; subst h; exact hm
    | none =>
      rw [hm] at h
      cases hp : pickVictim parts ws with
      | none => rw [hp] at h; cases h
      | some v => rw [hp] at h; exact ih _ h

private theorem place_ok (width : Nat) (parts : List Part) :
    SpansOk width 0 false parts (place width parts) := by
  unfold place
  cases hpl : placeLoop width parts (initialWidths parts) (2 * parts.length + 1) with
  | none => exact fallbackStaysAux_ok width 0 false parts (Nat.zero_le width)
  | some pair =>
    have hm := placeLoop_measure width parts (initialWidths parts) (2 * parts.length + 1) pair hpl
    unfold measure at hm
    split at hm
    · cases hm
    · rename_i hne
      dsimp only at hm
      split at hm
      · rename_i hle
        simp only [Option.some.injEq] at hm
        have hlen : pair.1.length = parts.length := by
          by_cases he : pair.1.length = parts.length
          · exact he
          · simp [he] at hne
        have hfit : 0 + measureAux parts pair.1 false + (if false then 0 else width - pair.2) ≤ width := by
          simp only [Bool.false_eq_true, ↓reduceIte]
          rw [← hm]; omega
        exact emitSpansAux_ok width (width - pair.2) 0 false false parts pair.1 hlen hfit
      · cases hm

/-- Law R1 (Total): `place` always returns one entry per part. -/
theorem place_total (width : Nat) (parts : List Part) :
    (place width parts).length = parts.length :=
  spansOk_len (place_ok width parts)

/-- Law R2 (Within): every placed span ends at or before `width`. -/
theorem place_within (width : Nat) (parts : List Part) :
    ∀ i (hi : i < (place width parts).length) s,
      (place width parts)[i] = some s → s.start + s.width ≤ width :=
  spansOk_within (place_ok width parts)

/-- Law R3 (Apart): placed spans are ordered, disjoint, and separated by `parts[j].gap`. -/
theorem place_apart (width : Nat) (parts : List Part) :
    ∀ i j (hi : i < (place width parts).length) (hj : j < (place width parts).length)
      (hjp : j < parts.length) si sj,
      i < j →
      (place width parts)[i] = some si →
      (place width parts)[j] = some sj →
      si.start + si.width + parts[j].gap ≤ sj.start :=
  spansOk_apart (place_ok width parts)

/-! ### Stays, Order, and Stillness Laws (R4–R6) -/

/-- Remaining giving-way steps for a single part (at most 2: shrink then drop). -/
def partScore (p : Part) (cur : Option Nat) : Nat :=
  match cur with
  | none => 0
  | some w =>
    (if p.kind == .yields && w > minWidth p then 1 else 0) + (if p.stays then 0 else 1)

/-- Total remaining giving-way steps across all parts. -/
def totalScore : List Part → List (Option Nat) → Nat
  | p :: ps, w :: ws => partScore p w + totalScore ps ws
  | _, _ => 0

/-- Loop invariant preserved by every giving-way step. -/
def PlaceInv (ps : List Part) (ws : List (Option Nat)) : Prop :=
  ws.length = ps.length ∧
  (∀ i (hi : i < ps.length) (hw : i < ws.length),
    (ps[i].stays = true → ∃ w, ws[i] = some w ∧ minWidth ps[i] ≤ w ∧ w ≤ slotWidth ps[i]) ∧
    (∀ w, ws[i] = some w → minWidth ps[i] ≤ w ∧ w ≤ slotWidth ps[i]) ∧
    ((ws[i] ≠ some (slotWidth ps[i])) →
      ∀ j (hj : j < ps.length) (hjw : j < ws.length),
        ps[j].rank < ps[i].rank → canGiveWay ps[j] ws[j] = false))

private theorem totalScore_le_twice (ps : List Part) (ws : List (Option Nat)) :
    totalScore ps ws ≤ 2 * ps.length := by
  induction ps generalizing ws with
  | nil => simp [totalScore]
  | cons p rest ih =>
    cases ws with
    | nil => simp [totalScore]
    | cons w wtail =>
      have hih := ih wtail
      have hp : partScore p w ≤ 2 := by
        cases w with
        | none => simp [partScore]
        | some wv =>
          unfold partScore
          by_cases h1 : (p.kind == .yields && decide (wv > minWidth p)) = true <;>
          by_cases h2 : p.stays = true <;> simp [h1, h2]
      simp only [totalScore, List.length_cons]
      omega

private theorem pickVictimAux_spec (idx : Nat) (best : Option (Nat × Nat))
    (allPs : List Part) (allWs : List (Option Nat))
    (ps : List Part) (ws : List (Option Nat))
    (hdropP : ps = allPs.drop idx) (hdropW : ws = allWs.drop idx)
    (hlen : allWs.length = allPs.length)
    (hbest_valid : ∀ bi br, best = some (bi, br) →
      ∃ h : bi < allPs.length, bi < idx ∧
        allPs[bi].rank = br ∧ canGiveWay allPs[bi] (allWs[bi]'(by omega)) = true)
    (hbest_min : ∀ j, j < idx → ∀ (hja : j < allPs.length),
      canGiveWay allPs[j] (allWs[j]'(by omega)) = true →
      ∃ bi br, best = some (bi, br) ∧ br ≤ allPs[j].rank) :
    let res := pickVictimAux idx best ps ws
    (∀ bi br, res = some (bi, br) →
      ∃ h : bi < allPs.length, allPs[bi].rank = br ∧
        canGiveWay allPs[bi] (allWs[bi]'(by omega)) = true) ∧
    (∀ j (hj : j < allPs.length),
      canGiveWay allPs[j] (allWs[j]'(by omega)) = true →
      ∃ bi br, res = some (bi, br) ∧ br ≤ allPs[j].rank) := by
  induction ps generalizing idx best ws with
  | nil =>
    have hge : allPs.length ≤ idx := by
      have := congrArg List.length hdropP; simp at this; omega
    refine ⟨?_, ?_⟩
    · intro bi br hres
      cases ws <;> simp [pickVictimAux] at hres
      · rcases hbest_valid bi br hres with ⟨h, _, hr, hc⟩; exact ⟨h, hr, hc⟩
      · rcases hbest_valid bi br hres with ⟨h, _, hr, hc⟩; exact ⟨h, hr, hc⟩
    · intro j hj hcg
      cases ws <;> simp [pickVictimAux]
      · exact hbest_min j (by omega) hj hcg
      · exact hbest_min j (by omega) hj hcg
  | cons p rest ih =>
    have hidx_lt : idx < allPs.length := by
      have := congrArg List.length hdropP; simp at this; omega
    have hidx_w : idx < allWs.length := by omega
    cases ws with
    | nil =>
      have := congrArg List.length hdropW; simp at this; omega
    | cons w wtail =>
      have hp_eq : p = allPs[idx] := by
        have h1 : (allPs.drop idx)[0]? = some p := by rw [← hdropP]; rfl
        rw [List.getElem?_drop, Nat.add_zero, List.getElem?_eq_getElem hidx_lt] at h1
        exact (Option.some.inj h1).symm
      have hw_eq : w = allWs[idx] := by
        have h1 : (allWs.drop idx)[0]? = some w := by rw [← hdropW]; rfl
        rw [List.getElem?_drop, Nat.add_zero, List.getElem?_eq_getElem hidx_w] at h1
        exact (Option.some.inj h1).symm
      have hdropP' : rest = allPs.drop (idx + 1) := by
        have := congrArg List.tail hdropP; simpa [List.tail_drop] using this
      have hdropW' : wtail = allWs.drop (idx + 1) := by
        have := congrArg List.tail hdropW; simpa [List.tail_drop] using this
      unfold pickVictimAux
      dsimp only
      apply ih (idx + 1) _ wtail hdropP' hdropW'
      · intro bi br hb
        split at hb
        · rename_i hcg
          cases best with
          | none =>
            simp only [Option.some.injEq, Prod.mk.injEq] at hb
            rcases hb with ⟨rfl, rfl⟩
            exact ⟨hidx_lt, by omega, hp_eq.symm ▸ rfl, by rw [← hp_eq, ← hw_eq]; exact hcg⟩
          | some pair =>
            dsimp only at hb
            split at hb
            · simp only [Option.some.injEq, Prod.mk.injEq] at hb
              rcases hb with ⟨rfl, rfl⟩
              exact ⟨hidx_lt, by omega, hp_eq.symm ▸ rfl, by rw [← hp_eq, ← hw_eq]; exact hcg⟩
            · rcases hbest_valid bi br hb with ⟨h, hlt, hr, hc⟩
              exact ⟨h, by omega, hr, hc⟩
        · rcases hbest_valid bi br hb with ⟨h, hlt, hr, hc⟩
          exact ⟨h, by omega, hr, hc⟩
      · intro j hj hja hcgj
        by_cases hjeq : j = idx
        · subst hjeq
          have hcgp : canGiveWay p w = true := by rw [hp_eq, hw_eq]; exact hcgj
          simp only [hcgp, ↓reduceIte]
          cases hbo : best with
          | none => exact ⟨j, p.rank, rfl, by rw [hp_eq]; exact Nat.le_refl _⟩
          | some pair =>
            dsimp only
            split
            · exact ⟨j, p.rank, rfl, by rw [hp_eq]; exact Nat.le_refl _⟩
            · exact ⟨pair.1, pair.2, rfl, by rw [hp_eq] at *; omega⟩
        · have hjlt : j < idx := by omega
          rcases hbest_min j hjlt hja hcgj with ⟨bi, br, hbo, hbr⟩
          split
          · rw [hbo]; dsimp only
            split
            · exact ⟨idx, p.rank, rfl, by omega⟩
            · exact ⟨bi, br, rfl, hbr⟩
          · exact ⟨bi, br, hbo, hbr⟩

private theorem pickVictim_spec (parts : List Part) (ws : List (Option Nat))
    (hlen : ws.length = parts.length) :
    (∀ v, pickVictim parts ws = some v →
      ∃ hv : v < parts.length,
        canGiveWay parts[v] (ws[v]'(by omega)) = true ∧
        ∀ j (hj : j < parts.length),
          canGiveWay parts[j] (ws[j]'(by omega)) = true →
          parts[v].rank ≤ parts[j].rank) ∧
    (pickVictim parts ws = none →
      ∀ j (hj : j < parts.length),
        canGiveWay parts[j] (ws[j]'(by omega)) = false) := by
  have haux := pickVictimAux_spec 0 none parts ws parts ws (by simp) (by simp) hlen
    (fun _ _ h => by cases h) (fun _ hj => by omega)
  have hne : (ws.length != parts.length) = false := by simp [hlen]
  unfold pickVictim
  simp only [hne, Bool.false_eq_true, ↓reduceIte]
  refine ⟨?_, ?_⟩
  · intro v hv
    cases hres : pickVictimAux 0 none parts ws with
    | none => rw [hres] at hv; cases hv
    | some pair =>
      rw [hres] at hv
      simp only [Option.map_some, Option.some.injEq] at hv
      subst hv
      rcases haux.1 pair.1 pair.2 hres with ⟨hp, hr, hc⟩
      refine ⟨hp, hc, ?_⟩
      intro j hj hcg
      rcases haux.2 j hj hcg with ⟨bi, br, hres2, hle⟩
      rw [hres] at hres2
      simp only [Option.some.injEq] at hres2
      have hbr : pair.2 = br := by
        cases hres2; rfl
      omega
  · intro hnone j hj
    cases hcg : canGiveWay parts[j] (ws[j]'(by omega)) with
    | false => rfl
    | true =>
      rcases haux.2 j hj hcg with ⟨bi, br, hres, _⟩
      rw [hres] at hnone
      simp at hnone

private theorem totalScore_set_lt (ps : List Part) (ws : List (Option Nat))
    (v : Nat) (val : Option Nat)
    (hlen : ws.length = ps.length) (hv : v < ps.length)
    (hlt : partScore ps[v] val < partScore ps[v] (ws[v]'(by omega))) :
    totalScore ps (ws.set v val) < totalScore ps ws := by
  induction ps generalizing ws v with
  | nil => cases hv
  | cons p rest ih =>
    cases ws with
    | nil => simp at hlen
    | cons w wtail =>
      cases v with
      | zero =>
        simp only [List.set_cons_zero, totalScore, List.getElem_cons_zero] at hlt ⊢
        omega
      | succ k =>
        simp only [List.set_cons_succ, totalScore, List.getElem_cons_succ] at hlt ⊢
        have hih := ih wtail k (by simpa using hlen) (Nat.lt_of_succ_lt_succ hv) hlt
        omega

private theorem measureAux_set_some (ps : List Part) (ws : List (Option Nat))
    (hasPrev : Bool) (v a b : Nat)
    (hlen : ws.length = ps.length) (hv : v < ps.length)
    (hcur : ws[v]'(by omega) = some a) :
    measureAux ps (ws.set v (some b)) hasPrev + a =
    measureAux ps ws hasPrev + b := by
  induction ps generalizing ws hasPrev v with
  | nil => cases hv
  | cons p rest ih =>
    cases ws with
    | nil => simp at hlen
    | cons w wtail =>
      cases v with
      | zero =>
        simp only [List.getElem_cons_zero] at hcur
        subst hcur
        simp only [List.set_cons_zero, measureAux]
        omega
      | succ k =>
        simp only [List.getElem_cons_succ] at hcur
        have hih := ih wtail (if w.isSome then true else hasPrev) k (by simpa using hlen) (Nat.lt_of_succ_lt_succ hv) hcur
        cases w with
        | none =>
          simp only [Option.isSome_none, Bool.false_eq_true, ↓reduceIte] at hih
          simpa [List.set_cons_succ, measureAux] using hih
        | some w0 =>
          simp only [Option.isSome_some, ↓reduceIte] at hih
          simp only [List.set_cons_succ, measureAux]
          omega

private theorem staysMin_exact_aux (ps : List Part) (ws : List (Option Nat))
    (hasPrev : Bool)
    (hlen : ws.length = ps.length)
    (hbound : ∀ i (hi : i < ps.length) (hw : i < ws.length),
      (ps[i].stays = true → ∃ w, ws[i] = some w ∧ minWidth ps[i] ≤ w ∧ w ≤ slotWidth ps[i]) ∧
      canGiveWay ps[i] ws[i] = false) :
    measureAux ps ws hasPrev = staysMinAux ps hasPrev := by
  induction ps generalizing ws hasPrev with
  | nil => cases ws with | nil => rfl | cons _ _ => simp at hlen
  | cons p rest ih =>
    cases ws with
    | nil => simp at hlen
    | cons w wtail =>
      have h0 := hbound 0 (by simp) (by simp)
      simp only [List.getElem_cons_zero] at h0
      have htail : ∀ i (hi : i < rest.length) (hw : i < wtail.length),
          (rest[i].stays = true → ∃ w, wtail[i] = some w ∧ minWidth rest[i] ≤ w ∧ w ≤ slotWidth rest[i]) ∧
          canGiveWay rest[i] wtail[i] = false := fun i hi hw =>
        hbound (i + 1) (by simpa using hi) (by simpa using hw)
      cases hpst : p.stays with
      | true =>
        rcases h0.1 hpst with ⟨wv, rfl, hmin, hmax⟩
        have hcg := h0.2
        unfold canGiveWay at hcg
        have hw_eq : wv = minWidth p := by
          cases hk : p.kind with
          | fixed =>
            have : minWidth p = slotWidth p := by simp [minWidth, hk]
            omega
          | grows =>
            have : minWidth p = slotWidth p := by simp [minWidth, hk]
            omega
          | yields =>
            simp only [hk, beq_self_eq_true, Bool.true_and, hpst, Bool.not_true] at hcg
            by_cases hgt : wv > minWidth p
            · simp [hgt] at hcg
            · omega
        subst hw_eq
        simp only [measureAux, staysMinAux, hpst, ↓reduceIte]
        rw [ih wtail true (by simpa using hlen) htail]
      | false =>
        cases w with
        | none =>
          simp only [measureAux, staysMinAux, hpst, Bool.false_eq_true, ↓reduceIte]
          exact ih wtail hasPrev (by simpa using hlen) htail
        | some wv =>
          have hcg := h0.2
          unfold canGiveWay at hcg
          simp [hpst] at hcg

private theorem stepVictim_step (width : Nat) (ps : List Part) (ws : List (Option Nat))
    (v : Nat) (hinv : PlaceInv ps ws) (hv : pickVictim ps ws = some v) :
    let ws' := stepVictim width ps ws v
    PlaceInv ps ws' ∧
    (totalScore ps ws' < totalScore ps ws ∨ measure width ps ws' = some width) := by
  rcases hinv with ⟨hlen, hbody⟩
  rcases (pickVictim_spec ps ws hlen).1 v hv with ⟨hv_lt, hcg_v, hmin_rank⟩
  have hne : (ws.length != ps.length) = false := by simp [hlen]
  have hpw : ps[v]? = some ps[v] := List.getElem?_eq_getElem hv_lt
  have hww : ws[v]? = some (ws[v]'(by omega)) := List.getElem?_eq_getElem (by omega)
  cases hcur : ws[v]'(by omega) with
  | none => rw [hcur] at hcg_v; simp [canGiveWay] at hcg_v
  | some wv =>
    rw [hcur] at hww hcg_v
    have hwb := (hbody v hv_lt (by omega)).2.1 wv hcur
    have hupdate : ∀ val,
        (ps[v].stays = true → ∃ w', val = some w' ∧ minWidth ps[v] ≤ w' ∧ w' ≤ slotWidth ps[v]) →
        (∀ w', val = some w' → minWidth ps[v] ≤ w' ∧ w' ≤ slotWidth ps[v]) →
        (∀ j (hj : j < ps.length) (hjw : j < ws.length),
          canGiveWay ps[j] ((ws.set v val)[j]'(by simp [hlen]; exact hj)) = true →
          canGiveWay ps[j] ws[j] = true) →
        PlaceInv ps (ws.set v val) := by
      intro val hst_v hbd_v hmono_cg
      refine ⟨by simp [hlen], ?_⟩
      intro i hi hwi
      have hwi0 : i < ws.length := by simp [hlen] at hwi; omega
      by_cases hiv : i = v
      · subst hiv
        simp only [List.getElem_set_self]
        refine ⟨hst_v, hbd_v, ?_⟩
        intro _ j hj hjw hrank
        cases hcgj : canGiveWay ps[j] ((ws.set i val)[j]'(by simp [hlen]; exact hj)) with
        | false => rfl
        | true =>
          have hcg0 := hmono_cg j hj (by omega) hcgj
          have hle := hmin_rank j hj hcg0
          omega
      · simp only [List.getElem_set_ne (Ne.symm hiv)]
        have hb := hbody i hi hwi0
        refine ⟨hb.1, hb.2.1, ?_⟩
        intro hdiff j hj hjw hrank
        cases hcgj : canGiveWay ps[j] ((ws.set v val)[j]'(by simp [hlen]; exact hj)) with
        | false => rfl
        | true =>
          have hcg0 := hmono_cg j hj (by omega) hcgj
          have hfalse := hb.2.2 hdiff j hj (by omega) hrank
          rw [hfalse] at hcg0
          cases hcg0
    unfold stepVictim
    simp only [hne, Bool.false_eq_true, ↓reduceIte, hpw, hww]
    split
    · rename_i hyield
      simp only [Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at hyield
      rcases hyield with ⟨hkind, hgt⟩
      cases hmeas : measure width ps (setAt ws v (some (minWidth ps[v]))) with
      | some usedAtMin =>
        have hle_w := measure_le_width width ps _ usedAtMin hmeas
        have hmeas_eq : measureAux ps (ws.set v (some (minWidth ps[v]))) false = usedAtMin := by
          unfold measure setAt at hmeas
          have hlen' : ((ws.set v (some (minWidth ps[v]))).length != ps.length) = false := by simp [hlen]
          simp only [hlen', Bool.false_eq_true, ↓reduceIte] at hmeas
          split at hmeas
          · exact Option.some.inj hmeas
          · cases hmeas
        dsimp only [setAt]
        refine ⟨?_, ?_⟩
        · apply hupdate (some (minWidth ps[v] + if width - usedAtMin < wv - minWidth ps[v] then width - usedAtMin else 0))
          · intro _; refine ⟨_, rfl, by omega, ?_⟩; split <;> omega
          · intro w' hw'; simp only [Option.some.injEq] at hw'; subst hw'; split <;> omega
          · intro j hj hjw hcgj
            by_cases hjv : j = v
            · subst hjv; rw [hcur]; exact hcg_v
            · simp only [List.getElem_set_ne (Ne.symm hjv)] at hcgj; exact hcgj
        · split
          · rename_i hlt_diff
            right
            have h1 := measureAux_set_some ps ws false v wv (minWidth ps[v]) hlen hv_lt hcur
            have h2 := measureAux_set_some ps ws false v wv (minWidth ps[v] + (width - usedAtMin)) hlen hv_lt hcur
            have hsum_eq : measureAux ps (ws.set v (some (minWidth ps[v] + (width - usedAtMin)))) false = width := by
              omega
            unfold measure
            simp [hsum_eq, hlen]
          · left
            have hlt_score : partScore ps[v] (some (minWidth ps[v] + 0)) < partScore ps[v] (ws[v]'(by omega)) := by
              rw [hcur]; unfold partScore; simp [hkind, hgt]
            exact totalScore_set_lt ps ws v _ hlen hv_lt hlt_score
      | none =>
        dsimp only [setAt]
        refine ⟨?_, Or.inl ?_⟩
        · apply hupdate (some (minWidth ps[v]))
          · intro _; exact ⟨minWidth ps[v], rfl, Nat.le_refl _, min_le_slot ps[v]⟩
          · intro w' hw'; simp only [Option.some.injEq] at hw'; subst hw'; exact ⟨Nat.le_refl _, min_le_slot ps[v]⟩
          · intro j hj hjw hcgj
            by_cases hjv : j = v
            · subst hjv; rw [hcur]; exact hcg_v
            · simp only [List.getElem_set_ne (Ne.symm hjv)] at hcgj; exact hcgj
        · have hlt_score : partScore ps[v] (some (minWidth ps[v])) < partScore ps[v] (ws[v]'(by omega)) := by
            rw [hcur]; unfold partScore; simp [hkind, hgt]
          exact totalScore_set_lt ps ws v _ hlen hv_lt hlt_score
    · rename_i hnoty
      have hnstays : ps[v].stays = false := by
        unfold canGiveWay at hcg_v
        simp only [hnoty, Bool.false_eq_true, ↓reduceIte, Bool.not_eq_true'] at hcg_v
        exact hcg_v
      dsimp only [setAt]
      refine ⟨?_, Or.inl ?_⟩
      · apply hupdate none
        · intro hs; rw [hnstays] at hs; cases hs
        · intro _ h; cases h
        · intro j hj hjw hcgj
          by_cases hjv : j = v
          · subst hjv; simp [canGiveWay] at hcgj
          · simp only [List.getElem_set_ne (Ne.symm hjv)] at hcgj; exact hcgj
      · have hlt_score : partScore ps[v] none < partScore ps[v] (ws[v]'(by omega)) := by
          rw [hcur]; unfold partScore; simp [hnstays]
        exact totalScore_set_lt ps ws v none hlen hv_lt hlt_score

private theorem placeLoop_inv (width : Nat) (ps : List Part) (ws : List (Option Nat))
    (fuel : Nat) (hinv : PlaceInv ps ws) :
    (∀ res, placeLoop width ps ws fuel = some res → PlaceInv ps res.1) ∧
    (staysMinWidth ps ≤ width → totalScore ps ws + 1 ≤ fuel →
      ∃ res, placeLoop width ps ws fuel = some res) := by
  induction fuel generalizing ws with
  | zero =>
    refine ⟨?_, fun _ hle => by omega⟩
    intro res h
    unfold placeLoop at h
    cases hm : measure width ps ws with
    | none => rw [hm] at h; cases h
    | some u => rw [hm] at h; simp only [Option.some.injEq] at h; subst h; exact hinv
  | succ f ih =>
    refine ⟨?_, ?_⟩
    · intro res h
      unfold placeLoop at h
      cases hm : measure width ps ws with
      | some u => rw [hm] at h; simp only [Option.some.injEq] at h; subst h; exact hinv
      | none =>
        rw [hm] at h
        cases hv : pickVictim ps ws with
        | none => rw [hv] at h; cases h
        | some v =>
          rw [hv] at h
          have ⟨hinv', _⟩ := stepVictim_step width ps ws v hinv hv
          exact (ih _ hinv').1 res h
    · intro hstays hfuel
      unfold placeLoop
      cases hm : measure width ps ws with
      | some u => exact ⟨(ws, u), rfl⟩
      | none =>
        cases hv : pickVictim ps ws with
        | none =>
          have hnone := (pickVictim_spec ps ws hinv.1).2 hv
          have hmeas_eq : measureAux ps ws false = staysMinWidth ps :=
            staysMin_exact_aux ps ws false hinv.1 fun i hi hw =>
              ⟨(hinv.2 i hi hw).1, hnone i hi⟩
          unfold measure at hm
          have hne : (ws.length != ps.length) = false := by simp [hinv.1]
          simp only [hne, Bool.false_eq_true, ↓reduceIte, hmeas_eq, hstays] at hm
          cases hm
        | some v =>
          have ⟨hinv', hdec⟩ := stepVictim_step width ps ws v hinv hv
          cases hdec with
          | inl hlt => exact (ih _ hinv').2 hstays (by omega)
          | inr hfit_now =>
            cases f with
            | zero => dsimp only; unfold placeLoop; rw [hfit_now]; exact ⟨_, rfl⟩
            | succ f' => dsimp only; unfold placeLoop; rw [hfit_now]; exact ⟨_, rfl⟩

private theorem initialWidths_inv (ps : List Part) :
    PlaceInv ps (initialWidths ps) := by
  refine ⟨by simp [initialWidths], ?_⟩
  intro i hi hw
  simp only [initialWidths, List.getElem_map]
  refine ⟨fun _ => ⟨slotWidth ps[i], rfl, min_le_slot ps[i], Nat.le_refl _⟩, ?_, ?_⟩
  · intro w hw'; simp only [Option.some.injEq] at hw'; subst hw'; exact ⟨min_le_slot ps[i], Nat.le_refl _⟩
  · intro hne; exact absurd rfl hne

private theorem emitSpansAux_isSome (width slack cursor : Nat) (hasPrev grew : Bool)
    (ps : List Part) (ws : List (Option Nat)) (hlen : ws.length = ps.length) :
    ∀ i (hi : i < ps.length) (hres : i < (emitSpansAux width slack cursor hasPrev grew ps ws).length),
      (ws[i]'(by omega)).isSome = true →
      ((emitSpansAux width slack cursor hasPrev grew ps ws)[i]).isSome = true := by
  induction ps generalizing cursor hasPrev grew ws with
  | nil => intro _ hi; cases hi
  | cons p rest ih =>
    cases ws with
    | nil => simp at hlen
    | cons w wtail =>
      intro i hi hres hsome
      cases i with
      | zero =>
        cases w with
        | none => simp at hsome
        | some _ => simp [emitSpansAux]
      | succ k =>
        cases w with
        | none =>
          exact ih cursor hasPrev grew wtail (by simpa using hlen) k (Nat.lt_of_succ_lt_succ hi)
            (by simpa [emitSpansAux] using hres) (by simpa using hsome)
        | some _ =>
          exact ih _ true _ wtail (by simpa using hlen) k (Nat.lt_of_succ_lt_succ hi)
            (by simpa [emitSpansAux] using hres) (by simpa using hsome)

/-- Law R4 (Stays): every staying part is placed whenever staying parts alone fit `width`. -/
theorem place_stays (width : Nat) (parts : List Part)
    (hfit : staysMinWidth parts ≤ width) :
    ∀ i (hi : i < parts.length) (hres : i < (place width parts).length),
      parts[i].stays = true → ((place width parts)[i]).isSome = true := by
  have hinit := initialWidths_inv parts
  have hscore : totalScore parts (initialWidths parts) + 1 ≤ 2 * parts.length + 1 := by
    have := totalScore_le_twice parts (initialWidths parts); omega
  have ⟨res, hpl⟩ := (placeLoop_inv width parts (initialWidths parts) (2 * parts.length + 1) hinit).2 hfit hscore
  have hinv := (placeLoop_inv width parts (initialWidths parts) (2 * parts.length + 1) hinit).1 res hpl
  unfold place
  rw [hpl]
  intro i hi hres hstays
  have hwi : i < res.1.length := hinv.1 ▸ hi
  have ⟨w, hw, _, _⟩ := (hinv.2 i hi hwi).1 hstays
  apply emitSpansAux_isSome width (width - res.2) 0 false false parts res.1 hinv.1 i hi hres
  rw [hw]; rfl

/-- Law R5 (Order): in the fitting phase, any part that was shortened or dropped
    only yielded after every strictly lower-rank part could no longer give way. -/
theorem place_order (width : Nat) (parts : List Part) :
    ∀ res, placeLoop width parts (initialWidths parts) (2 * parts.length + 1) = some res →
      ∀ i (hi : i < parts.length) (hwi : i < res.1.length),
        res.1[i] ≠ some (slotWidth parts[i]) →
        ∀ j (hj : j < parts.length) (hwj : j < res.1.length),
          parts[j].rank < parts[i].rank →
          canGiveWay parts[j] res.1[j] = false := by
  intro res hpl
  have hinv := (placeLoop_inv width parts (initialWidths parts) (2 * parts.length + 1) (initialWidths_inv parts)).1 res hpl
  intro i hi hwi hdiff j hj hwj hrank
  exact (hinv.2 i hi hwi).2.2 hdiff j hj hwj hrank

/-- Two parts have identical layout geometry (e.g., `want` changed within `reserve`). -/
def SameGeometry (p1 p2 : Part) : Prop :=
  slotWidth p1 = slotWidth p2 ∧
  minWidth p1 = minWidth p2 ∧
  p1.gap = p2.gap ∧ p1.kind = p2.kind ∧ p1.rank = p2.rank ∧ p1.stays = p2.stays

/-- Pointwise `SameGeometry` across two part lists. -/
inductive SameGeometries : List Part → List Part → Prop where
  | nil : SameGeometries [] []
  | cons {a b : Part} {xs ys : List Part} :
      SameGeometry a b → SameGeometries xs ys → SameGeometries (a :: xs) (b :: ys)

private theorem sameGeometries_len {p1 p2 : List Part} (h : SameGeometries p1 p2) :
    p1.length = p2.length := by
  induction h with | nil => rfl | cons _ _ ih => simp [ih]

private theorem initialWidths_congr {p1 p2 : List Part} (h : SameGeometries p1 p2) :
    initialWidths p1 = initialWidths p2 := by
  induction h with
  | nil => rfl
  | cons hxy _ ih => simp only [initialWidths, List.map_cons, hxy.1]; exact congrArg _ ih

private theorem measureAux_congr {p1 p2 : List Part} (h : SameGeometries p1 p2)
    (ws : List (Option Nat)) (hasPrev : Bool) :
    measureAux p1 ws hasPrev = measureAux p2 ws hasPrev := by
  induction h generalizing ws hasPrev with
  | nil => cases ws <;> rfl
  | cons hxy _ ih =>
    cases ws with
    | nil => rfl
    | cons w wtail =>
      cases w with
      | none => exact ih wtail hasPrev
      | some _ => simp only [measureAux, hxy.2.2.1]; rw [ih wtail true]

private theorem measure_congr (width : Nat) {p1 p2 : List Part} (h : SameGeometries p1 p2)
    (ws : List (Option Nat)) :
    measure width p1 ws = measure width p2 ws := by
  simp only [measure, sameGeometries_len h, measureAux_congr h ws false]

private theorem canGiveWay_congr {a b : Part} (h : SameGeometry a b) (w : Option Nat) :
    canGiveWay a w = canGiveWay b w := by
  rcases h with ⟨_, hm, _, hk, _, hs⟩
  cases w <;> simp [canGiveWay, hm, hk, hs]

private theorem pickVictimAux_congr {p1 p2 : List Part} (h : SameGeometries p1 p2)
    (idx : Nat) (best : Option (Nat × Nat)) (ws : List (Option Nat)) :
    pickVictimAux idx best p1 ws = pickVictimAux idx best p2 ws := by
  induction h generalizing idx best ws with
  | nil => cases ws <;> rfl
  | cons hxy _ ih =>
    cases ws with
    | nil => rfl
    | cons w wtail =>
      simp only [pickVictimAux, canGiveWay_congr hxy w, hxy.2.2.2.2.1]
      exact ih (idx + 1) _ wtail

private theorem pickVictim_congr {p1 p2 : List Part} (h : SameGeometries p1 p2)
    (ws : List (Option Nat)) :
    pickVictim p1 ws = pickVictim p2 ws := by
  simp only [pickVictim, sameGeometries_len h, pickVictimAux_congr h 0 none ws]

private theorem getElem?_same {p1 p2 : List Part} (h : SameGeometries p1 p2) (k : Nat) :
    (p1[k]? = none ∧ p2[k]? = none) ∨
    (∃ a b, p1[k]? = some a ∧ p2[k]? = some b ∧ SameGeometry a b) := by
  induction h generalizing k with
  | nil => left; simp
  | cons hxy _ ih =>
    cases k with
    | zero => right; exact ⟨_, _, rfl, rfl, hxy⟩
    | succ k' => simpa using ih k'

private theorem stepVictim_congr (width : Nat) {p1 p2 : List Part} (h : SameGeometries p1 p2)
    (ws : List (Option Nat)) (v : Nat) :
    stepVictim width p1 ws v = stepVictim width p2 ws v := by
  unfold stepVictim
  simp only [sameGeometries_len h]
  split
  · rfl
  · rcases getElem?_same h v with ⟨h1, h2⟩ | ⟨a, b, h1, h2, hxy⟩
    · rw [h1, h2]
    · rw [h1, h2]
      cases ws[v]? with
      | none => rfl
      | some o =>
        cases o with
        | none => rfl
        | some _ => simp only [hxy.2.1, hxy.2.2.2.1, measure_congr width h]

private theorem placeLoop_congr (width : Nat) {p1 p2 : List Part} (h : SameGeometries p1 p2)
    (ws : List (Option Nat)) (fuel : Nat) :
    placeLoop width p1 ws fuel = placeLoop width p2 ws fuel := by
  induction fuel generalizing ws with
  | zero => simp [placeLoop, measure_congr width h]
  | succ f ih =>
    unfold placeLoop
    rw [measure_congr width h, pickVictim_congr h]
    cases measure width p2 ws with
    | some _ => rfl
    | none =>
      cases pickVictim p2 ws with
      | none => rfl
      | some v => dsimp only; rw [stepVictim_congr width h, ih]

private theorem emitSpansAux_congr (width slack cursor : Nat) (hasPrev grew : Bool)
    {p1 p2 : List Part} (h : SameGeometries p1 p2) (ws : List (Option Nat)) :
    emitSpansAux width slack cursor hasPrev grew p1 ws =
    emitSpansAux width slack cursor hasPrev grew p2 ws := by
  induction h generalizing cursor hasPrev grew ws with
  | nil => rfl
  | cons hxy _ ih =>
    cases ws with
    | nil => simp only [emitSpansAux]; exact congrArg _ (ih cursor hasPrev grew [])
    | cons w wtail =>
      cases w with
      | none => simp only [emitSpansAux]; exact congrArg _ (ih cursor hasPrev grew wtail)
      | some _ =>
        simp only [emitSpansAux, hxy.2.2.1, hxy.2.2.2.1]
        exact congrArg _ (ih _ true _ wtail)

private theorem fallbackStaysAux_congr (width cursor : Nat) (hasPrev : Bool)
    {p1 p2 : List Part} (h : SameGeometries p1 p2) :
    fallbackStaysAux width cursor hasPrev p1 = fallbackStaysAux width cursor hasPrev p2 := by
  induction h generalizing cursor hasPrev with
  | nil => rfl
  | @cons _ b _ _ hxy _ ih =>
    unfold fallbackStaysAux
    rw [hxy.1, hxy.2.1, hxy.2.2.1, hxy.2.2.2.1, hxy.2.2.2.2.2]
    by_cases hst : b.stays = true
    · simp only [hst, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
      by_cases hg : (if hasPrev then b.gap else 0) ≤ width - cursor
      · simp only [hg, ↓reduceIte]
        by_cases hm : minWidth b ≤ width - (cursor + if hasPrev then b.gap else 0)
        · simp only [hm, ↓reduceIte, ih _ true]
        · simp only [hm, ↓reduceIte]
          by_cases hy : (b.kind == Kind.yields) = true
          · simp only [hy, ↓reduceIte, ih _ true]
          · simp only [hy, Bool.false_eq_true, ↓reduceIte, ih cursor hasPrev]
      · simp only [hg, ↓reduceIte, ih cursor hasPrev]
    · simp only [hst, Bool.not_false, ↓reduceIte, ih cursor hasPrev]

/-- Law R6 (Still): changing `want` within a part's `reserve` (preserving `SameGeometries`)
    produces identical placed spans. -/
theorem place_still (width : Nat) (parts1 parts2 : List Part)
    (h : SameGeometries parts1 parts2) :
    place width parts1 = place width parts2 := by
  unfold place
  rw [sameGeometries_len h, initialWidths_congr h, placeLoop_congr width h]
  cases placeLoop width parts2 (initialWidths parts2) (2 * parts2.length + 1) with
  | none => exact fallbackStaysAux_congr width 0 false h
  | some pair => exact emitSpansAux_congr width (width - pair.2) 0 false false h pair.1

end Cells.Row
