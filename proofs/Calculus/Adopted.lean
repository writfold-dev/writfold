import Calculus.Word
/-!
# An adopted premise (#327, docs/rfcs/2026-12-02-premise-pins.md,
"Adoption: implementation amendment")

A done step's premise is a pin taken when the step was completed: the
revision of a KB record. When the record moves, a person may adopt its
present revision for that one premise of that one step, with a reason, on
the record. The adoption is a statement, not a check: it is read beside
the completion, never in its place.

`adopt original adoption` is how such a premise reads. `original` is the
completion's own pin against the present; `adoption` is the pin of the
adopted revision against the present, when an adoption is in force. The
step reads by the adoption when there is one and says that it does; the
original reading is kept whatever was adopted. With no adoption the
premise reads exactly as before adoptions existed.
-/
namespace Calculus

/-- A premise of a done step read under the adoptions of it: the
completion's own pin (`original`), the pin the step reads by (`inForce`)
and whether that pin stands on an adoption (`adopted`). -/
structure Adopted where
  original : Tri
  inForce : Tri
  adopted : Bool
  deriving DecidableEq, Repr

/-- How a premise reads under the adoption in force, if any. -/
def adopt (original : Tri) (adoption : Option Tri) : Adopted :=
  ⟨original, adoption.getD original, adoption.isSome⟩

/-- History is kept: the completion's own reading is the original pin,
whatever was adopted since. -/
theorem adopt_keeps_original (o : Tri) (a : Option Tri) : (adopt o a).original = o := rfl

/-- With no adoption a premise reads as before: nothing is adopted
implicitly, by a reading or otherwise. -/
theorem adopt_none_refines (o : Tri) : adopt o none = ⟨o, o, false⟩ := rfl

/-- A reading says whether it stands on an adoption: an adopted premise is
never shown as the completion's own. -/
theorem adopt_says_so (o : Tri) (a : Option Tri) : (adopt o a).adopted = a.isSome := rfl

/-- Under an adoption the step reads by the adopted revision's pin, which
is judged against the present like any other: an adoption of a revision
the record no longer has does not hold. -/
theorem adopt_in_force (o t : Tri) : (adopt o (some t)).inForce = t := rfl

/-- An adoption never stands in for a gate: a step whose gates are not all
met is not current, whatever its premises read under their adoptions. -/
theorem adopt_never_meets {gates : Tri} (h : gates ≠ .yes) (ps : List Adopted) :
    Tri.all (gates :: ps.map (·.inForce)) ≠ .yes := by
  intro hall
  exact h ((Tri.all_eq_yes _).mp hall gates (List.mem_cons_self ..))

end Calculus
