import Writfold.Premise
import Writfold.Conform.Life
import Writfold.Conform.EvidenceGround
import Calculus.Referent
import Calculus.Life

/-!
# Premise pins linked (#257)

`pin.revision` is `Calculus.settle` over the comparison of the recorded
revision with the present one: resolved when the record answers its ID now
and something was recorded; a premise that does not resolve supports no
verdict, so it is never `moved` (law R). `plan.premise.stale` is
`Calculus.Reading.refresh` of a done step against `Tri.all` of its gates
and its premises (law T): it changes whether the step is current, never
its state.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- A premise as a verdict: held (`yes`), moved or aged (`no`, a claim of
change), unreadable (`unknown`). -/
def premiseTri : pin.Pin → Calculus.Tri
  | .Held => .yes
  | .Moved => .no
  | .Aged => .no
  | .Unreadable => .unknown

/-- `pin::revision` is `Calculus.settle` over the comparison: resolved when
the record answers now and a revision was recorded (#257). -/
theorem pin_revision_implements (r : Slice U8) (p : Option (Slice U8)) :
    pin.revision r p ⦃ q => premiseTri q =
      Calculus.settle Calculus.Tri.words (p.isSome && !r.val.isEmpty) true
        (if p.map (·.val) = some r.val then .yes else .no) ⦄ := by
  apply WP.spec_mono (Core.Premise.revision_spec r p)
  intro q hq; subst hq
  have hu : Calculus.Tri.words.unknown = .unknown := rfl
  have hc : ∀ t, Calculus.Tri.words.claimsChange t = (t == .no) := fun _ => rfl
  cases p with
  | none => simp [Core.Premise.revisionOf, premiseTri, Calculus.settle, hu]
  | some n =>
    simp only [Option.map_some, Core.Premise.revisionOf, Option.isSome_some, Bool.true_and,
      Option.some.injEq]
    by_cases h0 : r.val = []
    · simp [h0, premiseTri, Calculus.settle, hu]
    by_cases h1 : r.val = n.val
    · have hn0 : ¬ n.val = [] := h1 ▸ h0
      simp [h1, hn0, premiseTri, Calculus.settle, hc]
    · have h2 : ¬ n.val = r.val := fun e => h1 e.symm
      simp [h0, h1, h2, premiseTri, Calculus.settle, hc]

/-- `plan::premise::stale` is the refresh of a done step against
`Tri.all` of its gates and its premises: stale exactly when the newest
round's step is done and that word is `no`. -/
theorem premise_stale_implements (n : plan.Node) (met : Slice Bool) (sup : Bool)
    (ps : Slice pin.Pin) :
    plan.premise.stale n met sup ps ⦃ b => b = true ↔ sup = false ∧
      (Calculus.Reading.refresh ⟨nodeState n, none, .yes⟩
        (Calculus.Tri.all (metTri met.val :: ps.val.map pinHeldTri))).state = .done ∧
      (Calculus.Reading.refresh ⟨nodeState n, none, .yes⟩
        (Calculus.Tri.all (metTri met.val :: ps.val.map pinHeldTri))).current = .no ⦄ := by
  apply WP.spec_mono (Core.Premise.stale_spec n met sup ps)
  intro b hb
  rw [hb]
  simp only [Calculus.Reading.refresh, Calculus.Tri.all_eq_no, List.mem_cons, List.mem_map]
  have hm : (Calculus.Tri.no = metTri met.val) ↔ false ∈ met.val := by
    unfold metTri; split <;> simp_all
  have hp : ∀ p : pin.Pin, (pinHeldTri p = Calculus.Tri.no) ↔ p ≠ .Held := by
    intro p; cases p <;> simp [pinHeldTri, Core.Pin.heldB]
  have hs : nodeState n = .done ↔ n.done = true := by
    rcases n with ⟨d, s⟩; cases d <;> cases s <;> simp [nodeState]
  rw [hs, hm]
  simp only [hp]

end Writfold.Core.Conform
