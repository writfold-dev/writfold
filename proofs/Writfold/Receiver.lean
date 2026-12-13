import Extracted.WritfoldCore.Receiver
import Extracted.WritfoldCore.Receiver.Types

/-!
# Law P at the receiver: the origins of a verdict's inputs (#376)

Theorems over the Aeneas translation of `writfold_core::receiver`
(`docs/rfcs/2026-12-05-receiver-origins.md`).

- `origin_fact_spec`: one input's origin as a fact, for every input
  (`originFactF`: approved and own `Met`, candidate `Unmet`, given
  `Unknown`).
- `both_facts_spec`: two facts together (`bothFactsF`: a refusal wins, then
  a doubt).
- `received_spec`: the four origins' facts and the verdict, together
  (`receivedF`); `received_candidate_refused`, `received_given_untold`,
  `received_own_keeps`.

Each spec unfolds the function it is about, so a mutant of that function
breaks the theorem itself (`proofs/mutants.py`).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Receiver

/-- One origin's fact, as a table. -/
def originFactF : receiver.Origin → guard.Fact
  | .Approved => .Met
  | .Own => .Met
  | .Candidate => .Unmet
  | .Given => .Unknown

/-- One input's origin as a fact, for every input. -/
theorem origin_fact_spec (o : receiver.Origin) :
    receiver.origin_fact o ⦃ f => f = originFactF o ⦄ := by
  unfold receiver.origin_fact
  cases o <;> simp [originFactF]

theorem origin_fact_total (o : receiver.Origin) :
    receiver.origin_fact o ⦃ _ => True ⦄ :=
  WP.spec_mono (origin_fact_spec o) (fun _ _ => trivial)

/-- Two facts together, as a table: a refusal wins, then a doubt. -/
def bothFactsF : guard.Fact → guard.Fact → guard.Fact
  | .Unmet, _ => .Unmet
  | _, .Unmet => .Unmet
  | .Unknown, _ => .Unknown
  | _, .Unknown => .Unknown
  | .Met, .Met => .Met

/-- Two facts together, for every input. -/
theorem both_facts_spec (a b : guard.Fact) :
    receiver.both_facts a b ⦃ f => f = bothFactsF a b ⦄ := by
  unfold receiver.both_facts
  cases a <;> cases b <;> simp [bothFactsF]

theorem both_facts_total (a b : guard.Fact) :
    receiver.both_facts a b ⦃ _ => True ⦄ :=
  WP.spec_mono (both_facts_spec a b) (fun _ _ => trivial)

/-- The received verdict, as a table. -/
def receivedF (o : receiver.Origins) (v : guard.Fact) : guard.Fact :=
  bothFactsF
    (bothFactsF (bothFactsF (originFactF o.required) (originFactF o.definitions))
      (bothFactsF (originFactF o.procedure) (originFactF o.evidence)))
    v

/-- The received verdict: the four origins' facts and the gates' verdict,
together. -/
theorem received_spec (o : receiver.Origins) (v : guard.Fact) :
    receiver.received o v ⦃ f => f = receivedF o v ⦄ := by
  unfold receiver.received
  step with origin_fact_spec as ⟨ r, hr ⟩
  step with origin_fact_spec as ⟨ d, hd ⟩
  step with both_facts_spec as ⟨ policy, hpolicy ⟩
  step with origin_fact_spec as ⟨ p, hp ⟩
  step with origin_fact_spec as ⟨ e, he ⟩
  step with both_facts_spec as ⟨ judged, hjudged ⟩
  step with both_facts_spec as ⟨ inputs, hinputs ⟩
  apply WP.spec_mono (both_facts_spec inputs v)
  intro f hf
  simp only [hf, hinputs, hpolicy, hjudged, hr, hd, hp, he, receivedF]

theorem received_total (o : receiver.Origins) (v : guard.Fact) :
    receiver.received o v ⦃ _ => True ⦄ :=
  WP.spec_mono (received_spec o v) (fun _ _ => trivial)

/-- The four origins, as a list. -/
def originsList (o : receiver.Origins) : List receiver.Origin :=
  [o.required, o.definitions, o.procedure, o.evidence]

/-- An input the candidate controls refuses the verdict. -/
theorem received_candidate_refused (o : receiver.Origins) (v : guard.Fact)
    (h : receiver.Origin.Candidate ∈ originsList o) :
    receiver.received o v ⦃ f => f = .Unmet ⦄ := by
  apply WP.spec_mono (received_spec o v)
  intro f hf
  rw [hf]
  revert h
  obtain ⟨r, d, p, e⟩ := o
  cases r <;> cases d <;> cases p <;> cases e <;> cases v <;>
    simp [originsList, receivedF, bothFactsF, originFactF]

/-- An input taken on a caller's word is never received. -/
theorem received_given_untold (o : receiver.Origins) (v : guard.Fact)
    (h : receiver.Origin.Given ∈ originsList o) :
    receiver.received o v ⦃ f => f ≠ .Met ⦄ := by
  apply WP.spec_mono (received_spec o v)
  intro f hf
  rw [hf]
  revert h
  obtain ⟨r, d, p, e⟩ := o
  cases r <;> cases d <;> cases p <;> cases e <;> cases v <;>
    simp [originsList, receivedF, bothFactsF, originFactF]

/-- Over inputs that are all approved or own, the verdict is the gates'. -/
theorem received_own_keeps (o : receiver.Origins) (v : guard.Fact)
    (h : ∀ x ∈ originsList o, x = .Approved ∨ x = .Own) :
    receiver.received o v ⦃ f => f = v ⦄ := by
  apply WP.spec_mono (received_spec o v)
  intro f hf
  rw [hf]
  revert h
  obtain ⟨r, d, p, e⟩ := o
  cases r <;> cases d <;> cases p <;> cases e <;> cases v <;>
    simp [originsList, receivedF, bothFactsF, originFactF]

end Writfold.Core.Receiver
