/-!
# A place in the transcript: the draft laws

Draft for the RFC beside this file. Core Lean only. It checks alone and
is called by nothing.

Two decisions, each a total function of what it is given:

1. `clip`, `drawn`, `diff`: what reaches the terminal stays in its
   rectangle, and a frame is the last one with the changed cells put.
2. `locate` and `copy`: a place in the transcript is a block and an
   offset in its text, never a row; what is copied is that text.

Left out: how a text is cut into rows (the wrap of the layout kernel,
which owes `cut_joins`' premise: the lengths of its rows sum to the
text), and how many cells a terminal gives a glyph (a table and a probe,
tested against terminals).
-/

namespace Calculus.Place

/-! ## 1. What reaches the terminal -/

/-- A glyph and the cells the terminal gives it. -/
structure Glyph where
  code : Nat
  wide : Nat
  deriving DecidableEq, Repr

def cells : List Glyph → Nat
  | [] => 0
  | g :: gs => g.wide + cells gs

/-- The glyphs that fit `w` cells, whole. -/
def clip : Nat → List Glyph → List Glyph
  | _, [] => []
  | w, g :: gs => if g.wide ≤ w then g :: clip (w - g.wide) gs else []

/-- Nothing is drawn past the width. -/
theorem clip_cells (w : Nat) (gs : List Glyph) : cells (clip w gs) ≤ w := by
  induction gs generalizing w with
  | nil => simp [clip, cells]
  | cons g gs ih =>
    unfold clip
    by_cases h : g.wide ≤ w
    · simp only [h, ite_true, cells]
      have := ih (w - g.wide)
      omega
    · simp [h, cells]

/-- What is drawn is the beginning of what was given: no glyph is cut in
half and none is put in another's place. -/
theorem clip_is_a_beginning (w : Nat) (gs : List Glyph) : ∃ rest, clip w gs ++ rest = gs := by
  induction gs generalizing w with
  | nil => exact ⟨[], by simp [clip]⟩
  | cons g gs ih =>
    unfold clip
    by_cases h : g.wide ≤ w
    · obtain ⟨rest, hr⟩ := ih (w - g.wide)
      exact ⟨rest, by simp [h, hr]⟩
    · exact ⟨g :: gs, by simp [h]⟩

/-- A row that fits is drawn whole, its last column too. -/
theorem clip_fits (w : Nat) (gs : List Glyph) (h : cells gs ≤ w) : clip w gs = gs := by
  induction gs generalizing w with
  | nil => simp [clip]
  | cons g gs ih =>
    simp only [cells] at h
    unfold clip
    have hg : g.wide ≤ w := by omega
    simp only [hg, ite_true]
    rw [ih (w - g.wide) (by omega)]

structure Rect where
  top : Nat
  left : Nat
  h : Nat
  w : Nat
  deriving Repr

def Rect.holds (r : Rect) (y x : Nat) : Prop :=
  r.top ≤ y ∧ y < r.top + r.h ∧ r.left ≤ x ∧ x < r.left + r.w

/-- A cell as the terminal holds it: what is drawn and how. -/
structure Cell where
  glyph : Nat
  style : Nat
  deriving DecidableEq, Repr

abbrev Screen := Nat → Nat → Cell

/-- The cell a part gives for a place of the screen, if it gives one. -/
def drawn (r : Rect) (rows : List (List Cell)) (y x : Nat) : Option Cell :=
  if r.top ≤ y ∧ r.left ≤ x then
    ((rows.take r.h)[y - r.top]?).bind fun row => (row.take r.w)[x - r.left]?
  else none

/-- A part's rows put on the screen at its rectangle. -/
def paint (r : Rect) (rows : List (List Cell)) (s : Screen) : Screen := fun y x =>
  (drawn r rows y x).getD (s y x)

/-- Nothing is drawn outside its rectangle, whatever rows a part gives. -/
theorem drawn_inside {r : Rect} {rows : List (List Cell)} {y x : Nat} {c : Cell}
    (h : drawn r rows y x = some c) : r.holds y x := by
  unfold drawn at h
  by_cases hc : r.top ≤ y ∧ r.left ≤ x
  · simp only [hc, and_self, ite_true, Option.bind_eq_some_iff] at h
    obtain ⟨row, hrow, hcell⟩ := h
    have hy := (List.getElem?_eq_some_iff.mp hrow).1
    have hx := (List.getElem?_eq_some_iff.mp hcell).1
    simp only [List.length_take] at hy hx
    exact ⟨hc.1, by omega, hc.2, by omega⟩
  · simp [hc] at h

theorem paint_outside {r : Rect} {rows : List (List Cell)} {s : Screen} {y x : Nat}
    (h : ¬ r.holds y x) : paint r rows s y x = s y x := by
  unfold paint
  cases hg : drawn r rows y x with
  | none => rfl
  | some c => exact absurd (drawn_inside hg) h

/-- The cells of a row that changed, with what they hold now. -/
def diff (old new : Nat → Cell) (x : Nat) : Option Cell :=
  if old x = new x then none else some (new x)

def patch (d : Nat → Option Cell) (old : Nat → Cell) (x : Nat) : Cell :=
  (d x).getD (old x)

/-- The frame before with the changes put is the frame. -/
theorem patch_diff (old new : Nat → Cell) : patch (diff old new) old = new := by
  funext x
  unfold patch diff
  by_cases h : old x = new x <;> simp [h]

/-- A frame that changed nothing writes nothing. -/
theorem diff_same (s : Nat → Cell) (x : Nat) : diff s s x = none := by
  simp [diff]

/-- Every cell that is written differs from the one that stood there, in
its glyph or in its style. -/
theorem diff_is_a_change {old new : Nat → Cell} {x : Nat} {c : Cell}
    (h : diff old new x = some c) : c = new x ∧ c ≠ old x := by
  unfold diff at h
  by_cases he : old x = new x
  · simp [he] at h
  · simp only [he, ite_false, Option.some.injEq] at h
    exact ⟨h.symm, by rw [← h]; exact fun hc => he hc.symm⟩

/-! ## 2. A place in the transcript -/

def total : List Nat → Nat
  | [] => 0
  | h :: hs => h + total hs

/-- The rows before part `i`. -/
def before (hs : List Nat) (i : Nat) : Nat := total (hs.take i)

/-- Which part holds place `r`, and where in it. With the heights of the
blocks it turns a row of the transcript into a block and a row of it;
with the lengths of a block's rows it turns an offset in the block's text
into a row and a cell. -/
def locate : List Nat → Nat → Option (Nat × Nat)
  | [], _ => none
  | h :: hs, r =>
    if r < h then some (0, r)
    else (locate hs (r - h)).map fun p => (p.1 + 1, p.2)

/-- Every place before the end is in a part. -/
theorem locate_some (hs : List Nat) (r : Nat) (h : r < total hs) : (locate hs r).isSome := by
  induction hs generalizing r with
  | nil => simp [total] at h
  | cons a hs ih =>
    unfold locate
    by_cases hr : r < a
    · simp [hr]
    · simp only [hr, ite_false, Option.isSome_map]
      exact ih (r - a) (by simp only [total] at h; omega)

/-- The heights sum: the part that is found holds the place, and the rows
before it and the place in it give the place back. -/
theorem locate_sums {hs : List Nat} {r i k : Nat} (h : locate hs r = some (i, k)) :
    before hs i + k = r ∧ ∃ a, hs[i]? = some a ∧ k < a := by
  induction hs generalizing r i k with
  | nil => simp [locate] at h
  | cons a hs ih =>
    unfold locate at h
    by_cases hr : r < a
    · simp only [hr, ite_true, Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨hi, hk⟩ := h
      subst hi; subst hk
      exact ⟨by simp [before, total], a, by simp, hr⟩
    · simp only [hr, ite_false, Option.map_eq_some_iff] at h
      obtain ⟨p, hp, hpe⟩ := h
      obtain ⟨p1, p2⟩ := p
      simp only [Prod.mk.injEq] at hpe
      obtain ⟨hi, hk⟩ := hpe
      subst hi; subst hk
      obtain ⟨hsum, b, hb, hlt⟩ := ih hp
      refine ⟨?_, b, by simpa using hb, hlt⟩
      simp only [before, List.take_succ_cons, total] at hsum ⊢
      omega

/-- A place in a block's text is in a row of it however the text is cut
into rows: at every width. -/
theorem place_survives_the_width (rows rows' : List Nat) (off : Nat)
    (h : off < total rows) (same : total rows' = total rows) :
    (locate rows' off).isSome :=
  locate_some rows' off (by omega)

/-- A place in a block that grows stays: the text before it is the same
text. -/
theorem place_survives_growth {α : Type} (text more : List α) (off : Nat) (h : off < text.length) :
    (text ++ more)[off]? = text[off]? := by
  simp [List.getElem?_append_left h]

/-- A block that was replaced by a shorter one keeps the place at its end
at the latest. -/
def settleOff (len off : Nat) : Nat := min off len

theorem settle_in (len off : Nat) : settleOff len off ≤ len := by
  simp only [settleOff]; omega

theorem settle_same (len off : Nat) (h : off ≤ len) : settleOff len off = off := by
  simp only [settleOff]; omega

/-- What a selection copies: the text between its two places. It is given
the text and no rows, so no gutter, no padding and no cut of a row can be
in it. -/
def copy {α : Type} (text : List α) (a b : Nat) : List α := (text.drop a).take (b - a)

theorem copy_length {α : Type} (text : List α) (a b : Nat) (hab : a ≤ b) (hb : b ≤ text.length) :
    (copy text a b).length = b - a := by
  simp only [copy, List.length_take, List.length_drop]; omega

/-- A selection in a block that grows copies what it copied before. -/
theorem copy_survives_growth {α : Type} (text more : List α) (a b : Nat) (hab : a ≤ b)
    (hb : b ≤ text.length) : copy (text ++ more) a b = copy text a b := by
  unfold copy
  rw [List.drop_append_of_le_length (by omega)]
  rw [List.take_append_of_le_length (by simp only [List.length_drop]; omega)]

/-- A selection after its part's text changed: kept when the new text
begins with the old, else dropped. The same offsets in another text would
be other words. -/
def keepSel {α : Type} [DecidableEq α] (old new : List α) (a b : Nat) : Option (Nat × Nat) :=
  if new.take old.length = old then some (a, b) else none

/-- A selection that is kept copies what it copied. -/
theorem kept_selection_copies_the_same {α : Type} [DecidableEq α] (old new : List α)
    (a b a' b' : Nat) (hab : a ≤ b) (hb : b ≤ old.length)
    (h : keepSel old new a b = some (a', b')) : copy new a' b' = copy old a b := by
  unfold keepSel at h
  by_cases hp : new.take old.length = old
  · simp only [hp, ite_true, Option.some.injEq, Prod.mk.injEq] at h
    have hn := List.take_append_drop old.length new
    rw [hp] at hn
    rw [← h.1, ← h.2, ← hn]
    exact copy_survives_growth old _ a b hab hb
  · simp [hp] at h

/-- Any other change of the text drops it. -/
theorem changed_text_drops_the_selection {α : Type} [DecidableEq α] (old new : List α)
    (a b : Nat) (h : new.take old.length ≠ old) : keepSel old new a b = none := by
  simp [keepSel, h]

/-- The rows of a text cut at the given lengths. -/
def cut {α : Type} : List Nat → List α → List (List α)
  | [], _ => []
  | n :: ns, t => t.take n :: cut ns (t.drop n)

/-- Rows lose nothing: joined they are the text. So the rows on the screen
and the text that is copied are the same letters at every width. -/
theorem cut_joins {α : Type} (ns : List Nat) (t : List α) (h : total ns = t.length) :
    (cut ns t).flatten = t := by
  induction ns generalizing t with
  | nil =>
    simp only [total] at h
    simp [cut, List.eq_nil_of_length_eq_zero h.symm]
  | cons n ns ih =>
    simp only [total] at h
    simp only [cut, List.flatten_cons]
    rw [ih (t.drop n) (by simp only [List.length_drop]; omega)]
    exact List.take_append_drop n t

/-! ## Instances -/

example : clip 3 [⟨1, 1⟩, ⟨2, 2⟩, ⟨3, 2⟩] = [⟨1, 1⟩, ⟨2, 2⟩] := by decide
example : clip 2 [⟨1, 1⟩, ⟨2, 2⟩, ⟨3, 1⟩] = [⟨1, 1⟩] := by decide
def corner : Rect := { top := 1, left := 1, h := 1, w := 2 }
def sheet : List (List Cell) := [[⟨1, 0⟩, ⟨2, 0⟩, ⟨3, 0⟩], [⟨4, 0⟩]]
example : drawn corner sheet 1 2 = some ⟨2, 0⟩ := by decide
example : drawn corner sheet 1 3 = none := by decide
example : drawn corner sheet 2 1 = none := by decide
example : diff (fun _ => ⟨1, 0⟩) (fun _ => ⟨1, 7⟩) 0 = some ⟨1, 7⟩ := by decide
example : diff (fun _ => ⟨1, 0⟩) (fun _ => ⟨1, 0⟩) 0 = none := by decide
example : settleOff 3 9 = 3 := by decide
example : locate [3, 1, 4] 3 = some (1, 0) := by decide
example : locate [3, 1, 4] 7 = some (2, 3) := by decide
example : locate [3, 1, 4] 8 = none := by decide
example : copy [1, 2, 3, 4, 5] 1 3 = [2, 3] := by decide
example : cut [2, 2, 1] [1, 2, 3, 4, 5] = [[1, 2], [3, 4], [5]] := by decide
example : keepSel [1, 2] [1, 2, 3] 0 2 = some (0, 2) := by decide
example : keepSel [1, 2, 3] [9, 2, 3] 0 2 = none := by decide
example : settleOff 9 3 = 3 := by decide

end Calculus.Place
