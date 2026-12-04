import Calculus.Evidence
import Extracted.WritfoldCore.Bind

/-!
# The dictionary: bindings (#206, #389)

The abstractions of `bind`'s words, apart from `Words.lean` because
`bind.Takes` and `bind.Ref` are declared in the translation of `bind`.
-/

open writfold_core

namespace Writfold.Core.Conform

/-- What a checklist item asks of its references (law P). -/
def needBinding : bind.Need → Calculus.Binding
  | .Any => .any
  | .Own => .own
  | .Named => .named

theorem needBinding_onto (b : Calculus.Binding) : ∃ n, needBinding n = b := by
  cases b
  · exact ⟨.Named, rfl⟩
  · exact ⟨.Own, rfl⟩
  · exact ⟨.Any, rfl⟩

/-- How a reference is tied to an item: the classes of `(named, aim)` law P
tells apart. -/
def boundTie : bind.Bound → Calculus.Tie
  | .Named => .named
  | .This => .this
  | .Other => .other
  | .Unbound => .unbound

theorem boundTie_onto (t : Calculus.Tie) : ∃ b, boundTie b = t := by
  cases t
  · exact ⟨.Named, rfl⟩
  · exact ⟨.This, rfl⟩
  · exact ⟨.Other, rfl⟩
  · exact ⟨.Unbound, rfl⟩

/-- Who issued a reference (law P). -/
def issuerOf : bind.Issuer → Calculus.Issuer
  | .Check => .check
  | .Citation => .citation
  | .Report => .report
  | .Look => .look
  | .Statement => .statement

theorem issuerOf_onto (i : Calculus.Issuer) : ∃ b, issuerOf b = i := by
  cases i
  · exact ⟨.Check, rfl⟩
  · exact ⟨.Citation, rfl⟩
  · exact ⟨.Report, rfl⟩
  · exact ⟨.Look, rfl⟩
  · exact ⟨.Statement, rfl⟩

/-- Who a reference was made for, seen from the item. -/
def forAim : bind.For → Calculus.Aim
  | .Nobody => .nobody
  | .This => .this
  | .Other => .other

theorem forAim_onto (a : Calculus.Aim) : ∃ f, forAim f = a := by
  cases a
  · exact ⟨.This, rfl⟩
  · exact ⟨.Other, rfl⟩
  · exact ⟨.Nobody, rfl⟩

/-- The issuers a checklist takes, as a want's `takes`. -/
def takesFn (a : bind.Takes) : Calculus.Issuer → Bool
  | .check => a.check
  | .citation => a.citation
  | .report => a.report
  | .look => a.look
  | .statement => a.statement

/-- A reference's tie read back as the pair `(named, aim)` it stands for. -/
def tieCited (g : Bool) (i : Calculus.Issuer) : Calculus.Tie → Calculus.Cited
  | .named => ⟨g, i, .nobody, true⟩
  | .this => ⟨g, i, .this, false⟩
  | .other => ⟨g, i, .other, false⟩
  | .unbound => ⟨g, i, .nobody, false⟩

/-- One cited reference as law P sees it. -/
def citedOf (r : bind.Ref) : Calculus.Cited :=
  tieCited r.grounded (issuerOf r.issuer) (boundTie r.bound)

end Writfold.Core.Conform
