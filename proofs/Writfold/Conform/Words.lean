import Extracted.WritfoldCore.Account.Types
import Extracted.WritfoldCore.Guard.Types
import Extracted.WritfoldCore.Inventory.Types
import Extracted.WritfoldCore.Types
import Calculus.Word
import Calculus.Account
import Calculus.Evidence
import Extracted.WritfoldCore.Gate.Types
import Extracted.WritfoldCore.Passage.Types

/-!
# The dictionary (#206, RFC 2026-11-27-calculus-in-lean)

One abstraction per Rust word type onto a word of the calculus, each with
an `_onto` theorem: every core word is the image of some Rust word, so no
abstraction is a constant that would make a link vacuous.

This file holds the words over types files only, so importing it adds no
kernel's translation to a file's import cone; a word over a type a kernel's
translation declares, or one that needs a larger calculus file, is in its
own `Words<Subject>.lean` (#389).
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

/-- A verdict onto `Tri`: fresh holds; a verdict that could not be told, a
mark and a due recheck say nothing; every other word says it does not. -/
def verdictTri : verdict.Verdict → Calculus.Tri
  | .Fresh => .yes
  | .Unverifiable | .Marked | .Due => .unknown
  | _ => .no

theorem verdictTri_onto (t : Calculus.Tri) : ∃ v, verdictTri v = t := by
  cases t
  · exact ⟨.Fresh, rfl⟩
  · exact ⟨.Changed, rfl⟩
  · exact ⟨.Unverifiable, rfl⟩

/-- The kernel's passage, as the calculus's. -/
def passageOf : passage.Passage → Calculus.Passage
  | .Clean => .clean
  | .OnRecord => .onRecord
  | .Refused => .refused

theorem passageOf_onto (p : Calculus.Passage) : ∃ x, passageOf x = p := by
  cases p
  · exact ⟨.Clean, rfl⟩
  · exact ⟨.OnRecord, rfl⟩
  · exact ⟨.Refused, rfl⟩

namespace Admit

/-- A two-valued answer as a word of the calculus. -/
def ofBool : Bool → Calculus.Tri
  | true => .yes
  | false => .no

@[simp] theorem ofBool_true : ofBool true = .yes := rfl
@[simp] theorem ofBool_false : ofBool false = .no := rfl

theorem ofBool_admits (b : Bool) : (ofBool b).admits = b := by cases b <;> rfl

@[simp] theorem ofBool_eq_yes (b : Bool) : ofBool b = .yes ↔ b = true := by cases b <;> simp [ofBool]
@[simp] theorem ofBool_ne_unknown (b : Bool) : ofBool b ≠ .unknown := by cases b <;> simp [ofBool]

/-- Kept outputs: missing ones leave a pass undecided. -/
def keptTri : gate.Kept → Calculus.Tri
  | .Missing => .unknown
  | _ => .yes

end Admit

/-- A process's ending as a word: exit 0 holds, another exit code fails,
a signal, a timeout or an error could not be told. -/
def endingTri : gate.Ending → Calculus.Tri
  | .Exited i => if i.val = 0 then .yes else .no
  | _ => .unknown

theorem endingTri_onto (t : Calculus.Tri) : ∃ e, endingTri e = t := by
  cases t
  · exact ⟨.Exited 0#i32, rfl⟩
  · exact ⟨.Exited 1#i32, rfl⟩
  · exact ⟨.Signaled, rfl⟩

/-- Whether every gate of a step still holds. -/
def metTri (met : List Bool) : Calculus.Tri := if false ∈ met then .no else .yes

end Writfold.Core.Conform
