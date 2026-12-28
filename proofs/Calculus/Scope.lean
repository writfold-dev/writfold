/-!
# Gate subject scope (#1773)

A receipt cannot be among the bytes it judges: its digest would have to
contain itself. Where a gate's subject is a checkout of the repository that
holds the KB, paths under the KB's `runs/` folder are outside every scope's
universe.
-/
namespace Calculus.Scope

/-- Whether a path is in a gate's subject scope (#1773): `inScope` holds
and, when the subject repository holds the KB, the path is not under the
KB's `runs/` folder. -/
def subjectCovers (inScope holdsKb runRecord : Bool) : Bool :=
  !(holdsKb && runRecord) && inScope

/-- No path under the KB's `runs/` is in a scope's universe when the
subject holds the KB (#1773). -/
theorem run_records_never_subject (inScope : Bool) :
    subjectCovers inScope true true = false := by
  cases inScope <;> rfl

/-- Outside a KB's `runs/` (or when the subject is another repository),
subject scope agrees with the declared scope patterns (#1773). -/
theorem subject_covers_outside_runs (inScope holdsKb runRecord : Bool)
    (h : !(holdsKb && runRecord) = true) :
    subjectCovers inScope holdsKb runRecord = inScope := by
  cases inScope <;> cases holdsKb <;> cases runRecord <;> simp_all [subjectCovers]

end Calculus.Scope
