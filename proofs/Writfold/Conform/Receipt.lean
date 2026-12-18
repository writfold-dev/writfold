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

end Writfold.Core.Conform
