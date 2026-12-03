import Writfold.Premise
import Writfold.GatePremise
import Writfold.Conform.Life
import Writfold.Conform.EvidenceGround
import Calculus.Referent
import Calculus.Life
import Calculus.Gated

/-!
# Premise pins linked (#257)

`pin.revision` is `Calculus.settle` over the comparison of the recorded
revision with the present one: resolved when the record answers its ID now
and something was recorded; a premise that does not resolve supports no
verdict, so it is never `moved` (law R). `plan.premise.stale` is
`Calculus.Reading.refresh` of a done step against `Tri.all` of its gates
and its premises (law T): it changes whether the step is current, never
its state.

Gate premises (#326): `gate.premise.pin` is the same `settle`, resolved
only when the record answers its ID now; `gate.premise.evidence` is
`Calculus.premised`: a receipt decides under its premises exactly when it
decides without them, it recorded the declared premise set, and `Tri.all`
of its pins is `yes`.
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

/-- `gate::premise::pin` is `Calculus.settle` over the comparison, resolved
only when the record answers its ID now and a revision was recorded
(#326): `pin::revision` with the present revision read only when it
resolves. -/
theorem gate_premise_pin_implements (r : Slice U8) (res : Bool) (n : Slice U8) :
    gate.premise.pin r res n ⦃ q => premiseTri q =
      Calculus.settle Calculus.Tri.words (res && !r.val.isEmpty) true
        (if res = true ∧ n.val = r.val then .yes else .no) ⦄ := by
  apply WP.spec_mono (Core.GatePremise.pin_spec r res n)
  intro q hq; subst hq
  have hu : Calculus.Tri.words.unknown = .unknown := rfl
  have hc : ∀ t, Calculus.Tri.words.claimsChange t = (t == .no) := fun _ => rfl
  cases res
  · simp [Core.Premise.revisionOf, premiseTri, Calculus.settle, hu]
  · simp only [if_true, Core.Premise.revisionOf, Bool.true_and, true_and]
    by_cases h0 : r.val = []
    · simp [h0, premiseTri, Calculus.settle, hu]
    by_cases h1 : r.val = n.val
    · have hn0 : ¬ n.val = [] := h1 ▸ h0
      simp [h1, hn0, premiseTri, Calculus.settle, hc]
    · have h2 : ¬ n.val = r.val := fun e => h1 e.symm
      simp [h0, h1, h2, premiseTri, Calculus.settle, hc]

/-- `gate::premise::evidence` is `Calculus.premised`: a receipt decides
under its premises exactly when it decides without them
(`gate::evidence`'s flags), it recorded the declared premise set, and every
pin reads `yes` (#326). -/
theorem gate_premise_evidence_implements (r : gate.Recorded) (d c : Slice U8) (s : Bool)
    (ps : Slice pin.Pin) :
    gate.premise.evidence r d c s ps ⦃ e => Core.Gate.isCurrent e =
      Calculus.premised (Core.Gate.isCurrent (Core.Gate.evid d.val c.val r)) s
        (ps.val.map premiseTri) ⦄ := by
  apply WP.spec_mono (Core.GatePremise.evidence_spec r d c s ps)
  intro e he; subst he
  rw [Bool.eq_iff_iff, Core.GatePremise.isCurrent_premisedEvid, Calculus.premised_iff,
    Core.Gate.isCurrent_evid]
  have hp : ∀ p : pin.Pin, premiseTri p = .yes ↔ p = .Held := by
    intro p; cases p <;> simp [premiseTri]
  simp only [List.mem_map, forall_exists_index, and_imp, forall_apply_eq_imp_iff₂, hp]

end Writfold.Core.Conform
