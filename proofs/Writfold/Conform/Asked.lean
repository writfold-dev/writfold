import Calculus.Asked
import Extracted.WritfoldCore.Native.Asked
import Writfold.Guard

/-!
# The operator queue (#546)

`native::asked` implements `Calculus.Asked`'s three decisions for every
identity, owner, agent and queue length. The engine's queue itself (a
double-ended queue of requests) is the host's, tested against the model's
traces.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- Whether an answer takes the request in front. -/
theorem asked_takes_implements (front : Option U64) (id : U64) :
    native.asked.takes front id ⦃ b =>
      b = Calculus.Asked.takes (front.map (·.val)) id.val ⦄ := by
  cases front with
  | none => simp [native.asked.takes, WP.spec_ok, Calculus.Asked.takes]
  | some f =>
    simp only [native.asked.takes, WP.spec_ok, Option.map_some, Calculus.Asked.takes]
    by_cases h : f = id
    · subst h; simp
    · have : f.val ≠ id.val := fun e => h (UScalar.eq_of_val_eq e)
      simp [h, this]

/-- Where a raised request goes: the back. -/
theorem asked_raise_at_implements (len : Usize) :
    native.asked.raise_at len ⦃ r => r.val = Calculus.Asked.raiseAt len.val ⦄ := by
  simp [native.asked.raise_at, WP.spec_ok, Calculus.Asked.raiseAt]

/-- Whether a request stays when an agent ends. -/
theorem asked_keeps_implements (owner agent : U64) :
    native.asked.keeps owner agent ⦃ b =>
      b = Calculus.Asked.keeps owner.val agent.val ⦄ := by
  simp only [native.asked.keeps, WP.spec_ok, Calculus.Asked.keeps]
  by_cases h : owner = agent
  · subst h; simp
  · have : owner.val ≠ agent.val := fun e => h (UScalar.eq_of_val_eq e)
    have h1 : (owner != agent) = true := by simpa using h
    have h2 : (owner.val != agent.val) = true := by simpa using this
    rw [h1, h2]

end Writfold.Core.Conform
