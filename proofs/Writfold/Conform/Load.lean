import Calculus.Load
import Writfold.Conform.Links

/-!
# A skill load is witnessed by its bytes (#705)

`guard::require::{load_counts, load_fact}` implement `Calculus.Load` for
every input. Which ledger lines belong to the actor since the cut, computing
a digest and comparing it with the declared one are the caller's, tested.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def declaredOf : guard.require.Declared → Calculus.Load.Declared
  | .Undeclared => .undeclared
  | .Unreadable => .unreadable
  | .Declared => .declared

def digestOf : guard.require.Digest → Calculus.Load.Digest
  | .Absent => .absent
  | .Same => .same
  | .Differs => .differs

def entryOf : guard.require.Entry → Calculus.Load.Entry
  | .Load d => .load (digestOf d)
  | .Read d w => .read (digestOf d) w
  | .Elsewhere => .elsewhere

def readsOf : guard.require.Ledger → Calculus.Load.Reads
  | .Whole => some true
  | .Partial => some false
  | _ => none

/-- `load_counts` is `Calculus.Load.counts`. -/
theorem load_counts_implements (d : guard.require.Declared) (e : guard.require.Entry) :
    guard.require.load_counts d e ⦃ b => b = Calculus.Load.counts (declaredOf d) (entryOf e) ⦄ := by
  unfold guard.require.load_counts
  rcases d with _ | _ | _ <;> rcases e with d' | ⟨d', w⟩ | _ <;> (try rcases d' with _ | _ | _) <;>
    (try cases w) <;>
    simp [WP.spec_ok, Calculus.Load.counts, declaredOf, entryOf, digestOf]

/-- `load_fact` is `Calculus.Load.fact`. -/
theorem load_fact_implements (d : guard.require.Declared) (l : guard.require.Ledger) (c : Bool) :
    guard.require.load_fact d l c ⦃ r =>
      factTri r = Calculus.Load.fact (declaredOf d) (readsOf l) c ⦄ := by
  unfold guard.require.load_fact
  cases d
  · step with saw_fact_implements as ⟨ r, hr ⟩
    rw [hr]
    cases l <;> cases c <;> rfl
  · simp [WP.spec_ok, factTri, Calculus.Load.fact, declaredOf]
  · step with saw_fact_implements as ⟨ r, hr ⟩
    rw [hr]
    cases l <;> cases c <;> rfl

end Writfold.Core.Conform
