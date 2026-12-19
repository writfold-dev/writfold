import Calculus.Cover
import Extracted.WritfoldCore.Native.Receipt
import Writfold.Conform.Read

/-!
# What a direct read's result may claim (#468)

`native::receipt::{cover, saw}` implement `Calculus.Cover` for every
source, range, report and size. The trailer's text is rendered by the host
from these answers (tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def coverOf : native.receipt.Cover → Calculus.Cover.Cover
  | .Whole => .whole
  | .Partial n => .part n.val
  | .Unknown => .unknown

theorem cover_implements (source : Slice U8) (w : native.read.Range)
    (reported : Option native.read.Range) (size : Usize) (text : Slice U8) :
    native.receipt.cover source w reported size text ⦃ c =>
      coverOf c = Calculus.Cover.cover source.val (spanOf w) (reported.map spanOf) size.val
        text.val ⦄ := by
  unfold native.receipt.cover
  step with extent_implements as ⟨b, hb⟩
  cases b
  · simp [WP.spec_ok, coverOf, Calculus.Cover.cover, ← hb]
  · have ⟨_, hs, h1, h2, _, _⟩ := (Calculus.Native.extent_iff _ _ _ _ _).mp hb.symm
    simp only [Calculus.Cover.cover, ← hb, Bool.true_eq_false, ite_false]
    simp only [spanOf] at h1 h2 hs
    have hsz : w.end.val ≤ size.val := by omega
    simp only [ite_true]
    split
    · rename_i h0
      have h0' : w.begin.val = 0 := by rw [h0]; rfl
      split
      · rename_i he
        have he' : w.end.val = size.val := by rw [he]
        simp [WP.spec_ok, coverOf, spanOf, h0', he']
      · rename_i he
        step as ⟨d, hd⟩
        step as ⟨l, hl⟩
        have : ¬ (w.end.val = size.val) := fun h => he (UScalar.eq_of_val_eq h)
        simp [WP.spec_ok, coverOf, spanOf, h0', this, hl, hd]
    · rename_i h0
      step as ⟨d, hd⟩
      step as ⟨l, hl⟩
      have : ¬ (w.begin.val = 0) := fun h => h0 (UScalar.eq_of_val_eq (by simpa using h))
      simp [WP.spec_ok, coverOf, spanOf, this, hl, hd]

theorem saw_implements (c : native.receipt.Cover) (recorded whole : Bool) :
    native.receipt.saw c recorded whole ⦃ b =>
      b = Calculus.Cover.saw (coverOf c) recorded whole ⦄ := by
  cases recorded <;> cases c <;> simp [native.receipt.saw, Calculus.Cover.saw, coverOf]

def skippedOf (s : native.receipt.Skipped) : Calculus.Cover.Skipped :=
  ⟨s.too_large.val, s.not_text.val, s.unreadable.val, s.ignored.val⟩

def searchFoundOf : native.receipt.Found → Calculus.Cover.Found
  | .Complete => .sound
  | .Partial => .gaps

theorem search_cover_implements (s : native.receipt.Skipped) (cut : U64) :
    native.receipt.search_cover s cut ⦃ f =>
      searchFoundOf f = Calculus.Cover.searchCover (skippedOf s) cut.val ⦄ := by
  unfold native.receipt.search_cover Calculus.Cover.searchCover
  simp only [skippedOf]
  by_cases h : s.too_large = 0#u64 ∧ s.not_text = 0#u64 ∧ s.unreadable = 0#u64 ∧
      s.ignored = 0#u64 ∧ cut = 0#u64
  · obtain ⟨h1, h2, h3, h4, h5⟩ := h
    simp [WP.spec_ok, searchFoundOf, h1, h2, h3, h4, h5]
  · have : ¬ (s.too_large.val = 0 ∧ s.not_text.val = 0 ∧ s.unreadable.val = 0 ∧
        s.ignored.val = 0 ∧ cut.val = 0) := by
      rintro ⟨h1, h2, h3, h4, h5⟩
      exact h ⟨UScalar.eq_of_val_eq h1, UScalar.eq_of_val_eq h2, UScalar.eq_of_val_eq h3,
        UScalar.eq_of_val_eq h4, UScalar.eq_of_val_eq h5⟩
    simp only [this, ite_false]
    simp only [not_and_or] at h
    rcases h with h | h | h | h | h <;> simp [WP.spec_ok, searchFoundOf, h]

theorem search_saw_implements (f : native.receipt.Found) (recorded whole : Bool) :
    native.receipt.search_saw f recorded whole ⦃ b =>
      b = Calculus.Cover.searchSaw (searchFoundOf f) recorded whole ⦄ := by
  simp [native.receipt.search_saw, Calculus.Cover.searchSaw]

def endOf : native.receipt.End → Calculus.Cover.End
  | .Settled => .settled
  | .Unsettled => .unsettled
  | .Held => .held
  | .Interrupted => .interrupted
  | .Spent => .spent
  | .Stopped => .stopped

def reportOf : native.receipt.Standing → Calculus.Cover.Standing
  | .Complete => .complete
  | .Unknown => .unknown

theorem report_implements (e : native.receipt.End) :
    native.receipt.report e ⦃ s => reportOf s = Calculus.Cover.report (endOf e) ⦄ := by
  cases e <;> simp [native.receipt.report, Calculus.Cover.report, endOf, reportOf, WP.spec_ok]

def keptOf : native.receipt.Kept → Calculus.Cover.Kept
  | .Whole => .whole
  | .Partial n => .part n.val

theorem report_cut_implements (total fit : U64) :
    native.receipt.report_cut total fit ⦃ k =>
      keptOf k = Calculus.Cover.reportCut total.val fit.val ⦄ := by
  unfold native.receipt.report_cut Calculus.Cover.reportCut
  split
  · rename_i h
    have : total.val ≤ fit.val := by scalar_tac
    simp [WP.spec_ok, keptOf, this]
  · rename_i h
    have hn : ¬ total.val ≤ fit.val := by scalar_tac
    have hle : fit.val ≤ total.val := by scalar_tac
    step as ⟨i, hi⟩
    simp [WP.spec_ok, keptOf, hn, hi]

end Writfold.Core.Conform
