import Extracted.WritfoldCore.Readings
import Writfold.Premise
import Writfold.Revision
import Writfold.Extent
/-!
# A decision's acceptance pin and current citations (#422)

Only supplied bytes and verdicts are judged. The loop invariant counts
occurrences, not distinct tokens or displayed rows. A cut is not counted.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Drift

abbrev RevisionBytes := Option (Slice U8)

def bytesOf (r : RevisionBytes) : List U8 := (r.map (·.val)).getD []

def resolved (w : readings.Workflow) (r p : RevisionBytes) : Bool :=
  match w with
  | .V3 => !((bytesOf r).isEmpty || (bytesOf p).isEmpty)
  | _ => false

def legacy : readings.Workflow → RevisionBytes → Bool
  | .Earlier, none => true
  | _, _ => false

def bindingOf (w : readings.Workflow) (r p : RevisionBytes) : readings.Binding :=
  if resolved w r p then
    ⟨if bytesOf r = bytesOf p then .Met else .Unmet, false⟩
  else ⟨.Unknown, !legacy w r⟩

theorem binding_spec (w : readings.Workflow) (r p : RevisionBytes) :
    readings.binding w r p ⦃ b => b = bindingOf w r p ∧
      (b.matches = .Met ↔ resolved w r p = true ∧ bytesOf r = bytesOf p) ∧
      (b.matches = .Unmet ↔ resolved w r p = true ∧ bytesOf r ≠ bytesOf p) ⦄ := by
  have h : readings.binding w r p ⦃ b => b = bindingOf w r p ⦄ := by
    unfold readings.binding
    cases w <;> cases r <;> cases p <;> simp [bindingOf, legacy, resolved, bytesOf]
    rename_i old now
    split
    · rename_i hn; simp [hn]
    · rename_i hn
      simp only [Std.bind_assoc]
      have hp := WP.spec_and (Premise.revision_spec old (some now))
        (WP.spec_and (Premise.revision_held_iff old (some now))
          (Premise.revision_moved_resolved old (some now)))
      step with hp as ⟨q, hq, hh, hm⟩
      cases q with
      | Held =>
        obtain ⟨h0, heq⟩ := hh.mp rfl
        simp only [Option.map_some, Option.some.injEq] at heq
        simp [heq, h0]
      | Moved =>
        obtain ⟨n, h, hneq⟩ := hm rfl
        cases h
        have h0 : old.val ≠ [] := by intro h; simp [Premise.revisionOf, h] at hq
        simp [hn, h0, Ne.symm hneq]
      | Aged | Unreadable =>
        simp [Premise.revisionOf] at hq
        split_ifs at hq <;> simp_all
  apply WP.spec_mono h
  intro b hb
  refine ⟨hb, ?_⟩
  rw [hb]; unfold bindingOf; split_ifs <;> simp_all

theorem binding_total (w : readings.Workflow) (r p : RevisionBytes) :
    readings.binding w r p ⦃ _ => True ⦄ :=
  WP.spec_mono (binding_spec w r p) (fun _ _ => trivial)

theorem binding_unresolved (w : readings.Workflow) (r p : RevisionBytes)
    (h : w ≠ .V3 ∨ bytesOf r = [] ∨ bytesOf p = []) :
    readings.binding w r p ⦃ b => b.matches = .Unknown ⦄ := by
  apply WP.spec_mono (binding_spec w r p)
  intro b hb
  have hr : resolved w r p = false := by cases w <;> simp_all [resolved]; tauto
  simp [hb.1, bindingOf, hr]

theorem binding_partial_iff (w : readings.Workflow) (r p : RevisionBytes) :
    readings.binding w r p ⦃ b => b.partial = true ↔
      b.matches = .Unknown ∧ ¬(w = .Earlier ∧ r = none) ⦄ := by
  apply WP.spec_mono (binding_spec w r p)
  intro b hb
  rw [hb.1]; unfold bindingOf
  split_ifs <;> cases w <;> cases r <;> simp [legacy]

abbrev Entry := Option verdict.Verdict

def fresh (x : Entry) : Bool := match (x.map Revision.currentOf) with | some .Met => true | _ => false
def stale (x : Entry) : Bool := match (x.map Revision.currentOf) with | some .Unmet => true | _ => false
def doubt (x : Entry) : Bool := match (x.map Revision.currentOf) with | some .Unknown => true | _ => false

def counts (xs : List Entry) (f s u m : Usize) : Prop :=
  f.val = xs.countP fresh ∧ s.val = xs.countP stale ∧
  u.val = xs.countP doubt ∧ m.val = xs.countP Option.isNone

theorem partition (xs : List Entry) : xs.countP fresh + xs.countP stale +
    xs.countP doubt + xs.countP Option.isNone = xs.length := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    cases x with
    | none => simp [fresh, stale, doubt] at *; omega
    | some v =>
      cases h : Revision.currentOf v <;>
        simp [fresh, stale, doubt, h] at * <;> omega

def currency (xs : List Entry) (cut : Bool) : guard.Fact :=
  if 0 < xs.countP stale then .Unmet
  else if cut = false ∧ xs.countP doubt = 0 ∧ xs.countP Option.isNone = 0 ∧
      0 < xs.countP fresh then .Met
  else .Unknown

def report (xs : List Entry) (cut : Bool) (details : Nat) (e : readings.Evidence) : Prop :=
  counts xs e.fresh e.stale e.unknown e.unchecked ∧
  e.fresh.val + e.stale.val + e.unknown.val + e.unchecked.val = xs.length ∧
  e.current = currency xs cut ∧
  (e.empty = true ↔ cut = false ∧ xs = []) ∧
  (e.partial = true ↔ cut = true ∨ 0 < e.unknown.val ∨ 0 < e.unchecked.val) ∧
  e.omitted.val = xs.length - details

set_option maxHeartbeats 1200000 in
theorem evidence_spec (seen : Slice Entry) (cut : Bool) (details : Usize) :
    readings.evidence seen cut details ⦃ e => report seen.val cut details.val e ⦄ := by
  have hloop : readings.evidence_loop seen 0#usize 0#usize 0#usize 0#usize 0#usize
      ⦃ r => counts seen.val r.1 r.2.1 r.2.2.1 r.2.2.2 ⦄ := by
    unfold readings.evidence_loop
    apply loop.spec_decr_nat
      (fun p : Usize × Usize × Usize × Usize × Usize => seen.val.length - p.2.2.2.2.val)
      (fun p => p.2.2.2.2.val ≤ seen.val.length ∧
        counts (seen.val.take p.2.2.2.2.val) p.1 p.2.1 p.2.2.1 p.2.2.2.1)
    · rintro ⟨f, s, u, m, i⟩ ⟨hi, hc⟩
      unfold readings.evidence_loop.body
      dsimp only at hi hc ⊢
      split
      · have hil : i.val < seen.val.length := by scalar_tac
        have ht : seen.val.take (i.val + 1) = seen.val.take i.val ++ [seen.val[i.val]] := by
          rw [List.take_add_one, List.getElem?_eq_getElem hil, Option.toList_some]
        obtain ⟨hf, hs, hu, hm⟩ := hc
        have hsum := partition (seen.val.take i.val)
        rw [← hf, ← hs, ← hu, ← hm, List.length_take, Nat.min_eq_left hi] at hsum
        step as ⟨x, hx⟩
        have hx' : x = seen.val[i.val] := by simpa using hx
        rw [← hx'] at ht
        cases x <;> simp only [Std.bind_assoc]
        all_goals try
          step with Revision.current_spec as ⟨a, ha⟩
          cases a <;> simp only [Std.bind_assoc]
        all_goals
          step as ⟨n, hn⟩
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          have hj' : j.val = i.val + 1 := by scalar_tac
          rw [hj', ht]
          simp only [counts, List.countP_append, ← hf, ← hs, ← hu, ← hm]
          simp [fresh, stale, doubt, hn]
          try simp [← ha]
      · have he : i.val = seen.val.length := by scalar_tac
        rw [he, List.take_length] at hc
        exact (WP.spec_ok _).mpr hc
    · simp [counts]
  unfold readings.evidence
  step with hloop as ⟨f, s, u, m, hc⟩
  obtain ⟨hf, hs, hu, hm⟩ := hc
  have hsum := partition seen.val
  rw [← hf, ← hs, ← hu, ← hm] at hsum
  have pos (x : Usize) : x > 0#usize ↔ 0 < x.val := by scalar_tac
  have iteOk {α : Type} (p : Prop) [Decidable p] (a b : α) :
      (if p then ok a else ok b) = ok (if p then a else b) := by split <;> rfl
  simp [report, counts, currency, ← hf, ← hs, ← hu, ← hm, hsum, pos, lift,
    Extent.sat_usize_sub_val, Slice.length, iteOk]

  constructor
  · cases cut <;> simp; split_ifs <;> first | rfl | omega
  · tauto

theorem evidence_total (seen : Slice Entry) (cut : Bool) (details : Usize) :
    readings.evidence seen cut details ⦃ _ => True ⦄ :=
  WP.spec_mono (evidence_spec seen cut details) (fun _ _ => trivial)

def Negative (xs : List Entry) : Prop :=
  ∃ v, some v ∈ xs ∧ Revision.currentOf v = .Unmet

def AllFresh (xs : List Entry) (cut : Bool) : Prop :=
  cut = false ∧ xs ≠ [] ∧ ∀ x ∈ xs, x = some .Fresh

theorem stale_iff (xs : List Entry) : 0 < xs.countP stale ↔ Negative xs := by
  rw [List.countP_pos_iff]
  constructor
  · rintro ⟨_ | v, h, hs⟩
    · cases hs
    refine ⟨v, h, ?_⟩
    cases v <;> simp_all [stale, Revision.currentOf]
  · rintro ⟨v, hv, h⟩; exact ⟨some v, hv, by simp [stale, h]⟩

theorem all_fresh_iff (xs : List Entry) (cut : Bool) :
    AllFresh xs cut ↔ xs.countP stale = 0 ∧ cut = false ∧ xs.countP doubt = 0 ∧
      xs.countP Option.isNone = 0 ∧ 0 < xs.countP fresh := by
  have hall : (∀ x ∈ xs, x = some verdict.Verdict.Fresh) ↔
      xs.countP stale = 0 ∧ xs.countP doubt = 0 ∧ xs.countP Option.isNone = 0 := by
    simp only [List.countP_eq_zero]
    constructor
    · intro h; refine ⟨?_, ?_, ?_⟩ <;> intro x hx <;> rw [h x hx] <;> decide
    · rintro ⟨hs, hu, hm⟩ x hx
      specialize hs x hx; specialize hu x hx; specialize hm x hx
      cases x with
      | none => cases hm rfl
      | some v => cases v <;> simp_all [stale, doubt, Revision.currentOf]
  rw [AllFresh, hall, ← List.length_pos_iff]
  have := partition xs
  constructor
  · rintro ⟨hc, hn, hs, hu, hm⟩; exact ⟨hs, hc, hu, hm, by omega⟩
  · rintro ⟨hs, hc, hu, hm, hf⟩; exact ⟨hc, by omega, hs, hu, hm⟩

theorem current_iff (seen : Slice Entry) (cut : Bool) (details : Usize) :
    readings.evidence seen cut details ⦃ e =>
      (e.current = .Met ↔ AllFresh seen.val cut) ∧
      (e.current = .Unmet ↔ Negative seen.val) ∧
      (e.current = .Unknown ↔ ¬AllFresh seen.val cut ∧ ¬Negative seen.val) ⦄ := by
  apply WP.spec_mono (evidence_spec seen cut details)
  rintro e ⟨_, _, hc, _⟩
  rw [hc, currency, all_fresh_iff, ← stale_iff]
  split_ifs <;> simp_all

theorem witness_survives_gap (seen : Slice Entry) (cut : Bool) (details : Usize)
    (hn : Negative seen.val) (hg : cut = true ∨ none ∈ seen.val ∨
      ∃ v, some v ∈ seen.val ∧ Revision.currentOf v = .Unknown) :
    readings.evidence seen cut details ⦃ e => e.current = .Unmet ∧ e.partial = true ⦄ := by
  apply WP.spec_mono (WP.spec_and (current_iff seen cut details) (evidence_spec seen cut details))
  rintro e ⟨⟨_, hs, _⟩, ⟨_, _, hu, hm⟩, _, _, _, hp, _⟩
  refine ⟨hs.mpr hn, hp.mpr ?_⟩
  rw [hu, hm, List.countP_pos_iff, List.countP_pos_iff]
  rcases hg with h | h | ⟨v, hv, h⟩
  · exact .inl h
  · exact .inr (.inr ⟨none, h, rfl⟩)
  · exact .inr (.inl ⟨some v, hv, by simp [doubt, h]⟩)

theorem detail_independent (seen : Slice Entry) (cut : Bool) (a b : Usize) :
    readings.evidence seen cut a ⦃ e => e.omitted.val = seen.val.length - a.val ∧
      readings.evidence seen cut b ⦃ d => d.omitted.val = seen.val.length - b.val ∧
        d = { e with omitted := d.omitted } ⦄ ⦄ := by
  apply WP.spec_mono (evidence_spec seen cut a)
  rintro e ⟨⟨hf, hs, hu, hm⟩, _, hc, he, hp, ho⟩
  refine ⟨ho, ?_⟩
  apply WP.spec_mono (evidence_spec seen cut b)
  rintro d ⟨⟨hf', hs', hu', hm'⟩, _, hc', he', hp', ho'⟩
  refine ⟨ho', ?_⟩
  rw [hu, hm] at hp
  rw [hu', hm'] at hp'
  cases d; cases e
  congr 1 <;> try first | apply UScalar.eq_of_val_eq | rw [Bool.eq_iff_iff]
  all_goals simp_all

end Writfold.Core.Drift
