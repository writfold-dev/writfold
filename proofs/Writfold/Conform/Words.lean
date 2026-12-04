import Extracted.WritfoldCore.Account.Types
import Extracted.WritfoldCore.Bind.Types
import Extracted.WritfoldCore.Guard.Types
import Extracted.WritfoldCore.Inventory.Types
import Extracted.WritfoldCore.Types
import Calculus.Word
import Calculus.Account
import Calculus.Evidence
import Extracted.WritfoldCore.Policy
import Extracted.WritfoldCore.Account
import Extracted.WritfoldCore.Bind

/-!
# The dictionary (#206, RFC 2026-11-27-calculus-in-lean)

One abstraction per Rust word type onto a word of the calculus, each with
an `_onto` theorem: every core word is the image of some Rust word, so no
abstraction is a constant that would make a link vacuous.
-/

open writfold_core

namespace Writfold.Core.Conform

/-- A guard requirement: met, unmet or not judged. -/
def factTri : guard.Fact → Calculus.Tri
  | .Met => .yes
  | .Unmet => .no
  | .Unknown => .unknown

theorem factTri_onto (t : Calculus.Tri) : ∃ f, factTri f = t := by
  cases t
  · exact ⟨.Met, rfl⟩
  · exact ⟨.Unmet, rfl⟩
  · exact ⟨.Unknown, rfl⟩

/-- A site's answer. -/
def decisionOf : guard.Decision → Calculus.Decision
  | .Pass => .pass
  | .Ask => .ask
  | .Deny => .deny

theorem decisionOf_onto (d : Calculus.Decision) : ∃ g, decisionOf g = d := by
  cases d
  · exact ⟨.Pass, rfl⟩
  · exact ⟨.Ask, rfl⟩
  · exact ⟨.Deny, rfl⟩

/-- What a refusing rule does. -/
def actionOf : guard.Action → Calculus.Action
  | .Ask => .ask
  | .Deny => .deny

theorem actionOf_onto (a : Calculus.Action) : ∃ g, actionOf g = a := by
  cases a
  · exact ⟨.Ask, rfl⟩
  · exact ⟨.Deny, rfl⟩

/-- A check's outcome: a pass, a fail or unknown. -/
def outcomeTri : gate.Outcome → Calculus.Tri
  | .Pass => .yes
  | .Fail => .no
  | .Unknown => .unknown

theorem outcomeTri_onto (t : Calculus.Tri) : ∃ o, outcomeTri o = t := by
  cases t
  · exact ⟨.Pass, rfl⟩
  · exact ⟨.Fail, rfl⟩
  · exact ⟨.Unknown, rfl⟩

/-- An inventory root as a member of the inventory's universe: read (listed
or absent) is judged, unreadable is the remainder. -/
def rootMember : inventory.Root → Calculus.Member
  | .Unreadable => .remainder
  | _ => .judged

/-- A gate's standing as the calculus's standing. -/
def standingOf : gate.Standing → Calculus.Standing
  | .Checked .Satisfied => .satisfied
  | .Checked .Unknown => .unknown
  | .Checked _ => .unmet
  | .Attested => .attested
  | .Waived => .waived

/-- Onto every standing a gate can reach: `reported` (law S) is a class a
gate never records, so it has no Rust word. -/
theorem standingOf_onto (s : Calculus.Standing) (h : s ≠ .reported) : ∃ g, standingOf g = s := by
  cases s
  · exact ⟨.Checked .Satisfied, rfl⟩
  · exact ⟨.Attested, rfl⟩
  · exact ⟨.Waived, rfl⟩
  · exact absurd rfl h
  · exact ⟨.Checked .Open, rfl⟩
  · exact ⟨.Checked .Unknown, rfl⟩

/-- A policy's accepted standings. -/
def acceptOf (a : policy.Accept) : Calculus.Accept := ⟨a.satisfied, a.attested, a.waived⟩

theorem acceptOf_onto (a : Calculus.Accept) : ∃ p, acceptOf p = a :=
  ⟨⟨a.satisfied, a.attested, a.waived⟩, rfl⟩

/-- An account's member as the calculus's member. -/
def memberOf : account.Member → Calculus.Member
  | .Judged => .judged
  | .DeclaredOut => .declaredOut
  | .Remainder => .remainder

theorem memberOf_onto (m : Calculus.Member) : ∃ a, memberOf a = m := by
  cases m
  · exact ⟨.Judged, rfl⟩
  · exact ⟨.DeclaredOut, rfl⟩
  · exact ⟨.Remainder, rfl⟩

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
