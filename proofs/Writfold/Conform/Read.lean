import Calculus.Read
import Extracted.WritfoldCore.Native.Read
import Writfold.Conform.Query
import Writfold.Conform.Site
import Writfold.Conform.GuardMet
import Writfold.Bytes

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def contractOf (c : native.read.Contract) : Calculus.Native.Contract :=
  ⟨factTri c.invocation, factTri c.closure, factTri c.package, factTri c.profile,
   factTri c.attempt, factTri c.subject, factTri c.request, factTri c.reply,
   factTri c.input_shape, factTri c.output_shape⟩

/-- The translated array is precisely the required inventory, not a caller's list. -/
theorem contract_implements (c : native.read.Contract) :
    native.read.contract c ⦃ f => factTri f = Calculus.Native.contract (contractOf c) ⦄ := by
  simp only [native.read.contract, lift]
  step with matched_implements as ⟨f, hf⟩
  exact hf

def stopOf : native.read.Stop → Calculus.Native.Stop
  | .Eof => .eof
  | .Lines => .lines
  | .Bytes => .bytes

def spanOf (s : native.read.Range) : Calculus.Native.Span :=
  ⟨s.begin.val, s.end.val, stopOf s.stop⟩

/-- Compare the actual source substring, including the empty interval.
Discharge both bounds of the extracted slice indexing operation. -/
theorem extent_implements (source : Slice U8) (w : native.read.Range)
    (reported : Option native.read.Range) (size : Usize) (text : Slice U8) :
    native.read.extent source w reported size text ⦃ ok =>
      ok = Calculus.Native.extent source.val (spanOf w) (reported.map spanOf) size.val text.val ⦄ := by
  unfold native.read.extent
  cases reported with
  | none => simp [Calculus.Native.extent]
  | some r =>
    rcases w with ⟨b, e, stop⟩
    rcases r with ⟨b', e', stop'⟩
    simp only [Calculus.Native.extent, spanOf, Option.map_some, Option.some.injEq,
      Calculus.Native.Span.mk.injEq, bne_iff_ne]
    split
    · simp [show size.val ≠ source.val.length by scalar_tac]
    split
    · simp [show ¬ b.val ≤ e.val by scalar_tac]
    split
    · simp [show ¬ e.val ≤ size.val by scalar_tac]
    split
    · simp [show b'.val ≠ b.val by scalar_tac]
    split
    · simp [show e'.val ≠ e.val by scalar_tac]
    have hsize : size.val = source.val.length := by scalar_tac
    have hbeg : b'.val = b.val := by scalar_tac
    have hend : e'.val = e.val := by scalar_tac
    have hle : b.val ≤ e.val := by scalar_tac
    have hlen : e.val ≤ source.val.length := by scalar_tac
    cases stop <;> cases stop' <;> simp [stopOf, hsize, hbeg, hend, hle, hlen]
    all_goals
      step as ⟨s, hs, _⟩
      apply WP.spec_mono (Core.same_spec _ _)
      intro ok hok
      rw [Bool.eq_iff_iff, decide_eq_true_eq, hok, hs]
      rfl

end Writfold.Core.Conform
