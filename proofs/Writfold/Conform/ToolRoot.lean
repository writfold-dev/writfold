import Calculus.ToolRoot
import Extracted.WritfoldCore.Native.ToolRoot
import Writfold.Guard

/-!
# A folder the operator shows to commands (#956)

`native::tool_root` implements `Calculus.ToolRoot`'s four decisions on every
input.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def toolRootHeardOf : native.tool_root.Heard → Calculus.ToolRoot.Heard
  | .Nothing => .nothing
  | .Yes => .yes
  | .No => .no

theorem toolRootHeardOf_onto (h : Calculus.ToolRoot.Heard) : ∃ r, toolRootHeardOf r = h := by
  cases h
  exacts [⟨.Nothing, rfl⟩, ⟨.Yes, rfl⟩, ⟨.No, rfl⟩]

/-- Whether a folder may be shown to commands at all. -/
theorem tool_root_fit_implements (holds_home holds_tree holds_sign_in : Bool) :
    native.tool_root.fit holds_home holds_tree holds_sign_in ⦃ b =>
      b = Calculus.ToolRoot.fit holds_home holds_tree holds_sign_in ⦄ := by
  unfold native.tool_root.fit
  cases holds_home <;> cases holds_tree <;> cases holds_sign_in <;>
    simp [WP.spec_ok, Calculus.ToolRoot.fit]

/-- What is heard after one answer. -/
theorem tool_root_hear_implements (before : native.tool_root.Heard) (about yes : Bool) :
    native.tool_root.hear before about yes ⦃ r =>
      toolRootHeardOf r = Calculus.ToolRoot.hear (toolRootHeardOf before) about yes ⦄ := by
  unfold native.tool_root.hear
  cases about <;> cases yes <;> simp [WP.spec_ok, toolRootHeardOf, Calculus.ToolRoot.hear]

/-- Whether the operator is asked. -/
theorem tool_root_offers_implements (present fit : Bool) (heard : native.tool_root.Heard) :
    native.tool_root.offers present fit heard ⦃ b =>
      b = Calculus.ToolRoot.offers present fit (toolRootHeardOf heard) ⦄ := by
  unfold native.tool_root.offers
  cases present <;> cases fit <;> cases heard <;>
    simp [WP.spec_ok, toolRootHeardOf, Calculus.ToolRoot.offers]

/-- Whether a folder is bound. -/
theorem tool_root_binds_implements (fit : Bool) (heard : native.tool_root.Heard) :
    native.tool_root.binds fit heard ⦃ b =>
      b = Calculus.ToolRoot.binds fit (toolRootHeardOf heard) ⦄ := by
  unfold native.tool_root.binds
  cases fit <;> cases heard <;> simp [WP.spec_ok, toolRootHeardOf, Calculus.ToolRoot.binds]

end Writfold.Core.Conform
