import Writfold.Conform.Words
import Writfold.Verdict
import Calculus.Cited

/-!
# A cited declaration: `verdict.declared` linked (#305)

`declared_implements`: the kernel answers `Calculus.cited` over the
resolution of the cited name, so the theorems of `proofs/Calculus/Cited.lean`
hold of it: `cited_gone_needs_whole`, `cited_renamed_needs_whole`,
`cited_ambiguous_unverifiable`, `cited_fresh_iff`, `cited_told_names_one`.
The resolved declaration is one point (`Unit`): the kernel is handed its pin.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- A verdict as a word of the calculus: the same nine words. -/
def verdictWord : verdict.Verdict → Calculus.Verdict
  | .Fresh => .fresh
  | .Moved => .moved
  | .Renamed => .renamed
  | .Changed => .changed
  | .Gone => .gone
  | .Expired => .expired
  | .Unverifiable => .unverifiable
  | .Marked => .marked
  | .Due => .due

theorem verdictWord_onto (v : Calculus.Verdict) : ∃ x, verdictWord x = v := by
  cases v
  · exact ⟨.Fresh, rfl⟩
  · exact ⟨.Moved, rfl⟩
  · exact ⟨.Renamed, rfl⟩
  · exact ⟨.Changed, rfl⟩
  · exact ⟨.Gone, rfl⟩
  · exact ⟨.Expired, rfl⟩
  · exact ⟨.Unverifiable, rfl⟩
  · exact ⟨.Marked, rfl⟩
  · exact ⟨.Due, rfl⟩

/-- What a pin read, as a word of the calculus. -/
def pinOf : verdict.Pinned → Calculus.Pinned
  | .Same => .same
  | .Differs => .differs
  | .Unread => .unread

theorem pinOf_onto (p : Calculus.Pinned) : ∃ x, pinOf x = p := by
  cases p
  · exact ⟨.Same, rfl⟩
  · exact ⟨.Differs, rfl⟩
  · exact ⟨.Unread, rfl⟩

/-- How the name resolved, as law R's resolution of one point. -/
def foundRes : verdict.Found → Calculus.Resolution Unit
  | .One => .one ()
  | .Ambiguous => .ambiguous
  | .None => .none

theorem declared_implements (f : verdict.Found) (w : Bool) (p : verdict.Pinned) (e : Bool) :
    verdict.declared f w p e ⦃ v =>
      verdictWord v = Calculus.cited (foundRes f) w (fun _ => pinOf p) e ⦄ := by
  apply WP.spec_mono (Core.Verdict.declared_spec f w p e)
  intro v hv; subst hv
  cases f <;> cases p <;> cases w <;> cases e <;>
    simp [Core.Verdict.declaredOf, verdictWord, foundRes, pinOf, Calculus.cited]

end Writfold.Core.Conform
