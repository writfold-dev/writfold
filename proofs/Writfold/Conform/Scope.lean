import Writfold.Scope
import Calculus.Scope

/-!
# Links: gate subject scope (#1773)

`scope::covers_subject` is `Calculus.Scope.subjectCovers`: when the subject
repository holds the KB, no path under the KB's `runs/` folder is covered.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- `scope::covers_subject` implements `Calculus.Scope.subjectCovers` (#1773). -/
theorem covers_subject_implements (pats : Slice scope.Pattern) (path : Slice (alloc.vec.Vec U32))
    (holdsKb runRecord : Bool) :
    scope.covers_subject pats path holdsKb runRecord
      ⦃ b => b = Calculus.Scope.subjectCovers
        (@decide (Core.Scope.Covers pats.val path.val) (Classical.propDecidable _))
        holdsKb runRecord ⦄ :=
  WP.spec_mono (Core.Scope.covers_subject_iff pats path holdsKb runRecord) (fun b hb => by
    cases b <;> cases holdsKb <;> cases runRecord <;> simp_all [Calculus.Scope.subjectCovers])

end Writfold.Core.Conform
