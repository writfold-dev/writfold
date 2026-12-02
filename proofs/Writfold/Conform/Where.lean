import Writfold.Conform.Words
import Writfold.Conform.Life
import Writfold.Vocab
import Calculus.Where

/-!
# The words the readers share: `vocab.live`, `vocab.present`, `vocab.fit_is` linked (#340)

`live_implements`: the kernel is `Calculus.Instance.live` once the caller has
said whether the status is a closed word and whether it is a final state, so
the count and `out:`/`in:` read one liveness. `present_implements`: the kernel
is `Calculus.Instance.Held.present`, read by a `required` place and by
`has:`. `fit_is_implements`: `fit:W` is `Calculus.Instance.fitIs`. Each is
derived from the kernel's spec theorem.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- How a record holds a value, as a word of the calculus. -/
def heldOf : vocab.Held → Calculus.Instance.Held
  | .Absent => .absent
  | .Null => .null
  | .Blank => .blank
  | .Text => .text
  | .Number => .number
  | .Bool => .bool
  | .List t => .list t
  | .Object => .object

theorem heldOf_onto (h : Calculus.Instance.Held) : ∃ x, heldOf x = h := by
  cases h
  · exact ⟨.Absent, rfl⟩
  · exact ⟨.Null, rfl⟩
  · exact ⟨.Blank, rfl⟩
  · exact ⟨.Text, rfl⟩
  · exact ⟨.Number, rfl⟩
  · exact ⟨.Bool, rfl⟩
  · rename_i t; exact ⟨.List t, rfl⟩
  · exact ⟨.Object, rfl⟩

theorem live_implements (c t l : Bool) (finals : List String) (s : String)
    (hc : c = decide (s ∈ Calculus.Instance.closedWords)) (hl : l = decide (s ∈ finals)) :
    vocab.live c t l ⦃ r => factTri r = Calculus.Instance.live finals t s ⦄ := by
  apply WP.spec_mono (Core.Vocab.live_spec c t l)
  intro r hr; subst hr hc hl
  unfold Core.Vocab.liveOf Calculus.Instance.live
  by_cases h1 : s ∈ Calculus.Instance.closedWords <;> by_cases h2 : s ∈ finals <;>
    cases t <;> simp [h1, h2, factTri]

theorem present_implements (h : vocab.Held) (t : Bool) :
    vocab.present h t ⦃ r => r = Calculus.Instance.Held.present (heldOf h) t ⦄ := by
  apply WP.spec_mono (Core.Vocab.present_spec h t)
  intro r hr; subst hr
  cases h <;> rfl

theorem fit_is_implements (f w : vocab.Fit) :
    vocab.fit_is f w ⦃ r => factTri r = Calculus.Instance.fitIs (fitOf f) (fitOf w) ⦄ := by
  apply WP.spec_mono (Core.Vocab.fit_is_spec f w)
  intro r hr; subst hr
  cases f <;> cases w <;> rfl

end Writfold.Core.Conform
