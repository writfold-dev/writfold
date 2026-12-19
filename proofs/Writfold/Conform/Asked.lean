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

/-- The bounds of an `ask` call, as the host measures them. -/
theorem asked_shape_implements (options : Usize) (distinct : Bool)
    (label_min label_max says_max question : Usize) :
    native.asked.shape options distinct label_min label_max says_max question ⦃ b =>
      b = Calculus.Asked.shape options.val distinct label_min.val label_max.val says_max.val
        question.val ⦄ := by
  have h1 : native.asked.FEWEST_OPTIONS = 2#usize := by simp [native.asked.FEWEST_OPTIONS]
  have h2 : native.asked.MOST_OPTIONS = 4#usize := by simp [native.asked.MOST_OPTIONS]
  have h3 : native.asked.MAX_LABEL = 60#usize := by simp [native.asked.MAX_LABEL]
  have h4 : native.asked.MAX_SAYS = 160#usize := by simp [native.asked.MAX_SAYS]
  have h5 : native.asked.MAX_QUESTION = 300#usize := by simp [native.asked.MAX_QUESTION]
  unfold native.asked.shape
  rw [h1, h2, h3, h4, h5]
  by_cases c1 : options < 2#usize <;> by_cases c2 : options ≤ 4#usize <;>
    by_cases c3 : label_min = 0#usize <;> by_cases c4 : label_max ≤ 60#usize <;>
    by_cases c5 : says_max ≤ 160#usize <;> by_cases c6 : question = 0#usize <;>
    by_cases c7 : question ≤ 300#usize <;> cases distinct <;>
    simp [c1, c2, c3, c4, c5, c6, c7, WP.spec_ok, Calculus.Asked.shape] <;>
    scalar_tac

/-- Whether a pick may follow the one before it. -/
theorem asked_pick_ok_implements (options previous pick : Usize) :
    native.asked.pick_ok options previous pick ⦃ b =>
      b = Calculus.Asked.pickOk options.val previous.val pick.val ⦄ := by
  unfold native.asked.pick_ok
  by_cases c1 : previous < pick <;> by_cases c2 : pick ≤ options <;>
    simp [c1, c2, WP.spec_ok, Calculus.Asked.pickOk] <;> scalar_tac

/-- Whether a number of picks is a whole choice. -/
theorem asked_count_ok_implements (many : Bool) (picks : Usize) :
    native.asked.count_ok many picks ⦃ b =>
      b = Calculus.Asked.countOk many picks.val ⦄ := by
  unfold native.asked.count_ok
  cases many <;> simp [WP.spec_ok, Calculus.Asked.countOk] <;> scalar_tac

/-- Whether a typed answer may be recorded. -/
theorem asked_typed_ok_implements (offered : Bool) (len : Usize) :
    native.asked.typed_ok offered len ⦃ b =>
      b = Calculus.Asked.typedOk offered len.val ⦄ := by
  unfold native.asked.typed_ok
  cases offered <;> simp [WP.spec_ok, Calculus.Asked.typedOk]

end Writfold.Core.Conform
