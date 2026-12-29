import Extracted.WritfoldCells

/-!
# Row placement laws (`writfold_cells::row`, #1400)

Theorems over the Charon/Aeneas translation of `crates/writfold-cells/src/row.rs`:
- `place_total`: returns a span list of length `parts.len` for every input.
- `place_within`: every placed span ends at or before `width`.
- `place_apart`: placed spans are ordered, disjoint, and separated by `gap`.
- `place_stays`: every staying part is placed whenever staying parts alone fit.
- `place_order`: a part is shortened or dropped only when every lower-rank part
  has already given way.
- `place_still`: changing `want` within a part's `reserve` yields the exact
  same placement (`row.place width parts1 = row.place width parts2`).
-/

open Aeneas Aeneas.Std Result
open writfold_cells

namespace Cells.Row

private theorem usize_eq {a b : Usize} (h : a.val = b.val) : a = b := by scalar_tac

private theorem spec_ok_exists {α : Type} {m : Result α} {P : α → Prop} (h : m ⦃ P ⦄) :
    ∃ v, m = ok v ∧ P v := by
  cases hm : m with
  | ret v => rw [hm] at h; exact ⟨v, rfl, (WP.spec_ok v).mp h⟩
  | vis e k => rw [hm, WP.spec_vis] at h; exact False.elim h
  | div => rw [hm, WP.spec_div] at h; exact False.elim h

private theorem slice_index_ok {α : Type} (s : Slice α) (i : Usize) (hi : i.val < s.val.length) :
    Slice.index_usize s i = ok (s.val[i.val]'hi) := by
  obtain ⟨v, hv, hveq⟩ := spec_ok_exists (Slice.index_usize_spec s i (by scalar_tac))
  rw [hv, hveq]

@[simp] private theorem vec_deref_val {α : Type} (v : alloc.vec.Vec α) :
    (alloc.vec.Vec.deref v).val = v.val := by
  simp [alloc.vec.Vec.deref]

private theorem bind_ok_spec {α β : Type} (x : α) (f : α → Result β) (P : β → Prop)
    (h : f x ⦃ P ⦄) : (Std.bind (ok x) f) ⦃ P ⦄ :=
  WP.spec_bind ((WP.spec_ok x).mpr rfl) fun y hy => by rw [← hy]; exact h

private theorem forall2_getElem {α β : Type} {R : α → β → Prop} {xs : List α} {ys : List β}
    (h : List.Forall₂ R xs ys) (i : Nat) (hx : i < xs.length) (hy : i < ys.length) :
    R (xs[i]'hx) (ys[i]'hy) := by
  induction h generalizing i with
  | nil => exact absurd hx (Nat.not_lt_zero _)
  | cons hr _ ih =>
    cases i with
    | zero => exact hr
    | succ k => exact ih k (by simpa using hx) (by simpa using hy)

/-- Effective full slot width of a part: `max want reserve`. -/
def slotNat (p : row.Part) : Nat := max p.want.val p.reserve.val

/-- Minimum kept width of a part (`min least slot` for `Yields`, else `slot`). -/
def minNat (p : row.Part) : Nat :=
  match p.kind with
  | .Yields => min p.least.val (slotNat p)
  | _ => slotNat p

/-- Whether a part can still shorten or drop from `cur`. -/
def canGiveWay (p : row.Part) (cur : Option Usize) : Bool :=
  match cur with
  | none => false
  | some w =>
    if (match p.kind with | .Yields => true | _ => false) && minNat p < w.val then true
    else !p.stays

/-- Total width of `ws` against `ps`, starting from `hasPrev`. -/
def measureAux : List row.Part → List (Option Usize) → Bool → Nat
  | [], _, _ => 0
  | _, [], _ => 0
  | _ :: ps, none :: ws, hasPrev => measureAux ps ws hasPrev
  | p :: ps, some w :: ws, hasPrev =>
    (if hasPrev then p.gap.val else 0) + w.val + measureAux ps ws true

def anySome (ws : List (Option Usize)) : Bool := ws.any Option.isSome

def totalWidth (ps : List row.Part) (ws : List (Option Usize)) : Nat := measureAux ps ws false

/-- Exact cell width of the staying parts alone at their minimum widths. -/
def staysMinAux : List row.Part → Bool → Nat
  | [], _ => 0
  | p :: ps, hasPrev =>
    if p.stays then (if hasPrev then p.gap.val else 0) + minNat p + staysMinAux ps true
    else staysMinAux ps hasPrev

def staysMinWidth (ps : List row.Part) : Nat := staysMinAux ps false

/-- Two parts have identical layout geometry (independent of `want` inside `reserve`). -/
def SameGeometry (p1 p2 : row.Part) : Prop :=
  slotNat p1 = slotNat p2 ∧ p1.least = p2.least ∧ p1.gap = p2.gap ∧
  p1.kind = p2.kind ∧ p1.rank = p2.rank ∧ p1.stays = p2.stays

def touchedWidth (p : row.Part) (cur : Option Usize) : Prop :=
  match cur with | none => True | some w => w.val < slotNat p

def touchedSpan (p : row.Part) (s : Option row.Span) : Prop :=
  match s with | none => True | some sp => sp.width.val < slotNat p

def gaveWaySpan (p : row.Part) (s : Option row.Span) : Prop :=
  match s with
  | none => True
  | some sp => p.stays = true ∧ (p.kind = .Yields → sp.width.val ≤ minNat p)

/-- Prefix validity of placed spans `out` up to `cursor ≤ width`. -/
def PrefixValid (width : Nat) (ps : List row.Part) (out : List (Option row.Span))
    (cursor : Nat) (hasPrev : Bool) : Prop :=
  out.length ≤ ps.length ∧
  cursor ≤ width ∧
  (hasPrev = true ↔ ∃ (k : Nat) (hk : k < out.length), out[k].isSome = true) ∧
  (∀ i (hi : i < out.length), match out[i] with
    | none => True
    | some s =>
      s.start.val + s.width.val ≤ cursor ∧
      ((∀ k (hk : k < out.length), i < k → out[k] = none) → s.start.val + s.width.val = cursor)) ∧
  (∀ i j (hi : i < out.length) (hj : j < out.length) (hjp : j < ps.length), i < j →
    match out[i], out[j] with
    | some si, some sj =>
      si.start.val + si.width.val ≤ sj.start.val ∧
      ((∀ k (hk : k < out.length), i < k → k < j → out[k] = none) →
        si.start.val + si.width.val + ps[j].gap.val = sj.start.val)
    | _, _ => True)

private theorem prefixValid_nil (width : Nat) (ps : List row.Part) :
    PrefixValid width ps [] 0 false := by
  refine ⟨Nat.zero_le _, Nat.zero_le _, ?_, fun i hi => absurd hi (Nat.not_lt_zero _),
          fun i _ hi _ _ _ => absurd hi (Nat.not_lt_zero _)⟩
  constructor
  · intro h; exact absurd h (by decide)
  · rintro ⟨k, hk, _⟩; exact absurd hk (Nat.not_lt_zero _)

private theorem prefixValid_push_none {width : Nat} {ps : List row.Part}
    {out : List (Option row.Span)} {cursor : Nat} {hasPrev : Bool}
    (hv : PrefixValid width ps out cursor hasPrev) (hlt : out.length < ps.length) :
    PrefixValid width ps (out ++ [none]) cursor hasPrev := by
  rcases hv with ⟨hlen, hcur, hhp, hbound, hapart⟩
  refine ⟨by simp; omega, hcur, ?_, ?_, ?_⟩
  · rw [hhp]; constructor
    · rintro ⟨k, hk, hks⟩; exact ⟨k, by simp; omega, by simp [List.getElem_append_left hk, hks]⟩
    · rintro ⟨k, hk, hks⟩; simp at hk
      by_cases hko : k < out.length
      · exact ⟨k, hko, by simpa [List.getElem_append_left hko] using hks⟩
      · have : k = out.length := by omega
        subst this; simp at hks
  · intro i hi; simp at hi
    by_cases hio : i < out.length
    · rw [List.getElem_append_left hio]
      have hbi := hbound i hio
      cases hget : out[i] with
      | none => trivial
      | some s =>
        rw [hget] at hbi
        refine ⟨hbi.1, fun hlast => hbi.2 fun k hk hik => ?_⟩
        have hl := hlast k (by simp; omega) hik
        rw [List.getElem_append_left hk] at hl; exact hl
    · have : i = out.length := by omega
      subst this; simp
  · intro i j hi hj hjp hij; simp at hi hj
    by_cases hjo : j < out.length
    · have hio : i < out.length := by omega
      rw [List.getElem_append_left hio, List.getElem_append_left hjo]
      have ha := hapart i j hio hjo hjp hij
      cases hgi : out[i] <;> cases hgj : out[j] <;> simp_all
      intro hmid
      refine ha.2 fun k hk hik hkj => ?_
      simpa [List.getElem_append_left hk] using hmid k (by omega) hik hkj
    · have : j = out.length := by omega
      subst this; simp

private theorem prefixValid_push_some {width : Nat} {ps : List row.Part}
    {out : List (Option row.Span)} {cursor : Nat} {hasPrev : Bool}
    (hv : PrefixValid width ps out cursor hasPrev) (hlt : out.length < ps.length)
    (s : row.Span)
    (hstart : s.start.val = cursor + (if hasPrev then (ps[out.length]'hlt).gap.val else 0))
    (hend : s.start.val + s.width.val ≤ width) :
    PrefixValid width ps (out ++ [some s]) (s.start.val + s.width.val) true := by
  rcases hv with ⟨hlen, hcur, hhp, hbound, hapart⟩
  refine ⟨by simp; omega, hend, ⟨fun _ => ⟨out.length, by simp, by simp⟩, fun _ => rfl⟩, ?_, ?_⟩
  · intro i hi; simp at hi
    by_cases hio : i < out.length
    · rw [List.getElem_append_left hio]
      have hbi := hbound i hio
      cases hget : out[i] with
      | none => trivial
      | some si =>
        rw [hget] at hbi
        refine ⟨by omega, fun hlast => ?_⟩
        have hbad := hlast out.length (by simp) hio; simp at hbad
    · have : i = out.length := by omega
      subst this; simp
  · intro i j hi hj hjp hij; simp at hi hj
    by_cases hjo : j < out.length
    · have hio : i < out.length := by omega
      rw [List.getElem_append_left hio, List.getElem_append_left hjo]
      have ha := hapart i j hio hjo hjp hij
      cases hgi : out[i] <;> cases hgj : out[j] <;> simp_all
      intro hmid
      refine ha.2 fun k hk hik hkj => ?_
      simpa [List.getElem_append_left hk] using hmid k (by omega) hik hkj
    · have hjeq : j = out.length := by omega
      subst hjeq
      have hio : i < out.length := by omega
      rw [List.getElem_append_left hio]
      simp only [List.getElem_append_right (Nat.le_refl _), Nat.sub_self, List.getElem_cons_zero]
      have hbi := hbound i hio
      cases hgi : out[i] with
      | none => trivial
      | some si =>
        rw [hgi] at hbi
        have hprev : hasPrev = true := hhp.mpr ⟨i, hio, by simp [hgi]⟩
        rw [hprev] at hstart
        refine ⟨by omega, fun hmid => ?_⟩
        have hlast : si.start.val + si.width.val = cursor := hbi.2 fun k hk hik => by
          have hm := hmid k (by simp; omega) hik hk
          rw [List.getElem_append_left hk] at hm; exact hm
        simp only [↓reduceIte] at hstart; omega

-- `measureAux` algebraic lemmas
private theorem measureAux_append (ps1 ps2 : List row.Part)
    (ws1 ws2 : List (Option Usize)) (hlen : ps1.length = ws1.length) (b : Bool) :
    measureAux (ps1 ++ ps2) (ws1 ++ ws2) b =
      measureAux ps1 ws1 b + measureAux ps2 ws2 (b || anySome ws1) := by
  induction ps1 generalizing ws1 b with
  | nil => cases ws1 <;> simp_all [measureAux, anySome]
  | cons p ps ih =>
    cases ws1 with
    | nil => simp at hlen
    | cons w ws =>
      simp only [List.length_cons, Nat.add_right_cancel_iff] at hlen
      cases w with
      | none =>
        simp only [List.cons_append, measureAux, anySome, List.any_cons, Option.isSome_none, Bool.false_or]
        exact ih ws hlen b
      | some x =>
        simp only [List.cons_append, measureAux, anySome, List.any_cons, Option.isSome_some,
          Bool.true_or, Bool.or_true]
        have := ih ws hlen true
        simp only [Bool.true_or] at this
        omega

private theorem measureAux_take_succ (ps : List row.Part) (ws : List (Option Usize))
    (hlen : ps.length = ws.length) (i : Nat) (hi : i < ps.length) :
    measureAux (ps.take (i + 1)) (ws.take (i + 1)) false =
      measureAux (ps.take i) (ws.take i) false +
      match ws[i]'(by omega) with
      | none => 0
      | some w => (if anySome (ws.take i) then ps[i].gap.val else 0) + w.val := by
  rw [List.take_succ_eq_append_getElem hi, List.take_succ_eq_append_getElem (by omega : i < ws.length)]
  rw [measureAux_append (ps.take i) [ps[i]] (ws.take i) [ws[i]'(by omega)] (by simp; omega) false]
  simp only [Bool.false_or]
  cases h : ws[i]'(by omega) <;> simp [measureAux]

private theorem measureAux_take_succ_some (ps : List row.Part) (ws : List (Option Usize))
    (hlen : ps.length = ws.length) (i : Nat) (hi : i < ps.length) (w : Usize)
    (hw : ws[i]'(by omega) = some w) :
    measureAux (ps.take (i + 1)) (ws.take (i + 1)) false =
      measureAux (ps.take i) (ws.take i) false +
        (if anySome (ws.take i) then ps[i].gap.val else 0) + w.val := by
  have h := measureAux_take_succ ps ws hlen i hi
  rw [hw] at h; dsimp only at h
  exact h.trans (Nat.add_assoc _ _ _).symm

private theorem measureAux_split (ps : List row.Part) (ws : List (Option Usize))
    (hlen : ps.length = ws.length) (i : Nat) (hi : i ≤ ps.length) :
    totalWidth ps ws =
      measureAux (ps.take i) (ws.take i) false +
      measureAux (ps.drop i) (ws.drop i) (anySome (ws.take i)) := by
  unfold totalWidth
  conv_lhs => rw [← List.take_append_drop i ps, ← List.take_append_drop i ws]
  rw [measureAux_append (ps.take i) (ps.drop i) (ws.take i) (ws.drop i) (by simp; omega) false]
  simp

-- Helper specs ---------------------------------------------------------------

theorem slot_width_spec (p : row.Part) : row.slot_width p ⦃ r => r.val = slotNat p ⦄ := by
  unfold row.slot_width slotNat
  split <;> simp only [WP.spec_ok] <;> scalar_tac

theorem min_width_spec (p : row.Part) : row.min_width p ⦃ r => r.val = minNat p ⦄ := by
  unfold row.min_width minNat
  apply WP.spec_bind (slot_width_spec p)
  intro s hs
  cases hk : p.kind
  · simp only [WP.spec_ok]; exact hs
  · simp only [WP.spec_ok]; exact hs
  · dsimp only
    split <;> simp only [WP.spec_ok]
    · rename_i hle; have : p.least.val ≤ slotNat p := by scalar_tac
      exact (Nat.min_eq_left this).symm
    · rename_i hgt; have : slotNat p ≤ p.least.val := by scalar_tac
      rw [hs]; exact (Nat.min_eq_right this).symm

theorem can_give_way_spec (p : row.Part) (cur : Option Usize) :
    row.can_give_way p cur ⦃ r => r = canGiveWay p cur ⦄ := by
  unfold row.can_give_way canGiveWay
  cases cur with
  | none => simp only [WP.spec_ok]
  | some w =>
    cases hk : p.kind
    · apply bind_ok_spec; change (if false = true then _ else _) ⦃ _ ⦄; simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, Bool.false_and]; cases p.stays <;> rfl
    · apply bind_ok_spec; change (if false = true then _ else _) ⦃ _ ⦄; simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, Bool.false_and]; cases p.stays <;> rfl
    · apply bind_ok_spec; change (if true = true then _ else _) ⦃ _ ⦄; simp only [↓reduceIte, Bool.true_and]
      have hmin : row.min_width { p with kind := .Yields } ⦃ r => r.val = minNat p ⦄ := by
        have hp : { p with kind := .Yields } = p := by cases p; simp_all
        rw [hp]; exact min_width_spec p
      apply WP.spec_bind hmin
      intro m hm
      split <;> simp only [WP.spec_ok]
      · have : minNat p < w.val := by scalar_tac
        simp [this]
      · have : ¬(minNat p < w.val) := by scalar_tac
        simp [this]

theorem measure_loop_spec (width : Usize) (parts : Slice row.Part)
    (widths : Slice (Option Usize)) (len used : Usize) (hasPrev ok1 : Bool) (i : Usize)
    (hlen : len.val = parts.val.length) (hwlen : widths.val.length = parts.val.length)
    (hi : i.val ≤ parts.val.length)
    (hused : ok1 = true → used.val = measureAux (parts.val.take i.val) (widths.val.take i.val) false)
    (hle : used.val ≤ width.val)
    (hhp : ok1 = true → hasPrev = anySome (widths.val.take i.val))
    (hfail : ok1 = false → width.val < totalWidth parts.val widths.val) :
    row.measure_loop width parts widths len used hasPrev ok1 i ⦃ r =>
      (r.2 = true → r.1.val = totalWidth parts.val widths.val ∧ r.1.val ≤ width.val) ∧
      (r.2 = false → width.val < totalWidth parts.val widths.val) ⦄ := by
  unfold row.measure_loop
  apply loop.spec_decr_nat
    (fun s : Usize × Bool × Bool × Usize =>
      (if s.2.2.1 then 1 else 0) + (parts.val.length - s.2.2.2.val))
    (fun s : Usize × Bool × Bool × Usize =>
      s.2.2.2.val ≤ parts.val.length ∧
      (s.2.2.1 = true → s.1.val = measureAux (parts.val.take s.2.2.2.val) (widths.val.take s.2.2.2.val) false) ∧
      s.1.val ≤ width.val ∧
      (s.2.2.1 = true → s.2.1 = anySome (widths.val.take s.2.2.2.val)) ∧
      (s.2.2.1 = false → width.val < totalWidth parts.val widths.val))
  · intro ⟨u, hp, okb, j⟩ ⟨hj, hu, hle, hhp, hfl⟩
    dsimp only at hj hu hle hhp hfl
    unfold row.measure_loop.body; dsimp only
    cases okb
    · simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
      exact ⟨fun h => absurd h (by decide), fun _ => hfl rfl⟩
    · simp only [↓reduceIte]
      have hu' := hu rfl; have hhp' := hhp rfl
      split
      · rename_i hlt
        have hjlt : j.val < parts.val.length := by scalar_tac
        have hstep_sum := measureAux_take_succ parts.val widths.val hwlen.symm j.val hjlt
        have hsplit := measureAux_split parts.val widths.val hwlen.symm (j.val + 1) (by omega)
        step as ⟨ cur, hcur ⟩
        have hcur_eq : cur = widths.val[j.val]'(by omega) := by simp [hcur]
        cases hcur_val : cur with
        | none =>
          apply bind_ok_spec
          step as ⟨ j1, hj1 ⟩
          have hj1v : j1.val = j.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, hle, ?_, fun h => absurd h (by decide), by simp; omega⟩
          · intro _; rw [hj1v, hstep_sum, ← hcur_eq, hcur_val]; simp [hu']
          · intro _
            rw [hj1v, List.take_succ_eq_append_getElem (by omega : j.val < widths.val.length)]
            simp [anySome, ← hcur_eq, hcur_val, hhp']
        | some w =>
          have hinner :
              (do
                let g ← if hp then do let p ← Slice.index_usize parts j; ok p.gap else ok 0#usize
                let i1 ← width - u
                if g > i1 then ok (u, hp, false)
                else
                  let used2 ← u + g
                  let i2 ← width - used2
                  if w > i2 then ok (used2, hp, false)
                  else
                    let used3 ← used2 + w
                    ok (used3, true, true))
              ⦃ res =>
                res.1.val ≤ width.val ∧
                (res.2.2 = true →
                  res.1.val = measureAux (parts.val.take (j.val + 1)) (widths.val.take (j.val + 1)) false ∧
                  res.2.1 = anySome (widths.val.take (j.val + 1))) ∧
                (res.2.2 = false → width.val < totalWidth parts.val widths.val) ⦄ := by
            have hgap :
                (if hp then do let p ← Slice.index_usize parts j; ok p.gap else ok 0#usize)
                ⦃ g => g.val = if hp then (parts.val[j.val]'hjlt).gap.val else 0 ⦄ := by
              cases hp
              · simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]; scalar_tac
              · simp only [↓reduceIte]; step as ⟨ p, hp_eq ⟩; exact congrArg (fun x : row.Part => x.gap.val) hp_eq
            apply WP.spec_bind hgap
            intro g hg
            have hstep_g : measureAux (parts.val.take (j.val + 1)) (widths.val.take (j.val + 1)) false =
                measureAux (parts.val.take j.val) (widths.val.take j.val) false + g.val + w.val := by
              have h := measureAux_take_succ_some parts.val widths.val hwlen.symm j.val hjlt w (hcur_eq.symm.trans hcur_val)
              rw [← hhp', ← hg] at h; exact h
            step as ⟨ rem1, hrem1 ⟩
            split
            · rename_i hgt1
              simp only [WP.spec_ok]
              refine ⟨hle, fun h => absurd h (by decide), fun _ => ?_⟩
              have : rem1.val < g.val := by scalar_tac
              have : rem1.val = width.val - u.val := by scalar_tac
              omega
            · rename_i hle1
              step as ⟨ u2, hu2 ⟩
              step as ⟨ rem2, hrem2 ⟩
              split
              · rename_i hgt2
                simp only [WP.spec_ok]
                refine ⟨by scalar_tac, fun h => absurd h (by decide), fun _ => ?_⟩
                have : rem2.val < w.val := by scalar_tac
                have : rem2.val = width.val - u2.val := by scalar_tac
                have : u2.val = u.val + g.val := by scalar_tac
                omega
              · rename_i hle2
                step as ⟨ u3, hu3 ⟩
                have hu3v : u3.val = u.val + g.val + w.val := by scalar_tac
                refine ⟨by scalar_tac, fun _ => ⟨?_, ?_⟩, fun h => absurd h (by decide)⟩
                · omega
                · rw [List.take_succ_eq_append_getElem (by omega : j.val < widths.val.length)]
                  simp [anySome, ← hcur_eq, hcur_val]
          apply WP.spec_bind hinner
          intro ⟨u1, hp1, ok2⟩ ⟨hu1_le, hu1_t, hu1_f⟩
          change (do let i1 ← j + 1#usize; ok (ControlFlow.cont (u1, hp1, ok2, i1))) ⦃ _ ⦄
          step as ⟨ j1, hj1 ⟩
          have hj1v : j1.val = j.val + 1 := by scalar_tac
          refine ⟨by omega, fun h => by rw [hj1v]; exact (hu1_t h).1, hu1_le,
                  fun h => by rw [hj1v]; exact (hu1_t h).2, hu1_f, ?_⟩
          cases ok2 <;> simp <;> omega
      · rename_i hge
        have heq : j.val = parts.val.length := by scalar_tac
        simp only [WP.spec_ok]
        rw [heq, List.take_length, List.take_of_length_le (by omega : widths.val.length ≤ parts.val.length)] at hu'
        exact ⟨fun _ => ⟨hu', hle⟩, fun h => absurd h (by decide)⟩
  · exact ⟨hi, hused, hle, hhp, hfail⟩

theorem measure_spec (width : Usize) (parts : Slice row.Part) (widths : Slice (Option Usize)) :
    row.measure width parts widths ⦃ r =>
      match r with
      | none => widths.val.length ≠ parts.val.length ∨ width.val < totalWidth parts.val widths.val
      | some u => widths.val.length = parts.val.length ∧ u.val = totalWidth parts.val widths.val ∧ u.val ≤ width.val ⦄ := by
  unfold row.measure; dsimp only
  split
  · rename_i hne; simp only [WP.spec_ok]; left; scalar_tac
  · rename_i heq
    have hwlen : widths.val.length = parts.val.length := by scalar_tac
    apply WP.spec_bind (measure_loop_spec width parts widths (Slice.len parts) 0#usize false true 0#usize
      (by simp) hwlen (by scalar_tac) (fun _ => by simp [measureAux]) (by scalar_tac)
      (fun _ => by simp [anySome]) (fun h => absurd h (by decide)))
    intro ⟨u, okb⟩ ⟨ht, hf⟩
    change (if okb = true then ok (some u) else ok none) ⦃ _ ⦄
    cases okb
    · simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]; right; exact hf rfl
    · simp only [↓reduceIte, WP.spec_ok]; exact ⟨hwlen, ht rfl⟩

theorem initial_widths_spec (parts : Slice row.Part) :
    row.initial_widths parts ⦃ r =>
      r.val.length = parts.val.length ∧
      ∀ i (hp : i < parts.val.length) (hr : i < r.val.length),
        ∃ w, r.val[i]'hr = some w ∧ w.val = slotNat (parts.val[i]'hp) ⦄ := by
  unfold row.initial_widths row.initial_widths_loop
  apply loop.spec_decr_nat
    (fun s : alloc.vec.Vec (Option Usize) × Usize => parts.val.length - s.2.val)
    (fun s : alloc.vec.Vec (Option Usize) × Usize =>
      s.2.val ≤ parts.val.length ∧ s.1.val.length = s.2.val ∧
      ∀ i (hp : i < parts.val.length) (hr : i < s.1.val.length),
        ∃ w, s.1.val[i]'hr = some w ∧ w.val = slotNat (parts.val[i]'hp))
  · intro ⟨out, j⟩ ⟨hj, hlen, hall⟩
    dsimp only at hj hlen hall
    unfold row.initial_widths_loop.body; dsimp only
    split
    · rename_i hlt
      have hjlt : j.val < parts.val.length := by scalar_tac
      step as ⟨ p, hp ⟩
      apply WP.spec_bind (slot_width_spec p)
      intro sw hsw
      have hmax : out.val.length < Usize.max := by scalar_tac
      apply WP.spec_bind (alloc.vec.Vec.push_spec out (some sw) hmax)
      intro out1 hout1
      step as ⟨ j1, hj1 ⟩
      have hj1v : j1.val = j.val + 1 := by scalar_tac
      refine ⟨by omega, by simp [hout1, hlen, hj1v], ?_, by omega⟩
      intro i hp_i hr_i
      by_cases hij : i < out.val.length
      · obtain ⟨w, hw, hwv⟩ := hall i hp_i hij
        refine ⟨w, ?_, hwv⟩
        simp [hout1, List.getElem_append_left hij, hw]
      · have hieq : i = out.val.length := by simp [hout1] at hr_i; omega
        subst hieq
        refine ⟨sw, ?_, by simp [hsw, hp, hlen]⟩
        simp [hout1]
    · rename_i hge
      have heq : j.val = parts.val.length := by scalar_tac
      simp only [WP.spec_ok]; exact ⟨by omega, hall⟩
  · refine ⟨by scalar_tac, by simp, fun i _ hr => absurd hr (by simp)⟩

theorem set_at_spec (widths : Slice (Option Usize)) (idx : Usize) (val : Option Usize) :
    row.set_at widths idx val ⦃ r =>
      r.val.length = widths.val.length ∧
      ∀ i (hw : i < widths.val.length) (hr : i < r.val.length),
        r.val[i]'hr = if i = idx.val then val else widths.val[i]'hw ⦄ := by
  unfold row.set_at row.set_at_loop
  apply loop.spec_decr_nat
    (fun s : alloc.vec.Vec (Option Usize) × Usize => widths.val.length - s.2.val)
    (fun s : alloc.vec.Vec (Option Usize) × Usize =>
      s.2.val ≤ widths.val.length ∧ s.1.val.length = s.2.val ∧
      ∀ i (hw : i < widths.val.length) (hr : i < s.1.val.length),
        s.1.val[i]'hr = if i = idx.val then val else widths.val[i]'hw)
  · intro ⟨out, j⟩ ⟨hj, hlen, hall⟩
    dsimp only at hj hlen hall
    unfold row.set_at_loop.body; dsimp only
    split
    · rename_i hlt
      have hjlt : j.val < widths.val.length := by scalar_tac
      have hmax : out.val.length < Usize.max := by scalar_tac
      have hpush :
          (if j = idx then alloc.vec.Vec.push out val
           else do let o ← Slice.index_usize widths j; alloc.vec.Vec.push out o)
          ⦃ out1 => out1.val = out.val ++ [if j.val = idx.val then val else widths.val[j.val]'hjlt] ⦄ := by
        split
        · rename_i heq
          have heqv : j.val = idx.val := by scalar_tac
          apply WP.spec_mono (alloc.vec.Vec.push_spec out val hmax)
          intro out1 hout1; simp only [heqv, ↓reduceIte]; exact hout1
        · rename_i hne
          have hnev : j.val ≠ idx.val := by intro h; exact hne (usize_eq h)
          step as ⟨ o, ho ⟩
          apply WP.spec_mono (alloc.vec.Vec.push_spec out o hmax)
          intro out1 hout1; simp only [hnev, ↓reduceIte, ← ho]; exact hout1
      apply WP.spec_bind hpush
      intro out1 hout1
      step as ⟨ j1, hj1 ⟩
      have hj1v : j1.val = j.val + 1 := by scalar_tac
      refine ⟨by omega, by simp [hout1, hlen, hj1v], ?_, by omega⟩
      intro i hw_i hr_i
      by_cases hij : i < out.val.length
      · simp [hout1, List.getElem_append_left hij, hall i hw_i hij]
      · have hieq : i = out.val.length := by simp [hout1] at hr_i; omega
        subst hieq; simp [hout1, hlen]
    · rename_i hge
      have heq : j.val = widths.val.length := by scalar_tac
      simp only [WP.spec_ok]; exact ⟨by omega, hall⟩
  · refine ⟨by scalar_tac, by simp, fun i _ hr => absurd hr (by simp)⟩

theorem pick_victim_spec (parts : Slice row.Part) (widths : Slice (Option Usize))
    (hwlen : widths.val.length = parts.val.length) :
    row.pick_victim parts widths ⦃ r =>
      match r with
      | none => ∀ i (hi : i < parts.val.length), canGiveWay parts.val[i] (widths.val[i]'(by omega)) = false
      | some v =>
        ∃ hv : v.val < parts.val.length,
          canGiveWay parts.val[v.val] (widths.val[v.val]'(by omega)) = true ∧
          ∀ i (hi : i < parts.val.length),
            canGiveWay parts.val[i] (widths.val[i]'(by omega)) = true →
            parts.val[v.val].rank.val ≤ parts.val[i].rank.val ⦄ := by
  unfold row.pick_victim; dsimp only
  have hlen_eq : ¬(Slice.len widths != Slice.len parts) := by
    simp only [bne_iff_ne, ne_eq, not_not]; exact usize_eq hwlen
  simp only [hlen_eq]
  unfold row.pick_victim_loop
  apply loop.spec_decr_nat
    (fun s : Option Usize × U8 × Usize => parts.val.length - s.2.2.val)
    (fun s : Option Usize × U8 × Usize =>
      s.2.2.val ≤ parts.val.length ∧
      match s.1 with
      | none => ∀ i (hi : i < s.2.2.val) (hp : i < parts.val.length),
          canGiveWay (parts.val[i]'hp) (widths.val[i]'(by omega)) = false
      | some v =>
        ∃ (hv : v.val < s.2.2.val) (hvp : v.val < parts.val.length),
          s.2.1 = (parts.val[v.val]'hvp).rank ∧
          canGiveWay (parts.val[v.val]'hvp) (widths.val[v.val]'(by omega)) = true ∧
          ∀ i (hi : i < s.2.2.val) (hp : i < parts.val.length),
            canGiveWay (parts.val[i]'hp) (widths.val[i]'(by omega)) = true →
            (parts.val[v.val]'hvp).rank.val ≤ (parts.val[i]'hp).rank.val)
  · intro ⟨best, br, j⟩ ⟨hj, hinv⟩
    dsimp only at hj hinv
    unfold row.pick_victim_loop.body; dsimp only
    split
    · rename_i hlt
      have hjlt : j.val < parts.val.length := by scalar_tac
      step as ⟨ p, hp ⟩
      step as ⟨ o, ho ⟩
      apply WP.spec_bind (can_give_way_spec p o)
      intro b hb
      have hupd :
          (if b then do
              let take ← match best with | none => ok true | some _ => ok (p.rank <= br)
              if take then ok (some j, p.rank) else ok (best, br)
            else ok (best, br))
          ⦃ res =>
            match res.1 with
            | none => ∀ i (hi : i < j.val + 1) (hp : i < parts.val.length),
                canGiveWay (parts.val[i]'hp) (widths.val[i]'(by omega)) = false
            | some v =>
              ∃ (hv : v.val < j.val + 1) (hvp : v.val < parts.val.length),
                res.2 = (parts.val[v.val]'hvp).rank ∧
                canGiveWay (parts.val[v.val]'hvp) (widths.val[v.val]'(by omega)) = true ∧
                ∀ i (hi : i < j.val + 1) (hp : i < parts.val.length),
                  canGiveWay (parts.val[i]'hp) (widths.val[i]'(by omega)) = true →
                  (parts.val[v.val]'hvp).rank.val ≤ (parts.val[i]'hp).rank.val ⦄ := by
        cases hb_val : b
        · simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
          have hcgf : canGiveWay (parts.val[j.val]'hjlt) (widths.val[j.val]'(by omega)) = false := by
            simp [← hp, ← ho, ← hb, hb_val]
          cases best with
          | none =>
            intro i hi hpi
            by_cases hij : i < j.val
            · exact hinv i hij hpi
            · have hieq : i = j.val := by omega
              subst hieq; exact hcgf
          | some v =>
            rcases hinv with ⟨hv, hvp, hbr, hcgv, hmin⟩
            refine ⟨by omega, hvp, hbr, hcgv, fun i hi hpi hcgi => ?_⟩
            by_cases hij : i < j.val
            · exact hmin i hij hpi hcgi
            · have hieq : i = j.val := by omega
              subst hieq; rw [hcgf] at hcgi; exact absurd hcgi (by decide)
        · simp only [↓reduceIte]
          have hcgt : canGiveWay (parts.val[j.val]'hjlt) (widths.val[j.val]'(by omega)) = true := by
            simp [← hp, ← ho, ← hb, hb_val]
          cases best with
          | none =>
            apply bind_ok_spec; simp only [↓reduceIte, WP.spec_ok]
            refine ⟨by omega, hjlt, by simp [hp], hcgt, fun i hi hpi hcgi => ?_⟩
            by_cases hij : i < j.val
            · have := hinv i hij hpi; rw [this] at hcgi; exact absurd hcgi (by decide)
            · have hieq : i = j.val := by omega
              subst hieq; exact Nat.le_refl _
          | some v =>
            rcases hinv with ⟨hv, hvp, hbr, hcgv, hmin⟩
            apply bind_ok_spec
            split
            · rename_i hle
              simp only [WP.spec_ok]
              have hle_val : (parts.val[j.val]'hjlt).rank.val ≤ (parts.val[v.val]'hvp).rank.val := by
                have : p.rank.val ≤ br.val := by scalar_tac
                simpa [hp, hbr] using this
              refine ⟨by omega, hjlt, by simp [hp], hcgt, fun i hi hpi hcgi => ?_⟩
              by_cases hij : i < j.val
              · exact Nat.le_trans hle_val (hmin i hij hpi hcgi)
              · have hieq : i = j.val := by omega
                subst hieq; exact Nat.le_refl _
            · rename_i hgt
              simp only [WP.spec_ok]
              refine ⟨by omega, hvp, hbr, hcgv, fun i hi hpi hcgi => ?_⟩
              by_cases hij : i < j.val
              · exact hmin i hij hpi hcgi
              · have hieq : i = j.val := by omega
                subst hieq
                have : br.val < p.rank.val := by scalar_tac
                have : (parts.val[v.val]'hvp).rank.val < (parts.val[j.val]'hjlt).rank.val := by
                  simpa [hp, hbr] using this
                omega
      apply WP.spec_bind hupd
      intro ⟨b1, br1⟩ hres
      step as ⟨ j1, hj1 ⟩
      have hj1v : j1.val = j.val + 1 := by scalar_tac
      refine ⟨by omega, ?_, by omega⟩
      simpa [hj1v] using hres
    · rename_i hge
      have heq : j.val = parts.val.length := by scalar_tac
      simp only [WP.spec_ok]
      cases best with
      | none => intro i hi; exact hinv i (by omega) hi
      | some v =>
        rcases hinv with ⟨hv, hvp, _, hcgv, hmin⟩
        exact ⟨hvp, hcgv, fun i hi => hmin i (by omega) hi⟩
  · exact ⟨by scalar_tac, fun i hi _ => absurd hi (by scalar_tac)⟩

/-- Remaining give-way steps for one part. -/
def partScore (p : row.Part) (cur : Option Usize) : Nat :=
  match cur with
  | none => 0
  | some w =>
    (if (match p.kind with | .Yields => true | _ => false) && minNat p < w.val then 1 else 0) +
    (if p.stays then 0 else 1)

def totalScore : List row.Part → List (Option Usize) → Nat
  | [], _ => 0
  | _, [] => 0
  | p :: ps, w :: ws => partScore p w + totalScore ps ws

private theorem totalScore_set_lt (ps : List row.Part) (ws1 ws2 : List (Option Usize))
    (hlen1 : ws1.length = ps.length) (hlen2 : ws2.length = ps.length)
    (v : Nat) (hv : v < ps.length)
    (hother : ∀ i (hi : i < ps.length), i ≠ v → ws2[i]'(by omega) = ws1[i]'(by omega))
    (hlt : partScore ps[v] (ws2[v]'(by omega)) < partScore ps[v] (ws1[v]'(by omega))) :
    totalScore ps ws2 < totalScore ps ws1 := by
  induction ps generalizing ws1 ws2 v with
  | nil => exact absurd hv (Nat.not_lt_zero _)
  | cons p ps ih =>
    cases ws1 with
    | nil => simp at hlen1
    | cons w1 ws1 =>
      cases ws2 with
      | nil => simp at hlen2
      | cons w2 ws2 =>
        simp only [List.length_cons, Nat.add_right_cancel_iff] at hlen1 hlen2
        cases v with
        | zero =>
          simp only [totalScore]
          have htail : ws2 = ws1 := List.ext_getElem (by omega) fun i _ _ =>
            hother (i + 1) (by simp; omega) (by omega)
          rw [htail]; simp only [List.getElem_cons_zero] at hlt; omega
        | succ v' =>
          simp only [totalScore]
          have h0 : w2 = w1 := hother 0 (by simp) (by omega)
          rw [h0]
          have hrec := ih ws1 ws2 hlen1 hlen2 v' (by simp at hv; omega)
            (fun i hi hne => hother (i + 1) (by simp; omega) (by omega)) (by simpa using hlt)
          omega

/-- Loop invariant for `row.place_loop`. -/
def PlaceInv (ps : List row.Part) (ws : List (Option Usize)) : Prop :=
  ws.length = ps.length ∧
  (∀ i (hp : i < ps.length) (hw : i < ws.length),
    (ps[i].stays = true → ws[i].isSome = true) ∧
    match ws[i] with
    | none => True
    | some w => w.val ≤ slotNat ps[i] ∧ (ps[i].stays = true → minNat ps[i] ≤ w.val)) ∧
  (∀ i j (hpi : i < ps.length) (hwi : i < ws.length) (hpj : j < ps.length) (hwj : j < ws.length),
    touchedWidth ps[j] ws[j] → ps[i].rank.val < ps[j].rank.val → canGiveWay ps[i] ws[i] = false)

private theorem totalWidth_eq_staysMin_aux (ps : List row.Part) (ws : List (Option Usize))
    (hlen : ws.length = ps.length)
    (hstay : ∀ i (hp : i < ps.length) (hw : i < ws.length),
      (ps[i].stays = true → ws[i].isSome = true) ∧
      match ws[i] with
      | none => True
      | some w => w.val ≤ slotNat ps[i] ∧ (ps[i].stays = true → minNat ps[i] ≤ w.val))
    (hnone : ∀ i (hi : i < ps.length), canGiveWay ps[i] (ws[i]'(by omega)) = false) :
    ∀ b, measureAux ps ws b = staysMinAux ps b := by
  induction ps generalizing ws with
  | nil => cases ws <;> intro b <;> rfl
  | cons p ps ih =>
    cases ws with
    | nil => simp at hlen
    | cons w ws =>
      simp only [List.length_cons, Nat.add_right_cancel_iff] at hlen
      intro b
      have h0 := hstay 0 (by simp) (by simp)
      have hc0 := hnone 0 (by simp)
      simp only [List.getElem_cons_zero] at h0 hc0
      have hrec := ih ws hlen
        (fun i hp hw => hstay (i + 1) (by simp; omega) (by simp; omega))
        (fun i hi => hnone (i + 1) (by simp; omega))
      cases hps : p.stays with
      | false =>
        cases w with
        | none => simp [measureAux, staysMinAux, hps, hrec b]
        | some x =>
          unfold canGiveWay at hc0
          cases hk : p.kind with
          | Fixed => simp [hk, hps] at hc0
          | Grows => simp [hk, hps] at hc0
          | Yields =>
            by_cases hlt : minNat p < x.val <;> simp [hk, hps, hlt] at hc0
      | true =>
        cases w with
        | none => have := h0.1 hps; simp at this
        | some x =>
          have hx_ge := h0.2.2 hps
          have hx_le : x.val ≤ minNat p := by
            cases hk : p.kind with
            | Yields =>
              unfold canGiveWay at hc0
              by_cases hlt : minNat p < x.val
              · simp [hk, hlt] at hc0
              · omega
            | Fixed => simpa [minNat, hk] using h0.2.1
            | Grows => simpa [minNat, hk] using h0.2.1
          have hxeq : x.val = minNat p := by omega
          simp [measureAux, staysMinAux, hps, hxeq, hrec true]

private theorem totalWidth_eq_staysMin (ps : List row.Part) (ws : List (Option Usize))
    (hinv : PlaceInv ps ws)
    (hnone : ∀ i (hi : i < ps.length), canGiveWay ps[i] (ws[i]'(by have := hinv.1; omega)) = false) :
    ∀ b, measureAux ps ws b = staysMinAux ps b :=
  totalWidth_eq_staysMin_aux ps ws hinv.1 hinv.2.1 hnone

private theorem measureAux_set_le (ps : List row.Part) (ws1 ws2 : List (Option Usize))
    (hlen1 : ws1.length = ps.length) (hlen2 : ws2.length = ps.length)
    (v : Nat) (hv : v < ps.length) (w1 w2 : Usize)
    (hw1 : ws1[v]'(by omega) = some w1) (hw2 : ws2[v]'(by omega) = some w2)
    (hother : ∀ i (hi : i < ps.length), i ≠ v → ws2[i]'(by omega) = ws1[i]'(by omega)) :
    ∀ b, measureAux ps ws2 b + w1.val = measureAux ps ws1 b + w2.val := by
  induction ps generalizing ws1 ws2 v with
  | nil => exact absurd hv (Nat.not_lt_zero _)
  | cons p ps ih =>
    cases ws1 with
    | nil => simp at hlen1
    | cons a1 ws1 =>
      cases ws2 with
      | nil => simp at hlen2
      | cons a2 ws2 =>
        simp only [List.length_cons, Nat.add_right_cancel_iff] at hlen1 hlen2
        intro b
        cases v with
        | zero =>
          simp only [List.getElem_cons_zero] at hw1 hw2
          subst hw1; subst hw2
          have htail : ws2 = ws1 := List.ext_getElem (by omega) fun i _ _ =>
            hother (i + 1) (by simp; omega) (by omega)
          rw [htail]; simp [measureAux]; omega
        | succ v' =>
          have h0 : a2 = a1 := hother 0 (by simp) (by omega)
          rw [h0]
          have hrec := ih ws1 ws2 hlen1 hlen2 v' (by simp at hv; omega)
            (by simpa using hw1) (by simpa using hw2)
            (fun i hi hne => hother (i + 1) (by simp; omega) (by omega))
          cases a1 with
          | none => simp [measureAux]; exact hrec b
          | some x => simp [measureAux]; have := hrec true; omega

private theorem placeInv_update_shrink {ps : List row.Part} {ws ws' : List (Option Usize)}
    (hinv : PlaceInv ps ws) (hlen' : ws'.length = ps.length)
    (v : Nat) (hv : v < ps.length) (w newW : Usize)
    (hw : ws[v]'(by have := hinv.1; omega) = some w)
    (hnew : ws'[v]'(by omega) = some newW)
    (hmin_rank : ∀ i (hi : i < ps.length), canGiveWay ps[i] (ws[i]'(by have := hinv.1; omega)) = true → ps[v].rank.val ≤ ps[i].rank.val)
    (hother : ∀ i (hi : i < ps.length), i ≠ v → ws'[i]'(by omega) = ws[i]'(by have := hinv.1; omega))
    (hbounds : minNat ps[v] ≤ newW.val ∧ newW.val ≤ w.val) :
    PlaceInv ps ws' := by
  rcases hinv with ⟨hlen, hstay, hord⟩
  refine ⟨hlen', ?_, ?_⟩
  · intro i hpi hwi
    by_cases hiv : i = v
    · subst hiv
      have h0 := hstay i hpi (by omega)
      rw [hw] at h0; rw [hnew]
      exact ⟨fun _ => rfl, by omega, fun _ => hbounds.1⟩
    · rw [hother i hpi hiv]; exact hstay i hpi (by omega)
  · intro i j hpi hwi hpj hwj htouch hrank
    have hcg_i_false : canGiveWay ps[i] (ws[i]'(by omega)) = false → canGiveWay ps[i] ws'[i] = false := by
      intro h_old
      by_cases hiv : i = v
      · subst hiv
        rw [hw] at h_old; rw [hnew]
        unfold canGiveWay at h_old ⊢
        cases hk : ps[i].kind with
        | Fixed => simp only [hk, Bool.false_and, Bool.false_eq_true, ↓reduceIte] at h_old ⊢; exact h_old
        | Grows => simp only [hk, Bool.false_and, Bool.false_eq_true, ↓reduceIte] at h_old ⊢; exact h_old
        | Yields =>
          simp only [hk, Bool.true_and] at h_old ⊢
          by_cases hlt : minNat ps[i] < w.val
          · simp [hlt] at h_old
          · have hlt2 : ¬(minNat ps[i] < newW.val) := by omega
            simp [hlt, hlt2] at h_old ⊢; exact h_old
      · rw [hother i hpi hiv]; exact h_old
    by_cases hjv : j = v
    · subst hjv
      apply hcg_i_false
      cases hc : canGiveWay ps[i] (ws[i]'(by omega))
      · rfl
      · have := hmin_rank i hpi hc; omega
    · rw [hother j hpj hjv] at htouch
      exact hcg_i_false (hord i j hpi (by omega) hpj (by omega) htouch hrank)

private theorem placeInv_update_drop {ps : List row.Part} {ws ws' : List (Option Usize)}
    (hinv : PlaceInv ps ws) (hlen' : ws'.length = ps.length)
    (v : Nat) (hv : v < ps.length) (hnot_stay : ps[v].stays = false)
    (hnew : ws'[v]'(by omega) = none)
    (hmin_rank : ∀ i (hi : i < ps.length), canGiveWay ps[i] (ws[i]'(by have := hinv.1; omega)) = true → ps[v].rank.val ≤ ps[i].rank.val)
    (hother : ∀ i (hi : i < ps.length), i ≠ v → ws'[i]'(by omega) = ws[i]'(by have := hinv.1; omega)) :
    PlaceInv ps ws' := by
  rcases hinv with ⟨hlen, hstay, hord⟩
  refine ⟨hlen', ?_, ?_⟩
  · intro i hpi hwi
    by_cases hiv : i = v
    · subst hiv; rw [hnew]
      exact ⟨fun hs => by rw [hnot_stay] at hs; exact absurd hs (by decide), trivial⟩
    · rw [hother i hpi hiv]; exact hstay i hpi (by omega)
  · intro i j hpi hwi hpj hwj htouch hrank
    have hcg_i_false : canGiveWay ps[i] (ws[i]'(by omega)) = false → canGiveWay ps[i] ws'[i] = false := by
      intro h_old
      by_cases hiv : i = v
      · subst hiv; rw [hnew]; rfl
      · rw [hother i hpi hiv]; exact h_old
    by_cases hjv : j = v
    · subst hjv
      apply hcg_i_false
      cases hc : canGiveWay ps[i] (ws[i]'(by omega))
      · rfl
      · have := hmin_rank i hpi hc; omega
    · rw [hother j hpj hjv] at htouch
      exact hcg_i_false (hord i j hpi (by omega) hpj (by omega) htouch hrank)

private theorem step_drop_ok {ps : List row.Part} {widths : Slice (Option Usize)} {victim : Usize}
    (hinv : PlaceInv ps widths.val) (hv : victim.val < ps.length)
    (hns : ps[victim.val].stays = false) (w : Usize)
    (hw : widths.val[victim.val]'(by have := hinv.1; omega) = some w)
    (hmin_rank : ∀ i (hi : i < ps.length),
      canGiveWay ps[i] (widths.val[i]'(by have := hinv.1; omega)) = true → ps[victim.val].rank.val ≤ ps[i].rank.val)
    {width : Usize} :
    row.set_at widths victim none ⦃ r =>
      PlaceInv ps r.val ∧
      (totalScore ps r.val < totalScore ps widths.val ∨
       (totalScore ps r.val ≤ totalScore ps widths.val ∧ totalWidth ps r.val ≤ width.val)) ⦄ := by
  have hwlen := hinv.1
  apply WP.spec_mono (set_at_spec widths victim none)
  intro r ⟨hrlen, hrget⟩
  have hrv : r.val[victim.val]'(by omega) = none := by
    simpa using hrget victim.val (by omega) (by omega)
  have hinv' := placeInv_update_drop (ws := widths.val) (ws' := r.val) hinv (by omega) victim.val hv hns
    hrv hmin_rank (fun i hi hne => by simpa [hne] using hrget i (by omega) (by omega))
  refine ⟨hinv', Or.inl ?_⟩
  refine totalScore_set_lt ps widths.val r.val hwlen (by omega) victim.val hv
    (fun i hi hne => by simpa [hne] using hrget i (by omega) (by omega)) ?_
  rw [hw, hrv]
  simp [partScore, hns]

theorem step_victim_spec (width : Usize) (parts : Slice row.Part)
    (widths : Slice (Option Usize)) (victim : Usize)
    (hinv : PlaceInv parts.val widths.val) (hv : victim.val < parts.val.length)
    (hcg : canGiveWay parts.val[victim.val] (widths.val[victim.val]'(by have := hinv.1; omega)) = true)
    (hmin_rank : ∀ i (hi : i < parts.val.length),
      canGiveWay parts.val[i] (widths.val[i]'(by have := hinv.1; omega)) = true →
      parts.val[victim.val].rank.val ≤ parts.val[i].rank.val) :
    row.step_victim width parts widths victim ⦃ r =>
      PlaceInv parts.val r.val ∧
      (totalScore parts.val r.val < totalScore parts.val widths.val ∨
       (totalScore parts.val r.val ≤ totalScore parts.val widths.val ∧
        totalWidth parts.val r.val ≤ width.val)) ⦄ := by
  have hwlen : widths.val.length = parts.val.length := hinv.1
  unfold row.step_victim; dsimp only
  have hlt1 : ¬(victim >= Slice.len parts) := by scalar_tac
  have hne1 : (Slice.len widths != Slice.len parts) = false := by
    simp only [bne_eq_false_iff_eq]; exact usize_eq hwlen
  simp only [hlt1, hne1, Bool.false_eq_true, ↓reduceIte]
  step as ⟨ part, hpart ⟩
  step as ⟨ cur, hcur ⟩
  have hcur_eq : cur = widths.val[victim.val]'(by omega) := by simp [hcur]
  cases hcur_val : cur with
  | none => rw [← hcur_eq, hcur_val] at hcg; simp [canGiveWay] at hcg
  | some w =>
    apply WP.spec_bind (min_width_spec part)
    intro min_w hmin_w
    have hmin_eq : min_w.val = minNat parts.val[victim.val] := by simp [hmin_w, hpart]
    cases hk : part.kind with
    | Yields =>
      apply bind_ok_spec; simp only [↓reduceIte]
      split
      · rename_i hgt
        apply WP.spec_bind (set_at_spec widths victim (some min_w))
        intro shrunk ⟨hslen, hsget⟩
        apply WP.spec_bind (measure_spec width parts (alloc.vec.Vec.deref shrunk))
        intro m hm
        cases m with
        | none =>
          simp only [WP.spec_ok]
          have hsv : shrunk.val[victim.val]'(by omega) = some min_w := by
            simpa using hsget victim.val (by omega) (by omega)
          have hinv' := placeInv_update_shrink (ws := widths.val) (ws' := shrunk.val) hinv (by omega) victim.val hv w min_w
            (by rw [← hcur_eq, hcur_val]) hsv
            hmin_rank (fun i hi hne => by simpa [hne] using hsget i (by omega) (by omega))
            ⟨by omega, by scalar_tac⟩
          refine ⟨hinv', Or.inl ?_⟩
          refine totalScore_set_lt parts.val widths.val shrunk.val hwlen (by omega) victim.val hv
            (fun i hi hne => by simpa [hne] using hsget i (by omega) (by omega)) ?_
          rw [← hcur_eq, hcur_val, hsv]
          have hpk : parts.val[victim.val].kind = .Yields := by simpa [hpart] using hk
          have hgtv : minNat parts.val[victim.val] < w.val := by scalar_tac
          simp [partScore, hpk, hmin_eq, hgtv]
        | some used_at_min =>
          rcases hm with ⟨_, hused_eq, hused_le⟩
          step as ⟨ slack, hslack ⟩
          step as ⟨ diff, hdiff ⟩
          have hadd : (if slack < diff then ok slack else ok 0#usize)
              ⦃ a => a.val ≤ slack.val ∧ a.val < diff.val ⦄ := by
            split <;> simp only [WP.spec_ok] <;> scalar_tac
          apply WP.spec_bind hadd
          intro add ⟨ha_le, ha_lt⟩
          step as ⟨ nw, hnw ⟩
          apply WP.spec_mono (set_at_spec widths victim (some nw))
          intro r ⟨hrlen, hrget⟩
          have hrv : r.val[victim.val]'(by omega) = some nw := by
            simpa using hrget victim.val (by omega) (by omega)
          have hinv' := placeInv_update_shrink (ws := widths.val) (ws' := r.val) hinv (by omega) victim.val hv w nw
            (by rw [← hcur_eq, hcur_val]) hrv
            hmin_rank (fun i hi hne => by simpa [hne] using hrget i (by omega) (by omega))
            ⟨by scalar_tac, by scalar_tac⟩
          refine ⟨hinv', Or.inr ⟨?_, ?_⟩⟩
          · by_cases hlt_s : partScore parts.val[victim.val] (r.val[victim.val]'(by omega)) <
                partScore parts.val[victim.val] (widths.val[victim.val]'(by omega))
            · exact Nat.le_of_lt (totalScore_set_lt parts.val widths.val r.val hwlen (by omega)
                victim.val hv (fun i hi hne => by simpa [hne] using hrget i (by omega) (by omega)) hlt_s)
            · have heq_ps : partScore parts.val[victim.val] (r.val[victim.val]'(by omega)) =
                  partScore parts.val[victim.val] (widths.val[victim.val]'(by omega)) := by
                have hpk : parts.val[victim.val].kind = .Yields := by simpa [hpart] using hk
                have hgtv : minNat parts.val[victim.val] < w.val := by scalar_tac
                rw [← hcur_eq, hcur_val, hrv] at hlt_s ⊢
                simp [partScore, hpk, hgtv] at hlt_s ⊢; omega
              have hgen : ∀ (ps : List row.Part) (a b : List (Option Usize))
                  (ha : a.length = ps.length) (hb : b.length = ps.length),
                  (∀ i (hi : i < ps.length), partScore ps[i] (a[i]'(by omega)) = partScore ps[i] (b[i]'(by omega))) →
                  totalScore ps a = totalScore ps b := by
                intro ps; induction ps with
                | nil => intro a b ha hb _; cases a <;> cases b <;> rfl
                | cons p ps ih =>
                  intro a b ha hb hall; cases a <;> cases b <;> simp at ha hb
                  simp only [totalScore]
                  have h0 := hall 0 (by simp)
                  simp only [List.getElem_cons_zero] at h0
                  have ht := ih _ _ ha hb (fun i hi => hall (i + 1) (by simp; omega))
                  omega
              exact Nat.le_of_eq (hgen parts.val r.val widths.val (by omega) hwlen fun i hi => by
                by_cases hiv : i = victim.val
                · subst hiv; exact heq_ps
                · have hri : r.val[i]'(by omega) = widths.val[i]'(by omega) := by
                    simpa [hiv] using hrget i (by omega) (by omega)
                  rw [hri])
          · have hsv : shrunk.val[victim.val]'(by omega) = some min_w := by
              simpa using hsget victim.val (by omega) (by omega)
            have hrel := measureAux_set_le parts.val shrunk.val r.val (by omega) (by omega)
              victim.val hv min_w nw hsv hrv
              (fun i hi hne => by
                have hri : r.val[i]'(by omega) = widths.val[i]'(by omega) := by
                  simpa [hne] using hrget i (by omega) (by omega)
                have hsi : shrunk.val[i]'(by omega) = widths.val[i]'(by omega) := by
                  simpa [hne] using hsget i (by omega) (by omega)
                rw [hri, hsi]) false
            simp only [vec_deref_val] at hused_eq
            unfold totalWidth at hused_eq ⊢
            have : nw.val = min_w.val + add.val := by scalar_tac
            have : slack.val = width.val - used_at_min.val := by scalar_tac
            omega
      · rename_i hle
        have hns : parts.val[victim.val].stays = false := by
          rw [← hcur_eq, hcur_val] at hcg; unfold canGiveWay at hcg
          have hpk : parts.val[victim.val].kind = .Yields := by simpa [hpart] using hk
          have hnlt : ¬(minNat parts.val[victim.val] < w.val) := by scalar_tac
          simp [hpk, hnlt] at hcg; exact hcg
        exact step_drop_ok hinv hv hns w (by rw [← hcur_eq, hcur_val]) hmin_rank
    | Fixed =>
      apply bind_ok_spec; simp only [Bool.false_eq_true, ↓reduceIte]
      have hns : parts.val[victim.val].stays = false := by
        rw [← hcur_eq, hcur_val] at hcg
        have hpk : parts.val[victim.val].kind = .Fixed := by simpa [hpart] using hk
        simp [canGiveWay, hpk] at hcg; exact hcg
      exact step_drop_ok hinv hv hns w (by rw [← hcur_eq, hcur_val]) hmin_rank
    | Grows =>
      apply bind_ok_spec; simp only [Bool.false_eq_true, ↓reduceIte]
      have hns : parts.val[victim.val].stays = false := by
        rw [← hcur_eq, hcur_val] at hcg
        have hpk : parts.val[victim.val].kind = .Grows := by simpa [hpart] using hk
        simp [canGiveWay, hpk] at hcg; exact hcg
      exact step_drop_ok hinv hv hns w (by rw [← hcur_eq, hcur_val]) hmin_rank

theorem emit_spans_spec (width : Usize) (parts : Slice row.Part)
    (widths : Slice (Option Usize)) (used : Usize)
    (hwlen : widths.val.length = parts.val.length)
    (hused : used.val = totalWidth parts.val widths.val)
    (hle : used.val ≤ width.val) :
    row.emit_spans width parts widths used ⦃ r =>
      r.val.length = parts.val.length ∧
      (∃ cur hp, PrefixValid width.val parts.val r.val cur hp) ∧
      ∀ i (hp : i < parts.val.length) (hr : i < r.val.length),
        match widths.val[i]'(by omega), r.val[i]'hr with
        | none, none => True
        | some w, some s => w.val ≤ s.width.val ∧ ((parts.val[i]'hp).kind ≠ .Grows → s.width.val = w.val)
        | _, _ => False ⦄ := by
  unfold row.emit_spans row.emit_spans_loop
  unfold lift; apply bind_ok_spec; dsimp only
  set slack := core.num.Usize.saturating_sub width used
  have hslv : slack.val = width.val - used.val := by
    have hlt : width.val - used.val < 2 ^ System.Platform.numBits := by scalar_tac
    have hdef : slack.val = (BitVec.ofNat (UScalarTy.numBits UScalarTy.Usize) (max 0 (width.val - used.val))).toNat := rfl
    rw [hdef, BitVec.toNat_ofNat]
    have hmax : max 0 (width.val - used.val) = width.val - used.val := Nat.max_eq_right (Nat.zero_le _)
    rw [hmax]
    exact Nat.mod_eq_of_lt hlt
  apply loop.spec_decr_nat
    (fun s : alloc.vec.Vec (Option row.Span) × Usize × Bool × Bool × Usize => parts.val.length - s.2.2.2.2.val)
    (fun s : alloc.vec.Vec (Option row.Span) × Usize × Bool × Bool × Usize =>
      s.2.2.2.2.val ≤ parts.val.length ∧ s.1.val.length = s.2.2.2.2.val ∧
      s.2.2.1 = anySome (widths.val.take s.2.2.2.2.val) ∧
      s.2.1.val = measureAux (parts.val.take s.2.2.2.2.val) (widths.val.take s.2.2.2.2.val) false +
        (if s.2.2.2.1 then slack.val else 0) ∧
      PrefixValid width.val parts.val s.1.val s.2.1.val s.2.2.1 ∧
      ∀ i (hp : i < parts.val.length) (hr : i < s.1.val.length),
        match widths.val[i]'(by omega), s.1.val[i]'hr with
        | none, none => True
        | some w, some sp => w.val ≤ sp.width.val ∧ ((parts.val[i]'hp).kind ≠ .Grows → sp.width.val = w.val)
        | _, _ => False)
  · intro ⟨out, cursor, hp, grew, j⟩ ⟨hj, hlen, hhp, hcur, hpref, hmatch⟩
    dsimp only at hj hlen hhp hcur hpref hmatch
    unfold row.emit_spans_loop.body; dsimp only
    split
    · rename_i hlt
      have hjlt : j.val < parts.val.length := by scalar_tac
      have hjltw : j.val < widths.val.length := by omega
      have hji2 : j < Slice.len widths := by scalar_tac
      simp only [hji2, ↓reduceIte]
      step as ⟨ cur, hcur_get ⟩
      have hcur_eq : cur = widths.val[j.val]'hjltw := by simp [hcur_get]
      have hmax : out.val.length < Usize.max := by scalar_tac
      have hstep_sum := measureAux_take_succ parts.val widths.val hwlen.symm j.val hjlt
      have hsplit := measureAux_split parts.val widths.val hwlen.symm (j.val + 1) (by omega)
      cases hcv : cur with
      | none =>
        have hstep_none :
            (do let out2 ← alloc.vec.Vec.push out none; ok (out2, cursor, hp, grew))
            ⦃ res => res.1.val = out.val ++ [none] ∧ res.2 = (cursor, hp, grew) ⦄ := by
          apply WP.spec_bind (alloc.vec.Vec.push_spec out none hmax)
          intro out1 hout1
          simp [hout1]
        apply WP.spec_bind hstep_none
        intro ⟨out1, cursor1, hp1, grew1⟩ ⟨hout1, hrest⟩
        cases hrest
        change (do let i3 ← j + 1#usize; ok (ControlFlow.cont (out1, cursor, hp, grew, i3))) ⦃ _ ⦄
        step as ⟨ j1, hj1 ⟩
        have hj1v : j1.val = j.val + 1 := by scalar_tac
        refine ⟨by omega, by simp [hout1, hlen, hj1v], ?_, ?_, ?_, ?_, by omega⟩
        · rw [hj1v, List.take_succ_eq_append_getElem hjltw]; simp [anySome, ← hcur_eq, hcv, hhp]
        · rw [hj1v, hstep_sum, ← hcur_eq, hcv]; simp [hcur]
        · rw [hout1]; exact prefixValid_push_none hpref (by omega)
        · intro i hp_i hr_i
          by_cases hij : i < out.val.length
          · simp [hout1, List.getElem_append_left hij]; exact hmatch i hp_i hij
          · have hieq : i = out.val.length := by simp [hout1] at hr_i; omega
            subst hieq; simp [hout1, hlen, ← hcur_eq, hcv]
      | some w =>
        rw [← hcur_eq, hcv] at hstep_sum; dsimp only at hstep_sum
        have htake_le : measureAux (parts.val.take (j.val + 1)) (widths.val.take (j.val + 1)) false ≤ used.val := by
          omega
        have hcur_le_w : cursor.val ≤ width.val := hpref.2.1
        have hstep_inner :
            (do
              let g ← if hp then do let p ← Slice.index_usize parts j; ok p.gap else ok 0#usize
              let i3 ← width - cursor
              let start ← if g <= i3 then cursor + g else ok width
              let (grew2, extra) ← if grew then ok (grew, 0#usize) else do
                let p ← Slice.index_usize parts j
                let b ← match p.kind with | .Fixed => ok false | .Grows => ok true | .Yields => ok false
                if b then ok (true, slack) else ok (grew, 0#usize)
              let avail ← width - start
              let target ← if w <= avail then do
                  let i4 ← avail - w
                  if extra <= i4 then w + extra else ok avail
                else ok avail
              let out2 ← alloc.vec.Vec.push out (some ({ start, width := target } : row.Span))
              let cursor2 ← start + target
              ok (out2, cursor2, true, grew2))
            ⦃ res =>
              res.1.val.length = j.val + 1 ∧
              res.2.2.1 = anySome (widths.val.take (j.val + 1)) ∧
              res.2.1.val = measureAux (parts.val.take (j.val + 1)) (widths.val.take (j.val + 1)) false +
                (if res.2.2.2 then slack.val else 0) ∧
              PrefixValid width.val parts.val res.1.val res.2.1.val res.2.2.1 ∧
              ∀ i (hp_i : i < parts.val.length) (hr_i : i < res.1.val.length),
                match widths.val[i]'(by omega), res.1.val[i]'hr_i with
                | none, none => True
                | some w0, some sp => w0.val ≤ sp.width.val ∧ ((parts.val[i]'hp_i).kind ≠ .Grows → sp.width.val = w0.val)
                | _, _ => False ⦄ := by
          have hgap :
              (if hp then do let p ← Slice.index_usize parts j; ok p.gap else ok 0#usize)
              ⦃ g => g.val = if hp then (parts.val[j.val]'hjlt).gap.val else 0 ⦄ := by
            cases hp
            · simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]; scalar_tac
            · simp only [↓reduceIte]; step as ⟨ p, hp_eq ⟩; exact congrArg (fun x : row.Part => x.gap.val) hp_eq
          apply WP.spec_bind hgap
          intro g hg
          have hstep_g : measureAux (parts.val.take (j.val + 1)) (widths.val.take (j.val + 1)) false =
              measureAux (parts.val.take j.val) (widths.val.take j.val) false + g.val + w.val := by
            have h := measureAux_take_succ_some parts.val widths.val hwlen.symm j.val hjlt w (hcur_eq.symm.trans hcv)
            rw [← hhp, ← hg] at h; exact h
          have hgw_fit : cursor.val + g.val + w.val ≤ width.val := by
            cases grew <;> simp only [Bool.false_eq_true, ↓reduceIte, Nat.add_zero] at hcur <;> omega
          step as ⟨ rem1, hrem1 ⟩
          have hgle : g <= rem1 := by scalar_tac
          simp only [hgle, ↓reduceIte]
          step as ⟨ start, hstart ⟩
          have hgrow :
              (if grew then ok (grew, 0#usize) else do
                let p ← Slice.index_usize parts j
                let b ← match p.kind with | .Fixed => ok false | .Grows => ok true | .Yields => ok false
                if b then ok (true, slack) else ok (grew, 0#usize))
              ⦃ res =>
                (res.1 = true ↔ grew = true ∨ parts.val[j.val].kind = .Grows) ∧
                (if grew then slack.val else 0) + res.2.val = (if res.1 then slack.val else 0) ⦄ := by
            cases grew
            · simp only [Bool.false_eq_true, ↓reduceIte]
              step as ⟨ p, hp_eq ⟩
              cases hk : p.kind
              · apply bind_ok_spec; simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
                exact ⟨by simp [← hp_eq, hk], by scalar_tac⟩
              · apply bind_ok_spec; simp only [↓reduceIte, WP.spec_ok]
                exact ⟨by simp [← hp_eq, hk], by simp⟩
              · apply bind_ok_spec; simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
                exact ⟨by simp [← hp_eq, hk], by scalar_tac⟩
            · simp only [↓reduceIte, WP.spec_ok]
              exact ⟨by simp, by scalar_tac⟩
          apply WP.spec_bind hgrow
          intro ⟨grew2, extra⟩ ⟨hg2_iff, hex_add⟩
          dsimp only at hg2_iff hex_add
          change (do
            let avail ← width - start
            let target ← if w <= avail then do
                let i4 ← avail - w
                if extra <= i4 then w + extra else ok avail
              else ok avail
            let out2 ← alloc.vec.Vec.push out (some ({ start, width := target } : row.Span))
            let cursor2 ← start + target
            ok (out2, cursor2, true, grew2)) ⦃ _ ⦄
          step as ⟨ avail, havail ⟩
          have hw_le_avail : w <= avail := by scalar_tac
          simp only [hw_le_avail, ↓reduceIte]
          step as ⟨ rem2, hrem2 ⟩
          have hex_le_rem2 : extra <= rem2 := by
            have : cursor.val + g.val + w.val + extra.val ≤ width.val := by
              cases grew <;> cases grew2 <;> simp only [Bool.false_eq_true, ↓reduceIte, Nat.zero_add, Nat.add_zero] at hcur hex_add <;> omega
            scalar_tac
          simp only [hex_le_rem2, ↓reduceIte]
          step as ⟨ target, htarget ⟩
          apply WP.spec_bind (alloc.vec.Vec.push_spec out (some ({ start, width := target } : row.Span)) hmax)
          intro out1 hout1
          step as ⟨ cursor2, hcursor2 ⟩
          have hst_val : start.val = cursor.val + (if hp then parts.val[j.val].gap.val else 0) := by
            rw [hstart, hg]
          have hc2v : cursor2.val = start.val + target.val := by scalar_tac
          refine ⟨by simp [hout1, hlen], ?_, ?_, ?_, ?_⟩
          · rw [List.take_succ_eq_append_getElem hjltw]; simp [anySome, ← hcur_eq, hcv]
          · have : target.val = w.val + extra.val := by scalar_tac
            cases grew <;> cases grew2 <;> simp only [Bool.false_eq_true, ↓reduceIte, Nat.zero_add, Nat.add_zero] at hcur hex_add ⊢ <;> omega
          · rw [hout1, hc2v]
            exact prefixValid_push_some hpref (by rw [hlen]; exact hjlt) { start, width := target }
              (by simpa [hlen] using hst_val) (by scalar_tac)
          · intro i hp_i hr_i
            by_cases hij : i < out.val.length
            · simp [hout1, List.getElem_append_left hij]; exact hmatch i hp_i hij
            · have hieq : i = out.val.length := by simp [hout1] at hr_i; omega
              subst hieq
              simp [hout1, hlen, ← hcur_eq, hcv]
              refine ⟨by scalar_tac, fun hng => ?_⟩
              have hngj : (parts.val[j.val]'hjlt).kind ≠ .Grows := by simpa [hlen] using hng
              have hg2eq : grew2 = grew := by
                cases grew <;> cases grew2 <;> simp [hngj] at hg2_iff <;> rfl
              rw [hg2eq] at hex_add
              have hex0 : extra.val = 0 := by omega
              scalar_tac
        apply WP.spec_bind hstep_inner
        intro ⟨out1, cursor1, hp1, grew1⟩ ⟨hl1, hhp1, hcur1, hpref1, hm1⟩
        change (do let i3 ← j + 1#usize; ok (ControlFlow.cont (out1, cursor1, hp1, grew1, i3))) ⦃ _ ⦄
        step as ⟨ j1, hj1 ⟩
        have hj1v : j1.val = j.val + 1 := by scalar_tac
        refine ⟨by omega, by rw [hl1, hj1v], by simpa [hj1v] using hhp1, by simpa [hj1v] using hcur1, hpref1, hm1, by omega⟩
    · rename_i hge
      have heq : j.val = parts.val.length := by scalar_tac
      simp only [WP.spec_ok]; exact ⟨by omega, ⟨cursor.val, hp, hpref⟩, hmatch⟩
  · refine ⟨by scalar_tac, by simp, by simp [anySome], by simp [measureAux],
            prefixValid_nil width.val parts.val, fun i _ hr => absurd hr (by simp)⟩

theorem fallback_stays_spec (width : Usize) (parts : Slice row.Part) :
    row.fallback_stays width parts ⦃ r =>
      r.val.length = parts.val.length ∧
      ∃ cur hp, PrefixValid width.val parts.val r.val cur hp ⦄ := by
  unfold row.fallback_stays row.fallback_stays_loop
  apply loop.spec_decr_nat
    (fun s : alloc.vec.Vec (Option row.Span) × Usize × Bool × Usize => parts.val.length - s.2.2.2.val)
    (fun s : alloc.vec.Vec (Option row.Span) × Usize × Bool × Usize =>
      s.2.2.2.val ≤ parts.val.length ∧ s.1.val.length = s.2.2.2.val ∧
      PrefixValid width.val parts.val s.1.val s.2.1.val s.2.2.1)
  · intro ⟨out, cursor, hp, j⟩ ⟨hj, hlen, hpref⟩
    dsimp only at hj hlen hpref
    unfold row.fallback_stays_loop.body; dsimp only
    split
    · rename_i hlt
      have hjlt : j.val < parts.val.length := by scalar_tac
      have hmax : out.val.length < Usize.max := by scalar_tac
      have hcur_le : cursor.val ≤ width.val := hpref.2.1
      step as ⟨ part, hpart ⟩
      have hpush_none :
          (do let out2 ← alloc.vec.Vec.push out none; ok (out2, cursor, hp))
          ⦃ res => res.1.val.length = j.val + 1 ∧ PrefixValid width.val parts.val res.1.val res.2.1.val res.2.2 ⦄ := by
        apply WP.spec_bind (alloc.vec.Vec.push_spec out none hmax)
        intro out2 hout2; simp only [WP.spec_ok]
        exact ⟨by simp [hout2, hlen], by rw [hout2]; exact prefixValid_push_none hpref (by omega)⟩
      have hbody :
          (if part.stays then do
            let g ← if hp then ok part.gap else ok 0#usize
            let i2 ← width - cursor
            if g <= i2 then
              let start ← cursor + g
              let avail ← width - start
              let min_w ← row.min_width part
              if min_w <= avail then
                let slot ← row.slot_width part
                let take ← if slot <= avail then ok slot else ok avail
                let out2 ← alloc.vec.Vec.push out (some { start, width := take })
                let cursor2 ← start + take
                ok (out2, cursor2, true)
              else
                let b ← match part.kind with | .Fixed => ok false | .Grows => ok false | .Yields => ok true
                if b then
                  let out2 ← alloc.vec.Vec.push out (some { start, width := avail })
                  let cursor2 ← start + avail
                  ok (out2, cursor2, true)
                else
                  let out2 ← alloc.vec.Vec.push out none
                  ok (out2, cursor, hp)
            else
              let out2 ← alloc.vec.Vec.push out none
              ok (out2, cursor, hp)
          else do
            let out2 ← alloc.vec.Vec.push out none
            ok (out2, cursor, hp))
          ⦃ res => res.1.val.length = j.val + 1 ∧ PrefixValid width.val parts.val res.1.val res.2.1.val res.2.2 ⦄ := by
        cases part.stays
        · simp only [Bool.false_eq_true, ↓reduceIte]; exact hpush_none
        · simp only [↓reduceIte]
          have hgap : (if hp then ok part.gap else ok 0#usize)
              ⦃ g => g.val = if hp then (parts.val[j.val]'hjlt).gap.val else 0 ⦄ := by
            cases hp <;> simp only [WP.spec_ok, Bool.false_eq_true, ↓reduceIte]
            · scalar_tac
            · simp [hpart]
          apply WP.spec_bind hgap
          intro g hg
          step as ⟨ rem, hrem ⟩
          split
          · rename_i hgle
            step as ⟨ start, hstart ⟩
            step as ⟨ avail, havail ⟩
            apply WP.spec_bind (min_width_spec part)
            intro min_w _
            have hst_val : start.val = cursor.val + (if hp then (parts.val[out.val.length]'(by omega)).gap.val else 0) := by
              have : start.val = cursor.val + g.val := by scalar_tac
              simpa [hlen] using show start.val = cursor.val + (if hp then (parts.val[j.val]'hjlt).gap.val else 0) by omega
            split
            · rename_i hml
              apply WP.spec_bind (slot_width_spec part)
              intro slot _
              have htake : (if slot <= avail then ok slot else ok avail) ⦃ t => t.val ≤ avail.val ⦄ := by
                split <;> simp only [WP.spec_ok] <;> scalar_tac
              apply WP.spec_bind htake
              intro take htl
              apply WP.spec_bind (alloc.vec.Vec.push_spec out (some { start, width := take }) hmax)
              intro out2 hout2
              step as ⟨ cursor2, hc2 ⟩
              have hc2v : cursor2.val = start.val + take.val := by scalar_tac
              refine ⟨by simp [hout2, hlen], ?_⟩
              rw [hout2, hc2v]
              exact prefixValid_push_some hpref (by omega) { start, width := take } hst_val (by scalar_tac)
            · rename_i hmgt
              cases part.kind
              · apply bind_ok_spec; simp only [Bool.false_eq_true, ↓reduceIte]; exact hpush_none
              · apply bind_ok_spec; simp only [Bool.false_eq_true, ↓reduceIte]; exact hpush_none
              · apply bind_ok_spec; simp only [↓reduceIte]
                apply WP.spec_bind (alloc.vec.Vec.push_spec out (some { start, width := avail }) hmax)
                intro out2 hout2
                step as ⟨ cursor2, hc2 ⟩
                have hc2v : cursor2.val = start.val + avail.val := by scalar_tac
                refine ⟨by simp [hout2, hlen], ?_⟩
                rw [hout2, hc2v]
                exact prefixValid_push_some hpref (by omega) { start, width := avail } hst_val (by scalar_tac)
          · rename_i hggt; exact hpush_none
      apply WP.spec_bind hbody
      intro ⟨out1, c1, hp1⟩ ⟨hl1, hpv1⟩
      step as ⟨ j1, hj1 ⟩
      have hj1v : j1.val = j.val + 1 := by scalar_tac
      exact ⟨by omega, by rw [hl1, hj1v], hpv1, by omega⟩
    · rename_i hge
      have heq : j.val = parts.val.length := by scalar_tac
      simp only [WP.spec_ok]; exact ⟨by omega, cursor.val, hp, hpref⟩
  · exact ⟨by scalar_tac, by simp, prefixValid_nil width.val parts.val⟩

theorem place_loop_spec (width : Usize) (parts : Slice row.Part)
    (widths : alloc.vec.Vec (Option Usize)) (hinv0 : PlaceInv parts.val widths.val) :
    row.place_loop width parts widths false none ⦃ r =>
      PlaceInv parts.val r.1.val ∧
      match r.2 with
      | some u => u.val = totalWidth parts.val r.1.val ∧ u.val ≤ width.val
      | none => width.val < staysMinWidth parts.val ⦄ := by
  unfold row.place_loop
  apply loop.spec_decr_nat
    (fun s : alloc.vec.Vec (Option Usize) × Bool × Option Usize =>
      (if s.2.1 then 0 else 1) + 2 * totalScore parts.val s.1.val +
      (if totalWidth parts.val s.1.val ≤ width.val then 0 else 1))
    (fun s : alloc.vec.Vec (Option Usize) × Bool × Option Usize =>
      PlaceInv parts.val s.1.val ∧
      (s.2.1 = true → match s.2.2 with
        | some u => u.val = totalWidth parts.val s.1.val ∧ u.val ≤ width.val
        | none => width.val < staysMinWidth parts.val) ∧
      (s.2.1 = false → s.2.2 = none))
  · intro ⟨ws, done1, found⟩ ⟨hinv, hdone, hndone⟩
    dsimp only at hinv hdone hndone
    unfold row.place_loop.body; dsimp only
    cases done1
    · simp only [Bool.false_eq_true, ↓reduceIte]
      have hfn : found = none := hndone rfl
      apply WP.spec_bind (measure_spec width parts (alloc.vec.Vec.deref ws))
      intro m hm
      cases m with
      | some u =>
        simp only [WP.spec_ok]
        rcases hm with ⟨_, hu_eq, hu_le⟩
        simp only [vec_deref_val] at hu_eq
        refine ⟨⟨hinv, fun _ => ⟨hu_eq, hu_le⟩, fun h => absurd h (by decide)⟩, ?_⟩
        have : totalWidth parts.val ws.val ≤ width.val := by omega
        simp [this]
      | none =>
        have hgt_w : width.val < totalWidth parts.val ws.val := by
          simp only [vec_deref_val] at hm
          rcases hm with hne | hgt
          · exact absurd hinv.1 hne
          · exact hgt
        apply WP.spec_bind (pick_victim_spec parts (alloc.vec.Vec.deref ws) (by simpa using hinv.1))
        intro pv hpv
        simp only [vec_deref_val] at hpv
        cases pv with
        | none =>
          simp only [WP.spec_ok]
          have heq_sm := totalWidth_eq_staysMin parts.val ws.val hinv hpv false
          refine ⟨⟨hinv, ?_, fun h => absurd h (by decide)⟩, by simp⟩
          intro _; rw [hfn]; unfold totalWidth at hgt_w; unfold staysMinWidth; omega
        | some victim =>
          rcases hpv with ⟨hv, hcg, hmin_rank⟩
          apply WP.spec_bind (step_victim_spec width parts (alloc.vec.Vec.deref ws) victim (by simpa using hinv) hv (by simpa using hcg) (by simpa using hmin_rank))
          intro ws1 ⟨hinv1, hdecr⟩
          simp only [vec_deref_val] at hdecr
          simp only [WP.spec_ok]
          refine ⟨⟨hinv1, fun h => absurd h (by decide), fun _ => hfn⟩, ?_⟩
          have hnle : ¬(totalWidth parts.val ws.val ≤ width.val) := by omega
          rcases hdecr with hlt_sc | ⟨hle_sc, hfit1⟩
          · simp only [Bool.false_eq_true, hnle, ↓reduceIte]
            by_cases hf1 : totalWidth parts.val ws1.val ≤ width.val <;> simp [hf1] <;> omega
          · simp only [Bool.false_eq_true, hnle, hfit1, ↓reduceIte]; omega
    · simp only [↓reduceIte, WP.spec_ok]; exact ⟨hinv, hdone rfl⟩
  · exact ⟨hinv0, fun h => by simp at h, fun _ => rfl⟩

/-- Combined specification of `row::place`. -/
theorem place_spec (width : Usize) (parts : Slice row.Part) :
    row.place width parts ⦃ r =>
      r.val.length = parts.val.length ∧
      (∃ cur hp, PrefixValid width.val parts.val r.val cur hp) ∧
      (staysMinWidth parts.val ≤ width.val →
        (∀ i (hp : i < parts.val.length) (hr : i < r.val.length),
          (parts.val[i]'hp).stays = true → (r.val[i]'hr).isSome = true) ∧
        (∀ i j (hpi : i < parts.val.length) (hri : i < r.val.length)
            (hpj : j < parts.val.length) (hrj : j < r.val.length),
          touchedSpan (parts.val[j]'hpj) (r.val[j]'hrj) →
          (parts.val[i]'hpi).rank.val < (parts.val[j]'hpj).rank.val →
          gaveWaySpan (parts.val[i]'hpi) (r.val[i]'hri))) ⦄ := by
  unfold row.place
  apply WP.spec_bind (initial_widths_spec parts)
  intro ws0 ⟨h0len, h0get⟩
  have hinv0 : PlaceInv parts.val ws0.val := by
    refine ⟨h0len, ?_, ?_⟩
    · intro i hp hw
      obtain ⟨w, hwi, hwv⟩ := h0get i hp hw
      rw [hwi]; refine ⟨fun _ => rfl, by omega, fun _ => ?_⟩
      unfold minNat; cases (parts.val[i]'hp).kind <;> simp <;> omega
    · intro i j _ _ hpj hwj htouch _
      obtain ⟨w, hwj_eq, hwv⟩ := h0get j hpj hwj
      rw [hwj_eq] at htouch; simp [touchedWidth] at htouch; omega
  apply WP.spec_bind (place_loop_spec width parts ws0 hinv0)
  intro ⟨ws1, found⟩ ⟨hinv1, hfound⟩
  dsimp only at hinv1 hfound
  cases found with
  | none =>
    apply WP.spec_mono (fallback_stays_spec width parts)
    intro r ⟨hrlen, hpref⟩
    exact ⟨hrlen, hpref, fun hfit => by omega⟩
  | some used =>
    rcases hfound with ⟨hu_eq, hu_le⟩
    apply WP.spec_mono (emit_spans_spec width parts (alloc.vec.Vec.deref ws1) used (by simpa using hinv1.1) (by simpa using hu_eq) hu_le)
    intro r ⟨hrlen, hpref, hmatch⟩
    simp only [vec_deref_val] at hmatch
    refine ⟨hrlen, hpref, fun _ => ⟨?_, ?_⟩⟩
    · intro i hp hr hst
      have hwi_lt : i < ws1.val.length := by have := hinv1.1; omega
      have hws_some := (hinv1.2.1 i hp hwi_lt).1 hst
      have hm := hmatch i hp hr
      cases hwi : ws1.val[i]'hwi_lt with
      | none => rw [hwi] at hws_some; simp at hws_some
      | some w =>
        rw [hwi] at hm
        cases hri : r.val[i]'hr with
        | none => rw [hri] at hm; exact False.elim hm
        | some s => rfl
    · intro i j hpi hri hpj hrj htouch hrank
      have hwi_lt : i < ws1.val.length := by have := hinv1.1; omega
      have hwj_lt : j < ws1.val.length := by have := hinv1.1; omega
      have ht_w : touchedWidth (parts.val[j]'hpj) (ws1.val[j]'hwj_lt) := by
        have hm := hmatch j hpj hrj
        cases hwj_eq : ws1.val[j]'hwj_lt with
        | none => trivial
        | some w =>
          rw [hwj_eq] at hm
          cases hrj_eq : r.val[j]'hrj with
          | none => rw [hrj_eq] at hm; exact False.elim hm
          | some sp =>
            rw [hrj_eq] at hm htouch; simp [touchedSpan, touchedWidth] at htouch ⊢; omega
      have hcg := hinv1.2.2 i j hpi hwi_lt hpj hwj_lt ht_w hrank
      have hm := hmatch i hpi hri
      cases hwi : ws1.val[i]'hwi_lt with
      | none =>
        rw [hwi] at hm
        cases hri_eq : r.val[i]'hri with
        | none => trivial
        | some sp => rw [hri_eq] at hm; exact False.elim hm
      | some w =>
        rw [hwi] at hm hcg
        cases hri_eq : r.val[i]'hri with
        | none => rw [hri_eq] at hm; exact False.elim hm
        | some sp =>
          rw [hri_eq] at hm; unfold gaveWaySpan
          have hst_i : (parts.val[i]'hpi).stays = true := by
            unfold canGiveWay at hcg
            cases hk : (parts.val[i]'hpi).kind with
            | Fixed => simp only [hk, Bool.false_and, Bool.false_eq_true, ↓reduceIte] at hcg; cases hst : (parts.val[i]'hpi).stays <;> simp [hst] at hcg ⊢
            | Grows => simp only [hk, Bool.false_and, Bool.false_eq_true, ↓reduceIte] at hcg; cases hst : (parts.val[i]'hpi).stays <;> simp [hst] at hcg ⊢
            | Yields =>
              simp only [hk, Bool.true_and] at hcg
              by_cases hlt : minNat (parts.val[i]'hpi) < w.val
              · simp [hlt] at hcg
              · simp [hlt] at hcg; cases hst : (parts.val[i]'hpi).stays <;> simp [hst] at hcg ⊢
          refine ⟨hst_i, fun hk => ?_⟩
          have hw_le : w.val ≤ minNat (parts.val[i]'hpi) := by
            unfold canGiveWay at hcg
            by_cases hlt : minNat (parts.val[i]'hpi) < w.val
            · simp [hk, hlt] at hcg
            · omega
          have hsp_eq : sp.width.val = w.val := hm.2 (by rw [hk]; intro h; cases h)
          omega

-- Headline theorems ----------------------------------------------------------

/-- 1. `place_total`: `row::place` returns for every input, preserving length. -/
theorem place_total (width : Usize) (parts : Slice row.Part) :
    row.place width parts ⦃ r => r.val.length = parts.val.length ⦄ :=
  WP.spec_mono (place_spec width parts) (fun _ ⟨hl, _, _⟩ => hl)

/-- 2. `place_within`: every placed part ends at or before `width`. -/
theorem place_within (width : Usize) (parts : Slice row.Part) :
    row.place width parts ⦃ r =>
      ∀ i (hi : i < r.val.length), match r.val[i] with
        | none => True
        | some s => s.start.val + s.width.val ≤ width.val ⦄ :=
  WP.spec_mono (place_spec width parts) fun r ⟨_, ⟨_, _, _, hcur, _, hbound, _⟩, _⟩ i hi => by
    have hb := hbound i hi
    cases h : r.val[i]'hi with
    | none => trivial
    | some s => rw [h] at hb; omega

/-- 3. `place_apart`: placed parts are in order, share no cell, and keep `gap`. -/
theorem place_apart (width : Usize) (parts : Slice row.Part) :
    row.place width parts ⦃ r =>
      r.val.length = parts.val.length ∧
      ∀ i j (hi : i < r.val.length) (hj : j < r.val.length) (hjp : j < parts.val.length), i < j →
        match r.val[i], r.val[j] with
        | some si, some sj =>
          si.start.val + si.width.val ≤ sj.start.val ∧
          ((∀ k (hk : k < r.val.length), i < k → k < j → r.val[k] = none) →
            si.start.val + si.width.val + parts.val[j].gap.val = sj.start.val)
        | _, _ => True ⦄ :=
  WP.spec_mono (place_spec width parts) fun _ ⟨hl, ⟨_, _, _, _, _, _, hap⟩, _⟩ => ⟨hl, hap⟩

/-- 4. `place_stays`: every staying part is placed whenever staying parts fit. -/
theorem place_stays (width : Usize) (parts : Slice row.Part)
    (hfit : staysMinWidth parts.val ≤ width.val) :
    row.place width parts ⦃ r =>
      r.val.length = parts.val.length ∧
      ∀ i (hp : i < parts.val.length) (hr : i < r.val.length),
        (parts.val[i]'hp).stays = true → (r.val[i]'hr).isSome = true ⦄ :=
  WP.spec_mono (place_spec width parts) fun _ ⟨hl, _, hrest⟩ => ⟨hl, (hrest hfit).1⟩

/-- 5. `place_order`: a part is shortened or dropped only after every strictly
lower-rank part has already given way. -/
theorem place_order (width : Usize) (parts : Slice row.Part)
    (hfit : staysMinWidth parts.val ≤ width.val) :
    row.place width parts ⦃ r =>
      r.val.length = parts.val.length ∧
      ∀ i j (hpi : i < parts.val.length) (hri : i < r.val.length)
          (hpj : j < parts.val.length) (hrj : j < r.val.length),
        touchedSpan (parts.val[j]'hpj) (r.val[j]'hrj) →
        (parts.val[i]'hpi).rank.val < (parts.val[j]'hpj).rank.val →
        gaveWaySpan (parts.val[i]'hpi) (r.val[i]'hri) ⦄ :=
  WP.spec_mono (place_spec width parts) fun _ ⟨hl, _, hrest⟩ => ⟨hl, (hrest hfit).2⟩

-- 6. `place_still`: congruence under `SameGeometry` --------------------------

private theorem slot_width_congr {p1 p2 : row.Part} (h : SameGeometry p1 p2) :
    row.slot_width p1 = row.slot_width p2 := by
  obtain ⟨r1, hr1, hv1⟩ := spec_ok_exists (slot_width_spec p1)
  obtain ⟨r2, hr2, hv2⟩ := spec_ok_exists (slot_width_spec p2)
  rw [hr1, hr2]; congr 1; exact usize_eq (by rw [hv1, hv2, h.1])

private theorem min_width_congr {p1 p2 : row.Part} (h : SameGeometry p1 p2) :
    row.min_width p1 = row.min_width p2 := by
  obtain ⟨r1, hr1, hv1⟩ := spec_ok_exists (min_width_spec p1)
  obtain ⟨r2, hr2, hv2⟩ := spec_ok_exists (min_width_spec p2)
  have hmn : minNat p1 = minNat p2 := by unfold minNat; rw [h.2.2.2.1, h.2.1, h.1]
  rw [hr1, hr2]; congr 1; exact usize_eq (by rw [hv1, hv2, hmn])

private theorem can_give_way_congr {p1 p2 : row.Part} (h : SameGeometry p1 p2)
    (cur : Option Usize) : row.can_give_way p1 cur = row.can_give_way p2 cur := by
  obtain ⟨r1, hr1, hv1⟩ := spec_ok_exists (can_give_way_spec p1 cur)
  obtain ⟨r2, hr2, hv2⟩ := spec_ok_exists (can_give_way_spec p2 cur)
  have hmn : minNat p1 = minNat p2 := by unfold minNat; rw [h.2.2.2.1, h.2.1, h.1]
  have hcg : canGiveWay p1 cur = canGiveWay p2 cur := by
    unfold canGiveWay; cases cur <;> simp [h.2.2.2.1, h.2.2.2.2.2, hmn]
  rw [hr1, hr2, hv1, hv2, hcg]

private theorem measure_congr (width : Usize) {p1 p2 : Slice row.Part}
    (h : List.Forall₂ SameGeometry p1.val p2.val) (widths : Slice (Option Usize)) :
    row.measure width p1 widths = row.measure width p2 widths := by
  have hlen : p1.val.length = p2.val.length := h.length_eq
  have hlen_u : Slice.len p1 = Slice.len p2 := usize_eq hlen
  unfold row.measure; dsimp only; rw [hlen_u]
  split
  · rfl
  · congr 1; unfold row.measure_loop
    congr 1; funext x; rcases x with ⟨u, hp, okb, i⟩
    unfold row.measure_loop.body; dsimp only
    by_cases hok : okb = true
    · subst hok; simp only [↓reduceIte]
      by_cases hilt : i < Slice.len p2
      · simp only [hilt, ↓reduceIte]
        have hi1 : i.val < p1.val.length := by scalar_tac
        have hsg := forall2_getElem h i.val hi1 (by omega)
        have hgap_eq : (do let p ← Slice.index_usize p1 i; ok p.gap) =
            (do let p ← Slice.index_usize p2 i; ok p.gap) := by
          rw [slice_index_ok p1 i hi1, slice_index_ok p2 i (by omega)]; simp [hsg.2.2.1]
        congr 1; funext cur; cases cur with
        | none => rfl
        | some _ =>
          dsimp only; congr 1
          have h1 : (if hp then do let p ← Slice.index_usize p1 i; ok p.gap else ok 0#usize) =
              (if hp then do let p ← Slice.index_usize p2 i; ok p.gap else ok 0#usize) := by
            cases hp
            · rfl
            · exact hgap_eq
          rw [h1]
      · simp [hilt]
    · simp [hok]

private theorem initial_widths_congr {p1 p2 : Slice row.Part}
    (h : List.Forall₂ SameGeometry p1.val p2.val) :
    row.initial_widths p1 = row.initial_widths p2 := by
  have hlen : p1.val.length = p2.val.length := h.length_eq
  have hlen_u : Slice.len p1 = Slice.len p2 := usize_eq hlen
  unfold row.initial_widths row.initial_widths_loop
  congr 1; funext x; rcases x with ⟨out, i⟩
  unfold row.initial_widths_loop.body; dsimp only; rw [hlen_u]
  split
  · rename_i hilt
    have hi1 : i.val < p1.val.length := by scalar_tac
    have hsg := forall2_getElem h i.val hi1 (by omega)
    rw [slice_index_ok p1 i hi1, slice_index_ok p2 i (by omega)]
    simp [slot_width_congr hsg]
  · rfl

private theorem pick_victim_congr {p1 p2 : Slice row.Part}
    (h : List.Forall₂ SameGeometry p1.val p2.val) (widths : Slice (Option Usize)) :
    row.pick_victim p1 widths = row.pick_victim p2 widths := by
  have hlen : p1.val.length = p2.val.length := h.length_eq
  have hlen_u : Slice.len p1 = Slice.len p2 := usize_eq hlen
  unfold row.pick_victim; dsimp only; rw [hlen_u]
  split
  · rfl
  · unfold row.pick_victim_loop
    congr 1; funext x; rcases x with ⟨best, br, i⟩
    unfold row.pick_victim_loop.body; dsimp only
    split
    · rename_i hilt
      have hi1 : i.val < p1.val.length := by scalar_tac
      have hsg := forall2_getElem h i.val hi1 (by omega)
      rw [slice_index_ok p1 i hi1, slice_index_ok p2 i (by omega)]
      simp [can_give_way_congr hsg, hsg.2.2.2.2.1]
    · rfl

private theorem step_victim_congr (width : Usize) {p1 p2 : Slice row.Part}
    (h : List.Forall₂ SameGeometry p1.val p2.val) (widths : Slice (Option Usize)) (v : Usize) :
    row.step_victim width p1 widths v = row.step_victim width p2 widths v := by
  have hlen : p1.val.length = p2.val.length := h.length_eq
  have hlen_u : Slice.len p1 = Slice.len p2 := usize_eq hlen
  unfold row.step_victim; dsimp only; rw [hlen_u]
  split
  · rfl
  · rename_i hlt
    split
    · rfl
    · have hv1 : v.val < p1.val.length := by scalar_tac
      have hsg := forall2_getElem h v.val hv1 (by omega)
      rw [slice_index_ok p1 v hv1, slice_index_ok p2 v (by omega)]
      simp only [Std.bind_ok]
      congr 1; funext cur; cases cur with
      | none => rfl
      | some w =>
        dsimp only
        rw [min_width_congr hsg, hsg.2.2.2.1]
        congr 1; funext mw
        simp only [measure_congr width h]

private theorem emit_spans_congr (width : Usize) {p1 p2 : Slice row.Part}
    (h : List.Forall₂ SameGeometry p1.val p2.val) (widths : Slice (Option Usize)) (used : Usize) :
    row.emit_spans width p1 widths used = row.emit_spans width p2 widths used := by
  have hlen : p1.val.length = p2.val.length := h.length_eq
  have hlen_u : Slice.len p1 = Slice.len p2 := usize_eq hlen
  unfold row.emit_spans
  congr 1; funext slack
  unfold row.emit_spans_loop
  congr 1; funext x; rcases x with ⟨out, cur, hp, grew, i⟩
  unfold row.emit_spans_loop.body; dsimp only; rw [hlen_u]
  split
  · rename_i hilt
    have hi1 : i.val < p1.val.length := by scalar_tac
    have hsg := forall2_getElem h i.val hi1 (by omega)
    have hgap_eq : (do let p ← Slice.index_usize p1 i; ok p.gap) =
        (do let p ← Slice.index_usize p2 i; ok p.gap) := by
      rw [slice_index_ok p1 i hi1, slice_index_ok p2 i (by omega)]; simp [hsg.2.2.1]
    split
    · congr 1; congr 1; funext o; cases o with
      | none => rfl
      | some _ =>
        dsimp only
        have h1 : (if hp then do let p ← Slice.index_usize p1 i; ok p.gap else ok 0#usize) =
            (if hp then do let p ← Slice.index_usize p2 i; ok p.gap else ok 0#usize) := by
          cases hp
          · rfl
          · exact hgap_eq
        rw [h1]; congr 1; funext g; congr 1; funext rem1; congr 1; funext start; congr 1
        cases grew
        · simp only [Bool.false_eq_true, ↓reduceIte]
          rw [slice_index_ok p1 i hi1, slice_index_ok p2 i (by omega)]
          simp only [Std.bind_ok, hsg.2.2.2.1]
        · rfl
    · rfl
  · rfl

private theorem fallback_stays_congr (width : Usize) {p1 p2 : Slice row.Part}
    (h : List.Forall₂ SameGeometry p1.val p2.val) :
    row.fallback_stays width p1 = row.fallback_stays width p2 := by
  have hlen : p1.val.length = p2.val.length := h.length_eq
  have hlen_u : Slice.len p1 = Slice.len p2 := usize_eq hlen
  unfold row.fallback_stays row.fallback_stays_loop
  congr 1; funext x; rcases x with ⟨out, cur, hp, i⟩
  unfold row.fallback_stays_loop.body; dsimp only; rw [hlen_u]
  split
  · rename_i hilt
    have hi1 : i.val < p1.val.length := by scalar_tac
    have hsg := forall2_getElem h i.val hi1 (by omega)
    rw [slice_index_ok p1 i hi1, slice_index_ok p2 i (by omega)]
    simp [hsg.2.2.2.2.2, hsg.2.2.1, hsg.2.2.2.1, min_width_congr hsg, slot_width_congr hsg]
  · rfl

/-- 6. `place_still`: changing `want` inside a part's `reserve` (preserving
`SameGeometry`) yields the exact same placement, moving no start. -/
theorem place_still (width : Usize) (parts1 parts2 : Slice row.Part)
    (h : List.Forall₂ SameGeometry parts1.val parts2.val) :
    row.place width parts1 = row.place width parts2 := by
  unfold row.place
  rw [initial_widths_congr h]
  congr 1; funext ws
  have hloop : row.place_loop width parts1 ws false none = row.place_loop width parts2 ws false none := by
    unfold row.place_loop
    congr 1; funext x; rcases x with ⟨w, d, f⟩
    unfold row.place_loop.body; dsimp only
    split
    · rfl
    · rw [measure_congr width h]
      congr 1; funext o; cases o with
      | some _ => rfl
      | none =>
        dsimp only
        rw [pick_victim_congr h]
        congr 1; funext pv; cases pv with
        | none => rfl
        | some _ => dsimp only; rw [step_victim_congr width h]
  rw [hloop]
  congr 1; funext ⟨ws1, found⟩
  cases found
  · exact fallback_stays_congr width h
  · exact emit_spans_congr width h _ _

end Cells.Row
