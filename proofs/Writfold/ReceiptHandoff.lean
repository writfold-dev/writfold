import Writfold.Eligible
import Writfold.Conform.Evidence
import Writfold.Conform.AdmissionPlan

/-! Compose per-filing eligibility, ordered selection, standing and strict
handoff (#432). The correspondence between indices and files, the order,
the definition and the clock readings are IO assumptions, not conclusions. -/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Handoff

structure Filing where
  record : gate.Recorded
  sameSet : Bool
  pins : Slice pin.Pin
  base : gate.base.Base
  recorded : Option I64

structure Inventory where
  definition : Slice U8
  content : Slice U8
  required : Bool
  life : Option (verdict.Lifetime I64)
  now : Option I64
  rows : Slice gate.Evidence
  filing : Nat → Filing
  attested : Bool
  statements : gate.Statements

def Inventory.time (a : Inventory) (i : Nat) : receipt.ReceiptTime :=
  ⟨a.required, a.life, (a.filing i).recorded, a.now⟩

/-- The adapter compares each filing against this definition at this clock,
then uses the resulting ordered rows to determine the gate's standing. -/
def Judged (a : Inventory) (x : handoff.Item) : Prop :=
  (∀ i (hi : i < a.rows.val.length), receipt.eligible (a.filing i).record
    a.definition a.content (a.filing i).sameSet (a.filing i).pins (a.time i) (a.filing i).base = ok a.rows.val[i]) ∧
  (do let r ← gate.state a.rows; gate.standing a.attested r.1 a.statements) = ok x.standing

/-- Every required gate has an actual deciding mechanical pass with its
own time pin held. The winner is identified by position, not just outcome. -/
theorem handoff_needs_live_receipt (e c : Bool) (xs : Slice handoff.Item) (inv : Nat → Inventory)
    (judged : ∀ k (hk : k < xs.val.length), xs.val[k].defined = true → Judged (inv k) xs.val[k]) :
    handoff.checked e c xs ⦃ v => v = .Accepted →
      ∀ k (_hk : k < xs.val.length), (inv k).attested = false ∧
        ∃ i, ∃ hi : i < (inv k).rows.val.length,
          Calculus.deciding Prod.snd (fun p => Gate.isCurrent p.1) (inv k).rows.val.zipIdx =
            some ((inv k).rows.val[i], i) ∧
          ((inv k).filing i).record.outcome = .Pass ∧ Pin.own ((inv k).time i) = .Held ⦄ := by
  apply WP.spec_mono (Conform.handoff_checked_implements e c xs)
  intro v hv accepted k hk
  have h := hv.mp accepted
  rw [Calculus.Tri.admits_iff, Calculus.Tri.and_eq_yes, Calculus.Tri.and_eq_yes,
    ← Calculus.Tri.admits_iff (Calculus.universal _ _), Conform.Admit.universal_judged] at h
  have pass := h.2.2.2 _ (List.getElem_mem hk)
  simp only [Option.isNone_iff_eq_none, itemOf_none_iff] at pass
  obtain ⟨rows, hs⟩ := judged k hk pass.1
  let a := inv k
  have selected := Gate.satisfied_only_by_current_pass a.rows a.attested a.statements
  rw [hs, WP.spec_ok] at selected
  obtain ⟨mech, i, hi, current, last, passed⟩ := selected pass.2.2.2
  have fact := GatePremise.eligible_spec (a.filing i).record a.definition a.content
    (a.filing i).sameSet (a.filing i).pins (a.time i) (a.filing i).base
  rw [rows i hi, WP.spec_ok] at fact
  exact ⟨mech, i, hi, Conform.evDeciding_last _ _ i hi current last,
    fact.1.symm.trans passed, (fact.2.2.mp current).2.2.2.1⟩

/-- A complete one-gate handoff with one live, bound pass is accepted. -/
theorem live_singleton_accepted (xs : Slice handoff.Item) (x : handoff.Item) (a : Inventory)
    (one : xs.val = [x]) (defined : x.defined = true) (approved : x.approved = true) (receiverBased : x.based = true)
    (judged : Judged a x) (mechanical : a.attested = false) (size : a.rows.val.length = 1)
    (about : Gate.About a.definition.val a.content.val (a.filing 0).record)
    (same : (a.filing 0).sameSet = true) (held : ∀ p ∈ (a.filing 0).pins.val, p = .Held)
    (live : Pin.own (a.time 0) = .Held)
    (based : (a.filing 0).base.declared = (a.filing 0).base.recorded)
    (baseHeld : (a.filing 0).base.declared = true → (a.filing 0).base.pin = .Held) (pass : (a.filing 0).record.outcome = .Pass) :
    handoff.checked true true xs ⦃ v => v = .Accepted ⦄ := by
  have h0 : 0 < a.rows.val.length := by omega
  have fact := GatePremise.eligible_spec (a.filing 0).record a.definition a.content
    (a.filing 0).sameSet (a.filing 0).pins (a.time 0) (a.filing 0).base
  rw [judged.1 0 h0, WP.spec_ok] at fact
  have hs : (do let r ← gate.state a.rows; gate.standing a.attested r.1 a.statements)
      ⦃ s => s = .Checked .Satisfied ⦄ := by
    step with Gate.state_satisfied_iff as ⟨r, hr⟩
    apply WP.spec_mono (Gate.standing_satisfied_iff a.attested r.1 a.statements)
    intro s h
    exact h.mpr ⟨mechanical, hr.mpr ⟨0, h0, fact.2.2.mpr ⟨about, same, held, live, based, baseHeld⟩,
      by intro j hj hj'; omega, fact.1.trans pass⟩⟩
  rw [judged.2, WP.spec_ok] at hs
  rw [complete_evidence_unchanged]
  apply WP.spec_mono (strict_accepted_iff true xs)
  intro v hv; rw [hv, one]; simp [Passes, defined, approved, receiverBased, hs]

end Writfold.Core.Handoff
