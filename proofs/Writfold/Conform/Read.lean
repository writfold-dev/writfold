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

def authorityOf (a : native.read.Authority) : Calculus.Native.Authority :=
  ⟨factTri a.live, factTri a.decoded, factTri a.granted, factTri a.covered,
   factTri a.contained, factTri a.active, basisOf a.delivery, basisOf a.rules⟩

/-- Direct admission composes the existing closed sites and strictest decision. -/
theorem read_admit_implements (a : native.read.Authority) (call approval : Option Usize) :
    native.read.admit a call approval ⦃ d =>
      decisionOf d = Calculus.Native.admit (authorityOf a) call approval ⦄ := by
  cases call with
  | none => simp [native.read.admit, decisionOf, Calculus.Native.admit]
  | some key =>
    simp only [native.read.admit, lift, Calculus.Native.admit]
    step with Core.Guard.all_met_spec as ⟨b, hb⟩
    have eq : b = (Calculus.Tri.all [factTri a.live, factTri a.decoded, factTri a.granted,
        factTri a.covered, factTri a.contained, factTri a.active]).admits := by
      rw [Bool.eq_iff_iff, hb, Calculus.Tri.admits_iff, Calculus.Tri.all_eq_yes]
      have met (f : guard.Fact) : factTri f = .yes ↔ f = .Met := by cases f <;> simp [factTri]
      simp [Array.to_slice, Array.make, met]
    simp only [authorityOf, ← eq]
    split
    · step with site_decide_implements as ⟨d, hd⟩
      step with site_decide_implements as ⟨r, hr⟩
      step with Core.Guard.combine_spec as ⟨v, hv⟩
      have hg : Calculus.Native.guards (authorityOf a) = decisionOf v := by
        have join : decisionOf (Core.Guard.combineOf d r) =
            Calculus.Decision.join (decisionOf d) (decisionOf r) := by cases d <;> cases r <;> rfl
        rw [hv, join, hd, hr]; rfl
      simp only [authorityOf] at hg
      simp only [hg]
      cases v <;> cases approval <;> simp [decisionOf]
      split <;> simp
    · simp [decisionOf]

end Writfold.Core.Conform
