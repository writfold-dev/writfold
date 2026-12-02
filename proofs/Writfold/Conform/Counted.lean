import Writfold.Conform.Words
import Writfold.Vocab
import Writfold.Account
import Calculus.Counted

/-!
# Law V over a count: `vocab.counted` linked (#293)

`counted_implements`: the kernel answers `Calculus.counted` over the list of
ends it was given, so the theorems of `proofs/Calculus/Counted.lean` hold of
it: `excess_is_witness`, `missing_needs_whole`, `single_needs_whole`,
`repeat_counts_once`, `counted_order_free`, `one_is_resolve`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- What a count is asked, as a word of the calculus. -/
def askOf : vocab.Ask → Calculus.Ask
  | .Some => .some
  | .AtMostOne => .atMostOne
  | .One => .one

theorem askOf_onto (a : Calculus.Ask) : ∃ x, askOf x = a := by
  cases a
  · exact ⟨.Some, rfl⟩
  · exact ⟨.AtMostOne, rfl⟩
  · exact ⟨.One, rfl⟩

theorem counted_implements (ask : vocab.Ask) (w : Bool) (ends : Slice Usize) :
    vocab.counted ask w ends ⦃ r =>
      factTri r = Calculus.counted (askOf ask) w (ends.val.map (·.val)) ⦄ := by
  apply WP.spec_mono (Core.Vocab.counted_spec ask w ends)
  intro r hr
  have hiff : Calculus.differ (ends.val.map (·.val)) = true ↔
      ∃ x ∈ ends.val, ∃ y ∈ ends.val, x ≠ y := by
    rw [Calculus.differ_iff]
    constructor
    · rintro ⟨a, ha, b, hb, hab⟩
      obtain ⟨x, hx, rfl⟩ := List.mem_map.mp ha
      obtain ⟨y, hy, rfl⟩ := List.mem_map.mp hb
      exact ⟨x, hx, y, hy, fun h => hab (by rw [h])⟩
    · rintro ⟨x, hx, y, hy, hxy⟩
      exact ⟨x.val, List.mem_map_of_mem hx, y.val, List.mem_map_of_mem hy,
        fun h => hxy (UScalar.eq_of_val_eq h)⟩
  rw [hr _ hiff]
  have he : (ends.val.map (·.val)).isEmpty = ends.val.isEmpty := by simp
  cases ask <;> cases w <;> cases hd : Calculus.differ (ends.val.map (·.val)) <;>
    cases hn : ends.val.isEmpty <;>
    simp [Core.Vocab.countedOf, Core.Account.searchF, Core.Vocab.notF, Core.Vocab.bothF,
      Calculus.counted, Calculus.atLeastOne, Calculus.atMostOne, Calculus.search, factTri,
      Calculus.Tri.and, askOf, he, hn, hd]

end Writfold.Core.Conform
