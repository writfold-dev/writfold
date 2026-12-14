import Writfold.Drift
import Writfold.Conform.Premise
import Writfold.Conform.Revision
import Calculus.Drift
/-!
# Two independent readings of a decision (#422)

The comparison settles a revision only in its own domain. The citations
form one universe, not a sample of the displayed details. Both refresh
currency without changing the decision's history.
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.Drift

namespace Writfold.Core.Conform

theorem drift_binding_implements (w : readings.Workflow) (r p : RevisionBytes) :
    readings.binding w r p ⦃ b => factTri b.matches =
      Calculus.settle Calculus.Tri.words (resolved w r p) true
        (if bytesOf p = bytesOf r then .yes else .no) ⦄ := by
  apply WP.spec_mono (binding_spec w r p)
  intro b hb
  rw [hb.1, bindingOf]
  cases hr : resolved w r p with
  | false => exact (Calculus.unresolved_never_judged Calculus.Tri.words true _).symm
  | true =>
    cases w <;> cases r <;> cases p <;> simp [resolved, bytesOf] at hr
    rename_i old now
    obtain ⟨q, hq, hs⟩ := WP.spec_exists (WP.spec_and
      (Premise.revision_spec old (some now)) (pin_revision_implements old (some now)))
    have he : old.val.isEmpty = false := by simpa using hr.1
    simp [Premise.revisionOf, hr.1, he] at hq hs
    change factTri (if old.val = now.val then .Met else .Unmet) =
      Calculus.settle Calculus.Tri.words true true (if now.val = old.val then .yes else .no)
    rw [← hs, hq]
    split <;> rfl

/-- A cut adds one remainder. Both kinds of inconclusive entry map to
unknown but remain distinct in the kernel's counts. -/
def citationTri (x : Entry) : Calculus.Tri := (x.map verdictTri).getD .unknown

theorem drift_evidence_implements (seen : Slice Entry) (cut : Bool) (details : Usize) :
    readings.evidence seen cut details ⦃ e =>
      factTri e.current = Calculus.universal false
        (Calculus.citationMembers (seen.val.map citationTri) cut) ∧
      e.partial = !Calculus.whole
        ((Calculus.citationMembers (seen.val.map citationTri) cut).map (·.1)) ⦄ := by
  apply WP.spec_mono (evidence_spec seen cut details)
  rintro e ⟨⟨_, _, hu, hm⟩, _, hc, _, hp, _⟩
  have hn : Calculus.Tri.no ∈ seen.val.map citationTri ↔ 0 < seen.val.countP stale := by
    have h (x : Entry) : citationTri x = .no ↔ stale x = true := by
      cases x with
      | none => simp [stale, citationTri]
      | some v => cases v <;> simp [citationTri, verdictTri, stale, Revision.currentOf]
    simp only [List.mem_map, List.countP_pos_iff, h]
  have hg : Calculus.Tri.unknown ∈ seen.val.map citationTri ↔
      0 < seen.val.countP doubt ∨ 0 < seen.val.countP Option.isNone := by
    have h (x : Entry) : citationTri x = .unknown ↔ doubt x = true ∨ x.isNone = true := by
      cases x with
      | none => simp [citationTri]
      | some v => cases v <;> simp [citationTri, verdictTri, doubt, Revision.currentOf]
    simp only [List.mem_map, List.countP_pos_iff, h, and_or_left, exists_or]
  constructor
  · have he : seen.val.map citationTri ≠ [] ↔ 0 < seen.val.length := by
      rw [List.length_pos_iff]; simp
    simp only [hc, currency, Calculus.citation_universal, hn, hg, he]
    have := Drift.partition seen.val
    cases cut <;> simp only [Bool.true_eq_false, eq_self, true_and, false_and, ↓reduceIte]
      <;> split_ifs <;> first | rfl | omega
  · rw [Bool.eq_iff_iff, hp, hu, hm, Bool.not_eq_true', ← Bool.not_eq_true,
      Calculus.citation_whole, hg]
    cases cut <;> simp only [Bool.false_eq_true, Bool.true_eq_false] <;> tauto

/-- Law T at both readings, and at each individual verdict feeding the
second. Neither the pin comparison nor any judgment edits history. -/
theorem drift_keeps_history {S : Type} (r : Calculus.Reading S)
    (w : readings.Workflow) (recorded present : RevisionBytes)
    (seen : Slice Entry) (cut : Bool) (details : Usize) :
    (readings.binding w recorded present ⦃ b =>
      (r.refresh (factTri b.matches)).state = r.state ∧
      (r.refresh (factTri b.matches)).manner = r.manner ⦄) ∧
    (readings.evidence seen cut details ⦃ e =>
      (r.refresh (factTri e.current)).state = r.state ∧
      (r.refresh (factTri e.current)).manner = r.manner ⦄) ∧
    ∀ v, some v ∈ seen.val → revision.current v ⦃ f =>
      r.refresh (factTri f) = { r with current := verdictTri v } ∧
      (r.refresh (factTri f)).state = r.state ∧ (r.refresh (factTri f)).manner = r.manner ⦄ := by
  have keep (t : Calculus.Tri) : (r.refresh t).state = r.state ∧
      (r.refresh t).manner = r.manner :=
    ⟨(r.refresh_keeps t).1, (r.refresh_keeps t).2.1⟩
  exact ⟨WP.spec_mono (binding_spec w recorded present) (fun _ _ => keep _),
    WP.spec_mono (evidence_spec seen cut details) (fun _ _ => keep _),
    fun v _ => WP.spec_and (current_implements S r v) (current_keeps_state S r v)⟩

end Writfold.Core.Conform
