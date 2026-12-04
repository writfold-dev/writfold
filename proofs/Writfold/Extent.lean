import Extracted.WritfoldCore.Extent
import Extracted.WritfoldCore.Extent.Types
import Writfold.Bytes
import Calculus.Extent

/-!
# What a remembered event covered of its subject (#371, #387)

Theorems over the Aeneas translation of `writfold_core::extent`
(`docs/rfcs/2026-12-04-read-extent.md`).

- `coverage_spec`: one read's coverage, for every input (`tableOf`);
  `untold_never_whole` (no counts is never whole) and
  `whole_iff_all_lines` (whole exactly when every line was returned from
  the first, or the file has none).
- `fits_spec`, `extend_spec`: a read lies in a file of `total` lines; one
  more read extends the reach as `Calculus.Span.extend` does.
- `chain_spec`: reads in order are `chainOf` (`Untold` for none, `Part`
  when one does not fit the file the first names, else `Whole` exactly
  when `Calculus.reach` of their spans is the file's length);
  `chain_sound` (under `Whole`, every line was returned by some read),
  `chain_one_is_coverage` (one read is the chain of one) and `chain_gap`
  (a read past the line after the reach leaves the result as it was).
- `read_witness_spec`: a remembered read is a witness exactly when both
  digests were read and are identical and, when the whole is asked, its
  coverage is `Whole`; `read_unread_never_current`,
  `read_witness_plain_unchanged`, `whole_asked_needs_whole`.
- `told_spec`: a shell line witnesses a pattern exactly when a told
  command is named (`Calculus.lineWitness`); `cut_last_never_told`.

Each named theorem unfolds the function it is about, so a mutant of that
function breaks the theorem itself (`proofs/mutants.py`).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Extent

/-! ## Saturating arithmetic -/

theorem sat_sub_val (a b : U64) : (core.num.U64.saturating_sub a b).val = a.val - b.val := by
  simp only [core.num.U64.saturating_sub, UScalar.saturating_sub, UScalar.val]
  have ha := a.hBounds
  simp only [Nat.zero_max]
  rw [BitVec.toNat_ofNat]
  apply Nat.mod_eq_of_lt
  have : a.val < 2 ^ 64 := by scalar_tac
  simp only [UScalar.val] at this
  omega

theorem sat_add_val (a b : U64) (h : a.val + b.val < 2 ^ 64) :
    (core.num.U64.saturating_add a b).val = a.val + b.val := by
  simp only [core.num.U64.saturating_add, UScalar.saturating_add, UScalar.val]
  rw [BitVec.toNat_ofNat]
  have hm : UScalar.max UScalarTy.U64 = 2 ^ 64 - 1 := by
    simp [U64.max, U64.numBits]
  simp only [UScalar.val] at h
  rw [hm, Nat.min_eq_right (by omega)]
  exact Nat.mod_eq_of_lt (by simpa using h)

theorem sat_usize_sub_val (a b : Usize) :
    (core.num.Usize.saturating_sub a b).val = a.val - b.val := by
  simp only [core.num.Usize.saturating_sub, UScalar.saturating_sub, UScalar.val]
  simp only [Nat.zero_max]
  rw [BitVec.toNat_ofNat]
  apply Nat.mod_eq_of_lt
  have : a.val < 2 ^ UScalarTy.Usize.numBits := by scalar_tac
  simp only [UScalar.val] at this
  omega

/-! ## One read -/

/-- One read's coverage, as a table. -/
def tableOf : Option extent.Lines → extent.Coverage
  | none => .Untold
  | some l =>
    if l.returned.val = l.total.val ∧ (l.total.val = 0 ∨ l.first.val = 1) then .Whole else .Part

/-- One read's coverage, for every input. -/
theorem coverage_spec (o : Option extent.Lines) :
    extent.coverage o ⦃ c => c = tableOf o ⦄ := by
  unfold extent.coverage
  cases o with
  | none => simp [tableOf]
  | some l =>
    simp only [tableOf]
    split
    · rename_i h1
      have e1 : l.returned.val = l.total.val := by scalar_tac
      split
      · rename_i h2
        have e2 : l.total.val = 0 := by scalar_tac
        simp [e1, e2]
      · rename_i h2
        have e2 : l.total.val ≠ 0 := by scalar_tac
        split
        · rename_i h3
          have e3 : l.first.val = 1 := by scalar_tac
          simp [e1, e3]
        · rename_i h3
          have e3 : l.first.val ≠ 1 := by scalar_tac
          simp [e1, e2, e3]
    · rename_i h1
      have e1 : l.returned.val ≠ l.total.val := by scalar_tac
      simp [e1]

/-- `coverage` never fails, for any input. -/
theorem coverage_total (o : Option extent.Lines) : extent.coverage o ⦃ _ => True ⦄ :=
  WP.spec_mono (coverage_spec o) (fun _ _ => trivial)

/-- A read whose counts were not reported is never whole. -/
theorem untold_never_whole : extent.coverage none ⦃ c => c ≠ .Whole ⦄ := by
  unfold extent.coverage
  simp

/-- A read is whole exactly when it returned every line from the first, or
the file has none. -/
theorem whole_iff_all_lines (l : extent.Lines) :
    extent.coverage (some l) ⦃ c => c = .Whole ↔
      l.returned.val = l.total.val ∧ (l.total.val = 0 ∨ l.first.val = 1) ⦄ := by
  unfold extent.coverage
  simp only
  split
  · rename_i h1
    have e1 : l.returned.val = l.total.val := by scalar_tac
    split
    · simp [e1]; scalar_tac
    · split
      · simp [e1]; scalar_tac
      · rename_i h2 h3
        have e2 : l.total.val ≠ 0 := by scalar_tac
        have e3 : l.first.val ≠ 1 := by scalar_tac
        simp [e2, e3]
  · rename_i h1
    have e1 : l.returned.val ≠ l.total.val := by scalar_tac
    simp [e1]

/-! ## Reads in order -/

/-- The lines one read returned, as the calculus counts them. -/
def spanOf (l : extent.Lines) : Calculus.Span := ⟨l.first.val, l.returned.val⟩

/-- A read is of a file of `total` lines and its lines lie in it. -/
def fitsB (total : Nat) (l : extent.Lines) : Bool :=
  decide (l.total.val = total ∧
    (l.returned.val = 0 ∨ (1 ≤ l.first.val ∧ l.first.val - 1 + l.returned.val ≤ total)))

/-- Reads in order, as a table: none is `Untold`; a read that does not fit
the file the first names makes `Part`; else `Whole` exactly when their
reach is the file's length. -/
def chainOf : List extent.Lines → extent.Coverage
  | [] => .Untold
  | l :: rest =>
    if (l :: rest).all (fitsB l.total.val) then
      if l.total.val ≤ Calculus.reach ((l :: rest).map spanOf) then .Whole else .Part
    else .Part

theorem fits_spec (l : extent.Lines) (total : U64) :
    extent.fits l total ⦃ b => b = fitsB total.val l ⦄ := by
  unfold extent.fits
  simp only [fitsB]
  split
  · rename_i h
    have : l.total.val ≠ total.val := by scalar_tac
    simp [this]
  · rename_i h
    have ht : l.total.val = total.val := by scalar_tac
    split
    · rename_i h0
      have : l.returned.val = 0 := by scalar_tac
      simp [ht, this]
    · rename_i h0
      have hr0 : l.returned.val ≠ 0 := by scalar_tac
      split
      · rename_i h1
        split
        · rename_i h2
          simp only [lift, bind_ok]
          simp only [WP.spec_ok]
          have hf : 1 ≤ l.first.val := by scalar_tac
          have hr : l.returned.val ≤ total.val := by scalar_tac
          have key : (core.num.U64.saturating_sub l.first 1#u64 ≤
              core.num.U64.saturating_sub total l.returned) ↔
              l.first.val - 1 ≤ total.val - l.returned.val := by
            rw [UScalar.le_equiv, sat_sub_val, sat_sub_val]; simp
          rw [decide_eq_decide, key]
          omega
        · rename_i h2
          have : total.val < l.returned.val := by scalar_tac
          simp only [WP.spec_ok, Bool.false_eq, decide_eq_false_iff_not]
          omega
      · rename_i h1
        have : l.first.val = 0 := by scalar_tac
        simp only [WP.spec_ok, Bool.false_eq, decide_eq_false_iff_not]
        omega

theorem fits_total (l : extent.Lines) (total : U64) : extent.fits l total ⦃ _ => True ⦄ :=
  WP.spec_mono (fits_spec l total) (fun _ _ => trivial)

/-- One more read extends the reach as `Calculus.Span.extend` does, while
its last line is a number. -/
theorem extend_spec (r : U64) (l : extent.Lines) :
    extent.extend r l ⦃ x => l.first.val - 1 + l.returned.val < 2 ^ 64 →
      x.val = Calculus.Span.extend r.val (spanOf l) ⦄ := by
  unfold extent.extend
  simp only [spanOf, Calculus.Span.extend, lift, bind_ok]
  have one : (1#u64 : U64).val = 1 := by simp
  have hs := sat_sub_val l.first 1#u64
  rw [one] at hs
  split
  · have : l.returned.val = 0 := by scalar_tac
    simp only [WP.spec_ok]; intro _
    by_cases hc : 1 ≤ l.first.val ∧ l.first.val ≤ r.val + 1 <;> simp only [hc, and_self, ↓reduceIte] <;> omega
  · split
    · have : l.first.val = 0 := by scalar_tac
      simp only [WP.spec_ok]; intro _
      by_cases hc : 1 ≤ l.first.val ∧ l.first.val ≤ r.val + 1 <;> simp only [hc, and_self, ↓reduceIte] <;> omega
    · have hf : l.first.val ≠ 0 := by scalar_tac
      split
      · rename_i h2
        rw [gt_iff_lt, UScalar.lt_equiv, hs] at h2
        simp only [WP.spec_ok]; intro _
        by_cases hc : 1 ≤ l.first.val ∧ l.first.val ≤ r.val + 1 <;> simp only [hc, and_self, ↓reduceIte] <;> omega
      · rename_i h2
        rw [gt_iff_lt, UScalar.lt_equiv, hs, not_lt] at h2
        split
        · rename_i h3
          simp only [WP.spec_ok]; intro hb
          have ha := sat_add_val (core.num.U64.saturating_sub l.first 1#u64) l.returned
            (by rw [hs]; omega)
          rw [gt_iff_lt, UScalar.lt_equiv, ha, hs] at h3
          rw [ha, hs]
          by_cases hc : 1 ≤ l.first.val ∧ l.first.val ≤ r.val + 1 <;> simp only [hc, and_self, ↓reduceIte] <;> omega
        · rename_i h3
          simp only [WP.spec_ok]; intro hb
          have ha := sat_add_val (core.num.U64.saturating_sub l.first 1#u64) l.returned
            (by rw [hs]; omega)
          rw [gt_iff_lt, UScalar.lt_equiv, ha, hs, not_lt] at h3
          by_cases hc : 1 ≤ l.first.val ∧ l.first.val ≤ r.val + 1 <;> simp only [hc, and_self, ↓reduceIte] <;> omega

theorem extend_total (r : U64) (l : extent.Lines) : extent.extend r l ⦃ _ => True ⦄ :=
  WP.spec_mono (extend_spec r l) (fun _ _ => trivial)

/-- The loop of `chain`, as a table over the reads and the file's length. -/
def loopOf (total : Nat) (ls : List extent.Lines) : extent.Coverage :=
  if ls.all (fitsB total) then
    if total ≤ Calculus.reach (ls.map spanOf) then .Whole else .Part
  else .Part

theorem reach_take_succ (ls : List extent.Lines) (i : Nat) (h : i < ls.length) :
    Calculus.reach ((ls.take (i + 1)).map spanOf) =
      Calculus.Span.extend (Calculus.reach ((ls.take i).map spanOf)) (spanOf ls[i]) := by
  simp only [Calculus.reach, List.take_add_one, List.getElem?_eq_getElem h, Option.toList_some,
    List.map_append, List.map_cons, List.map_nil, List.foldl_append, List.foldl_cons,
    List.foldl_nil]

theorem fits_bound (total : Nat) (l : extent.Lines) (h : fitsB total l = true)
    (ht : total < 2 ^ 64) : l.first.val - 1 + l.returned.val < 2 ^ 64 := by
  simp only [fitsB, decide_eq_true_eq] at h
  have : l.first.val < 2 ^ 64 := by scalar_tac
  omega

theorem chain_loop_spec (reads : Slice extent.Lines) (total reach : U64) (i : Usize)
    (hi : i.val ≤ reads.val.length)
    (hfit : ∀ j (hj : j < i.val) (hj' : j < reads.val.length), fitsB total.val reads.val[j] = true)
    (hr : reach.val = Calculus.reach ((reads.val.take i.val).map spanOf)) :
    extent.chain_loop reads total reach i ⦃ c => c = loopOf total.val reads.val ⦄ := by
  unfold extent.chain_loop
  apply loop.spec_decr_nat (fun p : U64 × Usize => reads.val.length - p.2.val)
    (fun p : U64 × Usize => p.2.val ≤ reads.val.length ∧
      (∀ j (hj : j < p.2.val) (hj' : j < reads.val.length), fitsB total.val reads.val[j] = true) ∧
      p.1.val = Calculus.reach ((reads.val.take p.2.val).map spanOf))
  · intro ⟨reach, i⟩ ⟨hi, hfit, hr⟩
    dsimp only at hi hfit hr
    unfold extent.chain_loop.body
    dsimp only
    split
    · rename_i hlt
      have hlt' : i.val < reads.val.length := by scalar_tac
      step as ⟨ x, hx ⟩
      step with fits_spec as ⟨ b, hb ⟩
      split
      · rename_i hbt
        have hf : fitsB total.val x = true := by rw [← hb]; exact hbt
        step with extend_spec as ⟨ r1, hr1 ⟩
        step as ⟨ i', hi' ⟩
        have hx' : x = reads.val[i.val] := by simpa using hx
        have hext := hr1 (fits_bound total.val x hf (by scalar_tac))
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · intro j hj hj'
          by_cases hji : j < i.val
          · exact hfit j hji hj'
          · have : j = i.val := by scalar_tac
            subst this
            rw [← hx']; exact hf
        · have hi1 : i'.val = i.val + 1 := by scalar_tac
          rw [hext, hi1, reach_take_succ _ _ hlt', ← hr, hx']
      · rename_i hbt
        have hx' : x = reads.val[i.val] := by simpa using hx
        simp only [WP.spec_ok, loopOf]
        have hnot : ¬ reads.val.all (fitsB total.val) = true := by
          intro hall
          rw [List.all_eq_true] at hall
          apply hbt
          rw [hb, hx']
          exact hall _ (List.getElem_mem _)
        simp [hnot]
    · rename_i hge
      have hlen : i.val = reads.val.length := by scalar_tac
      have hall : reads.val.all (fitsB total.val) = true := by
        rw [List.all_eq_true]
        intro x hx
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hx
        exact hfit j (by omega) hj
      have hreach : reach.val = Calculus.reach (reads.val.map spanOf) := by
        rw [hr, hlen, List.take_length]
      simp only [loopOf, hall, ↓reduceIte]
      split
      · rename_i h
        have : total.val ≤ Calculus.reach (reads.val.map spanOf) := by
          rw [← hreach]; scalar_tac
        simp [this]
      · rename_i h
        have : ¬ total.val ≤ Calculus.reach (reads.val.map spanOf) := by
          rw [← hreach]; scalar_tac
        simp [this]
  · exact ⟨hi, hfit, hr⟩

/-- Reads in order, for every input. -/
theorem chain_spec (reads : Slice extent.Lines) :
    extent.chain reads ⦃ c => c = chainOf reads.val ⦄ := by
  unfold extent.chain
  step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
  split
  · rename_i h
    have : reads.val = [] := by
      have := he.mp h
      simpa using this
    simp [this, chainOf]
  · rename_i h
    have hne : reads.val ≠ [] := by
      intro h0; apply h; rw [he]; simp [h0]
    obtain ⟨l0, rest, hl⟩ := List.exists_cons_of_ne_nil hne
    step as ⟨ x, hx ⟩
    have hx0 : x = l0 := by simp [hl] at hx; exact hx
    apply WP.spec_mono (chain_loop_spec reads x.total 0#u64 0#usize (by simp)
      (by intro j hj; simp at hj) (by simp [Calculus.reach]))
    intro c hc
    rw [hc, hl, hx0]
    simp only [loopOf, chainOf]

/-- `chain` never fails, for any input. -/
theorem chain_total (reads : Slice extent.Lines) : extent.chain reads ⦃ _ => True ⦄ :=
  WP.spec_mono (chain_spec reads) (fun _ _ => trivial)

/-- Under `Whole`, every line of the file was returned by one of the reads,
taken in any order. -/
theorem chain_sound (reads : Slice extent.Lines) :
    extent.chain reads ⦃ c => c = .Whole → ∀ l ∈ reads.val, ∀ n, 1 ≤ n → n ≤ l.total.val →
      ∃ r ∈ reads.val, r.first.val ≤ n ∧ n < r.first.val + r.returned.val ⦄ := by
  apply WP.spec_mono (chain_spec reads)
  intro c hc hw l hl n h1 hn
  rw [hc] at hw
  cases hr : reads.val with
  | nil => simp [hr] at hl
  | cons l0 rest =>
    rw [hr] at hw hl
    simp only [chainOf] at hw
    split at hw
    · rename_i hall
      split at hw
      · rename_i hreach
        rw [List.all_eq_true] at hall
        have hl0 := hall l hl
        simp only [fitsB, decide_eq_true_eq] at hl0
        obtain ⟨s, hs, hsn⟩ := Calculus.reach_is_returned ((l0 :: rest).map spanOf) n h1 (by omega)
        obtain ⟨r, hrm, rfl⟩ := List.mem_map.mp hs
        exact ⟨r, hrm, hsn⟩
      · cases hw
    · cases hw

/-- One read is the chain of one, as tables. -/
theorem chainOf_one (l : extent.Lines) : chainOf [l] = tableOf (some l) := by
  have hf : l.first.val < 2 ^ 64 := by scalar_tac
  simp only [chainOf, tableOf, fitsB, List.all_cons, List.all_nil, Bool.and_true,
    Calculus.reach, List.map_cons, List.map_nil, List.foldl_cons, List.foldl_nil,
    Calculus.Span.extend, spanOf, decide_eq_true_eq, true_and]
  split_ifs <;> first | rfl | omega

/-- One read is the chain of one: `chain` of it is its `coverage`. -/
theorem chain_one_is_coverage (reads : Slice extent.Lines) (l : extent.Lines)
    (h : reads.val = [l]) : extent.chain reads ⦃ c => c = tableOf (some l) ⦄ := by
  apply WP.spec_mono (chain_spec reads)
  intro c hc
  rw [hc, h, chainOf_one]

/-- A read that starts past the line after the reach leaves the result as
it was without it. -/
theorem chain_gap (reads : Slice extent.Lines) (l0 r : extent.Lines) (rest : List extent.Lines)
    (h : reads.val = l0 :: rest ++ [r]) (hfit : fitsB l0.total.val r = true)
    (hgap : Calculus.reach ((l0 :: rest).map spanOf) + 1 < r.first.val) :
    extent.chain reads ⦃ c => c = chainOf (l0 :: rest) ⦄ := by
  apply WP.spec_mono (chain_spec reads)
  intro c hc
  rw [hc, h]
  have hr : Calculus.reach ((l0 :: (rest ++ [r])).map spanOf) =
      Calculus.reach ((l0 :: rest).map spanOf) := by
    have := Calculus.gap_adds_nothing ((l0 :: rest).map spanOf) (spanOf r) hgap
    simpa [List.map_append] using this
  simp only [List.cons_append, chainOf, hr, List.all_cons, List.all_append, List.all_cons,
    List.all_nil, hfit, Bool.and_true]
  rfl

/-! ## A remembered read's witness -/

/-- A remembered read is a witness exactly when both digests were read and
are identical and, when the whole file is asked for, its coverage is
`Whole`. -/
theorem read_witness_spec (a b : Slice U8) (c : extent.Coverage) (w : Bool) :
    extent.read_witness a b c w ⦃ x => x = true ↔
      a.val ≠ [] ∧ b.val ≠ [] ∧ a.val = b.val ∧ (w = true → c = .Whole) ⦄ := by
  unfold extent.read_witness
  step with core.slice.Slice.is_empty_spec as ⟨ e1, he1 ⟩
  split
  · rename_i h
    have : a.val = [] := by simpa [Slice.length, h] using he1.symm
    simp [this]
  · rename_i h
    have ha : a.val ≠ [] := by
      intro h0; apply h; rw [he1]; simp [Slice.length, h0]
    step with core.slice.Slice.is_empty_spec as ⟨ e2, he2 ⟩
    split
    · rename_i h2
      have : b.val = [] := by simpa [Slice.length, h2] using he2.symm
      simp [this]
    · rename_i h2
      have hb : b.val ≠ [] := by
        intro h0; apply h2; rw [he2]; simp [Slice.length, h0]
      step with same_spec as ⟨ sm, hsm ⟩
      split
      · rename_i h3
        have heq : a.val = b.val := hsm.mp h3
        cases w <;> cases c <;> simp [ha, hb, heq]
      · rename_i h3
        have hne : a.val ≠ b.val := fun e => h3 (hsm.mpr e)
        simp [hne]

theorem read_witness_total (a b : Slice U8) (c : extent.Coverage) (w : Bool) :
    extent.read_witness a b c w ⦃ _ => True ⦄ :=
  WP.spec_mono (read_witness_spec a b c w) (fun _ _ => trivial)

/-- A file that could not be read when its line was written, or cannot be
read now, is never current: the mirror of
`Calculus.record_unread_never_current`. -/
theorem read_unread_never_current (a b : Slice U8) (c : extent.Coverage) (w : Bool)
    (h : a.val = [] ∨ b.val = []) : extent.read_witness a b c w ⦃ x => x = false ⦄ := by
  unfold extent.read_witness
  step with core.slice.Slice.is_empty_spec as ⟨ e1, he1 ⟩
  split
  · simp
  · rename_i h1
    step with core.slice.Slice.is_empty_spec as ⟨ e2, he2 ⟩
    split
    · simp
    · rename_i h2
      exfalso
      rcases h with h | h
      · apply h1; rw [he1]; simp [Slice.length, h]
      · apply h2; rw [he2]; simp [Slice.length, h]

/-- Without the whole asked, the witness is the digest comparison alone:
every rule written before `whole` decides as before. -/
theorem read_witness_plain_unchanged (a b : Slice U8) (c : extent.Coverage) :
    extent.read_witness a b c false ⦃ x => x = true ↔ a.val ≠ [] ∧ a.val = b.val ⦄ := by
  unfold extent.read_witness
  step with core.slice.Slice.is_empty_spec as ⟨ e1, he1 ⟩
  split
  · rename_i h
    have : a.val = [] := by simpa [Slice.length, h] using he1.symm
    simp [this]
  · rename_i h
    have ha : a.val ≠ [] := by
      intro h0; apply h; rw [he1]; simp [Slice.length, h0]
    step with core.slice.Slice.is_empty_spec as ⟨ e2, he2 ⟩
    split
    · rename_i h2
      have hb : b.val = [] := by simpa [Slice.length, h2] using he2.symm
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_and]
      intro _ e; exact ha (e.trans hb)
    · step with same_spec as ⟨ sm, hsm ⟩
      split
      · rename_i h3
        have heq := hsm.mp h3
        have hb : b.val ≠ [] := heq ▸ ha
        simp [hb, heq]
      · rename_i h3
        have hne : a.val ≠ b.val := fun e => h3 (hsm.mpr e)
        simp [hne]

/-- With the whole asked, a read that is not `Whole` is never a witness. -/
theorem whole_asked_needs_whole (a b : Slice U8) (c : extent.Coverage) (h : c ≠ .Whole) :
    extent.read_witness a b c true ⦃ x => x = false ⦄ := by
  unfold extent.read_witness
  step with core.slice.Slice.is_empty_spec as ⟨ e1, he1 ⟩
  split
  · simp
  · step with core.slice.Slice.is_empty_spec as ⟨ e2, he2 ⟩
    split
    · simp
    · step with same_spec as ⟨ sm, hsm ⟩
      split
      · cases c <;> simp_all
      · simp

/-! ## A cut shell line -/

theorem told_loop_spec (hits : Slice Bool) (n i : Usize) (hn : n.val ≤ hits.val.length)
    (hi : i.val ≤ n.val)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < hits.val.length), hits.val[j] = false) :
    extent.told_loop hits n i ⦃ x => x = (hits.val.take n.val).any id ⦄ := by
  unfold extent.told_loop
  apply loop.spec_decr_nat (fun i : Usize => n.val - i.val)
    (fun i : Usize => i.val ≤ n.val ∧
      ∀ j (hj : j < i.val) (hj' : j < hits.val.length), hits.val[j] = false)
  · intro i ⟨hi, hprefix⟩
    unfold extent.told_loop.body
    split
    · rename_i hlt
      have hlt' : i.val < n.val := by scalar_tac
      step as ⟨ x, hx ⟩
      split
      · rename_i hbt
        simp only [WP.spec_ok]
        symm
        rw [List.any_eq_true]
        refine ⟨x, ?_, by simpa using hbt⟩
        rw [hx]
        exact List.mem_take_iff_getElem.mpr ⟨i.val, by simp; omega, rfl⟩
      · rename_i hbt
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this
          rw [← hx]; simpa using hbt
    · rename_i hge
      have hin : i.val = n.val := by scalar_tac
      simp only [WP.spec_ok]
      symm
      rw [Bool.eq_false_iff]
      intro hany
      rw [List.any_eq_true] at hany
      obtain ⟨y, hy, hyt⟩ := hany
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hy
      have hj2 : j < hits.val.length := by simp at hj; omega
      rw [List.getElem_take] at hyt
      have := hprefix j (by simp at hj; omega) hj2
      simp [this] at hyt
  · exact ⟨hi, hprefix⟩

/-- A shell line witnesses a pattern exactly when one of its told commands
is named: every command of a line that was not cut, all but the last of a
line that was (`Calculus.lineWitness`). -/
theorem told_spec (cut : Bool) (hits : Slice Bool) :
    extent.told cut hits ⦃ x => x = (Calculus.toldCommands cut hits.val).any id ⦄ := by
  unfold extent.told
  cases cut
  · simp only [Bool.false_eq_true, ↓reduceIte, bind_ok]
    apply WP.spec_mono (told_loop_spec hits (Slice.len hits) 0#usize (by simp) (by simp)
      (by intro j hj; simp at hj))
    intro x hx
    rw [hx]
    simp [Calculus.toldCommands, Slice.len]
  · simp only [↓reduceIte, bind_ok]
    have hn := sat_usize_sub_val (Slice.len hits) 1#usize
    apply WP.spec_mono (told_loop_spec hits _ 0#usize (by rw [hn]; simp [Slice.len]) (by simp)
      (by intro j hj; simp at hj))
    intro x hx
    rw [hx, hn]
    simp [Calculus.toldCommands, Slice.len, List.dropLast_eq_take]

theorem told_total (cut : Bool) (hits : Slice Bool) : extent.told cut hits ⦃ _ => True ⦄ :=
  WP.spec_mono (told_spec cut hits) (fun _ _ => trivial)

/-- The last command of a cut line is never a witness. -/
theorem cut_last_never_told (hits : Slice Bool) (hs : List Bool) (last : Bool)
    (h : hits.val = hs ++ [last]) : extent.told true hits ⦃ x => x = hs.any id ⦄ := by
  apply WP.spec_mono (told_spec true hits)
  intro x hx
  rw [hx, h]
  simp [Calculus.toldCommands]

end Writfold.Core.Extent
