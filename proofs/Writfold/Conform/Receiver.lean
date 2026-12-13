import Writfold.Receiver
import Writfold.Conform.Words
import Calculus.Received

/-!
# Law P at the receiver, linked (#376)

`receiver.received` is `Calculus.received` over the origins as the calculus
takes them (`originsOf`); `receiver.both_facts` is `Calculus.Tri.and`; and
`receiver.origin_fact` is the word of `Calculus.Origin.account`. Each is
derived from the kernel's spec theorem (`WP.spec_mono`), so the kernel
mutants calibrate unchanged.

The abstraction `originOf` of the kernel's origin is onto `Calculus.Origin`
(`originOf_onto`), so it is no constant.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- The kernel's origin as the calculus's. -/
def originOf : receiver.Origin → Calculus.Origin
  | .Approved => .approved
  | .Own => .own
  | .Candidate => .candidate
  | .Given => .given

theorem originOf_onto (o : Calculus.Origin) : ∃ x, originOf x = o := by
  cases o
  · exact ⟨.Approved, rfl⟩
  · exact ⟨.Own, rfl⟩
  · exact ⟨.Candidate, rfl⟩
  · exact ⟨.Given, rfl⟩

/-- The kernel's four origins as the calculus's. -/
def originsOf (o : receiver.Origins) : Calculus.Origins :=
  ⟨originOf o.required, originOf o.definitions, originOf o.procedure, originOf o.evidence⟩

/-- One input's fact is the word of its account. -/
theorem origin_fact_implements (o : receiver.Origin) :
    receiver.origin_fact o ⦃ f => factTri f = (Calculus.Origin.account (originOf o)).2 ⦄ := by
  apply WP.spec_mono (Receiver.origin_fact_spec o)
  intro f hf
  rw [hf]
  cases o <;> rfl

/-- Two facts together are `Calculus.Tri.and`. -/
theorem both_facts_implements (a b : guard.Fact) :
    receiver.both_facts a b ⦃ f => factTri f = Calculus.Tri.and (factTri a) (factTri b) ⦄ := by
  apply WP.spec_mono (Receiver.both_facts_spec a b)
  intro f hf
  rw [hf]
  cases a <;> cases b <;> rfl

/-- `received` is `Calculus.received` over the four origins and the gates'
verdict. -/
theorem received_implements (o : receiver.Origins) (v : guard.Fact) :
    receiver.received o v ⦃ f => factTri f = Calculus.received (originsOf o) (factTri v) ⦄ := by
  apply WP.spec_mono (Receiver.received_spec o v)
  intro f hf
  rw [hf]
  obtain ⟨r, d, p, e⟩ := o
  cases r <;> cases d <;> cases p <;> cases e <;> cases v <;> decide

/-- The RFC's link in one step from the law: a kernel input the candidate
controls refuses the verdict (`Calculus.candidate_input_never_received`). -/
theorem received_candidate_never (o : receiver.Origins) (v : guard.Fact)
    (h : Calculus.Origin.candidate ∈
      [originOf o.required, originOf o.definitions, originOf o.procedure, originOf o.evidence]) :
    receiver.received o v ⦃ f => factTri f = .no ⦄ := by
  apply WP.spec_mono (received_implements o v)
  intro f hf
  rw [hf]
  exact Calculus.candidate_input_never_received (originsOf o) (factTri v) h

end Writfold.Core.Conform
