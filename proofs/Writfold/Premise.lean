import Extracted.WritfoldCore.Pin
import Extracted.WritfoldCore.Plan
import Extracted.WritfoldCore.Plan.Premise
import Extracted.WritfoldCore.Types
import Writfold.Bytes
import Writfold.Pin
import Writfold.Plan
import Writfold.Round

/-!
# Premise pins (#257)

Theorems over the Aeneas translation of `writfold_core::pin::revision` and
`writfold_core::plan::premise` (`docs/rfcs/2026-12-02-premise-pins.md`): a
plan step may declare the KB records it relies on, and a premise is one
more pin.

- `revision_spec`, `revision_held_iff`, `revision_unresolved`,
  `revision_empty_never_holds`, `revision_never_aged`,
  `revision_moved_resolved`, `revision_total`: a premise holds exactly when
  the record resolves now and its revision is the one recorded, byte for
  byte; one that does not resolve is unreadable, never moved (law R); an
  empty recorded revision never holds; time never ages a premise.
- `stale_spec`, `unheld_premise_stale`, `stale_refines`,
  `stale_needs_done`, `stale_never_current`, `stale_total`: a done step of
  the newest round reads stale exactly when a gate no longer holds or a
  premise does not hold; one premise that moved or does not resolve is
  enough; with no premises the answer is `round::stale`'s, so a run that
  declares none reads as today; a stale step is done and never the current
  step, so a premise that moved never un-does a step.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Premise

/-! ## `pin::revision` -/

/-- `revision` on the model: unresolved or nothing recorded is unreadable;
otherwise held exactly at the recorded bytes, moved at any other. -/
def revisionOf (r : List U8) : Option (List U8) → pin.Pin
  | none => .Unreadable
  | some n => if r = [] then .Unreadable else if r = n then .Held else .Moved

theorem revision_spec (r : Slice U8) (p : Option (Slice U8)) :
    pin.revision r p ⦃ q => q = revisionOf r.val (p.map (·.val)) ⦄ := by
  unfold pin.revision
  cases p with
  | none => simp [revisionOf]
  | some n =>
    simp only [Option.map_some]
    step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
    split
    · rename_i h
      have : r.val = [] := by simp_all [Slice.length]
      simp [revisionOf, this]
    · rename_i h
      have hne : r.val ≠ [] := by
        intro hn; apply h; rw [he]; simp [Slice.length, hn]
      step with Writfold.Core.same_spec as ⟨ s, hs ⟩
      split
      · rename_i hs'
        have hrn := hs.mp hs'
        simp only [WP.spec_ok, revisionOf, if_neg hne, if_pos hrn]
      · rename_i hs'
        have : r.val ≠ n.val := fun heq => hs' (hs.mpr heq)
        simp [revisionOf, hne, this]

/-- A premise holds exactly when its record resolves now, something was
recorded, and the revision now is the recorded one. -/
theorem revision_held_iff (r : Slice U8) (p : Option (Slice U8)) :
    pin.revision r p ⦃ q => q = .Held ↔ r.val ≠ [] ∧ p.map (·.val) = some r.val ⦄ := by
  apply WP.spec_mono (revision_spec r p)
  intro q hq; subst hq
  cases p with
  | none => simp [revisionOf]
  | some n =>
    simp only [Option.map_some, revisionOf, Option.some.injEq]
    by_cases h0 : r.val = []
    · simp [h0]
    by_cases h1 : r.val = n.val
    · simp [h0, h1]
    · have h2 : ¬ n.val = r.val := fun e => h1 e.symm
      simp [h0, h1, h2]

/-- A premise that does not resolve here (no record, two records, a file
that cannot be read) is unreadable: it never holds and never claims that
the record moved (law R, `unresolved_never_judged`). -/
theorem revision_unresolved (r : Slice U8) :
    pin.revision r none ⦃ q => q = .Unreadable ⦄ := by
  apply WP.spec_mono (revision_spec r none)
  intro q hq; simp [hq, revisionOf]

/-- An empty recorded revision names nothing, so it never holds. -/
theorem revision_empty_never_holds (r : Slice U8) (p : Option (Slice U8)) (h : r.val = []) :
    pin.revision r p ⦃ q => q ≠ .Held ⦄ := by
  apply WP.spec_mono (revision_held_iff r p)
  intro q hq heq; exact (hq.mp heq).1 h

/-- Time never ages a premise: only a revision moves it. -/
theorem revision_never_aged (r : Slice U8) (p : Option (Slice U8)) :
    pin.revision r p ⦃ q => q ≠ .Aged ⦄ := by
  apply WP.spec_mono (revision_spec r p)
  intro q hq; subst hq
  cases p with
  | none => simp [revisionOf]
  | some n =>
    simp only [Option.map_some, revisionOf]
    split <;> (try split) <;> simp

/-- A claim that a premise moved needs a record that resolved now, at
other bytes than the recorded ones. -/
theorem revision_moved_resolved (r : Slice U8) (p : Option (Slice U8)) :
    pin.revision r p ⦃ q => q = .Moved → ∃ n, p = some n ∧ n.val ≠ r.val ⦄ := by
  apply WP.spec_mono (revision_spec r p)
  intro q hq hm; subst hq
  cases p with
  | none => simp [revisionOf] at hm
  | some n =>
    simp only [Option.map_some, revisionOf] at hm
    refine ⟨n, rfl, ?_⟩
    intro heq
    by_cases h0 : r.val = [] <;> simp_all

/-- `revision` never fails, for any input. -/
theorem revision_total (r : Slice U8) (p : Option (Slice U8)) :
    pin.revision r p ⦃ _ => True ⦄ :=
  WP.spec_mono (revision_spec r p) (fun _ _ => trivial)

/-! ## `plan::premise::stale` -/

/-- A done step of the newest round is stale exactly when a gate no longer
holds or a premise does not hold. -/
theorem stale_spec (n : plan.Node) (met : Slice Bool) (sup : Bool) (ps : Slice pin.Pin) :
    plan.premise.stale n met sup ps ⦃ b => b = true ↔
      sup = false ∧ n.done = true ∧ (false ∈ met.val ∨ ∃ p ∈ ps.val, p ≠ .Held) ⦄ := by
  unfold plan.premise.stale
  split
  · rename_i hs; simp [hs]
  · rename_i hs
    have hs' : sup = false := by simpa using hs
    split
    · rename_i hd
      step with Writfold.Core.Round.all_met_spec as ⟨ a, ha ⟩
      step with Writfold.Core.Pin.current_under_spec as ⟨ c, hc ⟩
      simp only [WP.spec_ok, hs', hd, true_and]
      have hnone : (Plan.firstOwed met.val).isNone = true ↔ ∀ x ∈ met.val, x = true := by
        rw [← Plan.firstOwed_none_iff]; cases Plan.firstOwed met.val <;> simp
      have hl : (∀ x ∈ met.val, x = true) ↔ false ∉ met.val := by
        constructor
        · intro h hf; simpa using h false hf
        · intro h x hx
          cases x
          · exact absurd hx h
          · rfl
      have key : (decide (¬ c = true) = true) ↔ ¬ (c = true) := by simp
      rw [key, hc, ha, hnone, hl]
      constructor
      · intro h
        by_cases hf : false ∈ met.val
        · exact Or.inl hf
        · right
          by_contra hn
          apply h
          refine ⟨hf, fun p hp => ?_⟩
          by_contra hne
          exact hn ⟨p, hp, hne⟩
      · rintro (hf | ⟨p, hp, hne⟩) ⟨h1, h2⟩
        · exact h1 hf
        · exact hne (h2 p hp)
    · rename_i hd; simp [hd]

/-- One premise that moved or does not resolve is enough: a done step of
the newest round then reads stale, whatever its gates say. -/
theorem unheld_premise_stale (n : plan.Node) (met : Slice Bool) (ps : Slice pin.Pin)
    (p : pin.Pin) (hd : n.done = true) (hp : p ∈ ps.val) (hne : p ≠ .Held) :
    plan.premise.stale n met false ps ⦃ b => b = true ⦄ := by
  apply WP.spec_mono (stale_spec n met false ps)
  intro b hb
  exact hb.mpr ⟨rfl, hd, Or.inr ⟨p, hp, hne⟩⟩

/-- With no premises the answer is `round::stale`'s for every input: a run
that declares no premise reads exactly as before premises existed. -/
theorem stale_refines (n : plan.Node) (met : Slice Bool) (sup : Bool) (ps : Slice pin.Pin)
    (h : ps.val = []) :
    plan.premise.stale n met sup ps ⦃ b => plan.round.stale n met sup ⦃ c => c = b ⦄ ⦄ := by
  apply WP.spec_mono (stale_spec n met sup ps)
  intro b hb
  apply WP.spec_mono (Writfold.Core.Round.round_stale_total n met sup)
  intro c hc
  rw [h] at hb
  cases b <;> cases c <;> simp_all

/-- A stale step is done: a premise that moved never un-does a step. -/
theorem stale_needs_done (n : plan.Node) (met : Slice Bool) (sup : Bool) (ps : Slice pin.Pin) :
    plan.premise.stale n met sup ps ⦃ b => b = true → n.done = true ⦄ := by
  apply WP.spec_mono (stale_spec n met sup ps)
  intro b hb ht; exact (hb.mp ht).2.1

/-- A stale step is never the current step: the current step reads only
`done` and `skipped`, so a premise that moved never moves it back. -/
theorem stale_never_current (nodes : Slice plan.Node) (i : Nat) (hi : i < nodes.val.length)
    (met : Slice Bool) (sup : Bool) (ps : Slice pin.Pin) :
    plan.premise.stale nodes.val[i] met sup ps ⦃ b => b = true → Plan.cur nodes.val ≠ some i ⦄ := by
  apply WP.spec_mono (stale_needs_done nodes.val[i] met sup ps)
  intro b hb hbt hcur
  have hdone := hb hbt
  obtain ⟨_, hf, _⟩ := (Plan.leastFailing_some_iff _ _ _).mp hcur
  simp [Plan.closedB, hdone] at hf

/-- `premise::stale` never fails, for any input. -/
theorem stale_total (n : plan.Node) (met : Slice Bool) (sup : Bool) (ps : Slice pin.Pin) :
    plan.premise.stale n met sup ps ⦃ _ => True ⦄ :=
  WP.spec_mono (stale_spec n met sup ps) (fun _ _ => trivial)

end Writfold.Core.Premise
