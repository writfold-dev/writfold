import Calculus.Author
import Writfold.Checklist
import Writfold.Conflict
import Writfold.Current
import Writfold.Decision
import Writfold.Plan
import Writfold.Policy

/-! # Law W (`writfold_core::author`, #1717)

Composed laws over the extracted `gate::statements`, `gate::standing`,
`policy::met`, `plan::skipped`, `checklist::item`, `conflict::live`, and
`decision::step`.
-/

namespace Writfold.Core.Author

open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.Gate

/-! ## Gate statements and standings -/

/-- One statement as filed: Core's `gate.Said` plus who vouches. -/
structure Filed where
  said : gate.Said
  witness : Calculus.Author.Witness

/-- Whether a filed statement counts under the gate's policy. -/
def countsS (pol : Calculus.Author.Class → Calculus.Author.Takes) (f : Filed) : Bool :=
  Calculus.Author.countsStmt pol f.said.attested f.witness

/-- The statements `gate::statements` is given. -/
def counted (pol : Calculus.Author.Class → Calculus.Author.Takes) (l : List Filed) :
    List gate.Said :=
  (Calculus.Author.kept (countsS pol) l).map (·.said)

theorem mem_counted (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (l : List Filed) (s : gate.Said) :
    s ∈ counted pol l ↔ ∃ f ∈ l, countsS pol f = true ∧ f.said = s := by
  simp [counted, Calculus.Author.kept, and_assoc]

/-- Each flag of `gate::statements` is raised only by a statement whose author
the policy takes. -/
theorem counted_statements_spec (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (l : List Filed) (fs : Slice gate.Said) (hfs : fs.val = counted pol l) (d c : Slice U8) :
    gate.statements fs d c ⦃ s =>
      (s.attested_current = true ↔ ∃ f ∈ l,
        Calculus.Author.takes (Calculus.Author.author f.witness) (pol .meets) = true ∧
        f.said.attested = true ∧ AboutS d.val c.val f.said) ∧
      (s.waived_current = true ↔ ∃ f ∈ l,
        Calculus.Author.takes (Calculus.Author.author f.witness) (pol .setsAside) = true ∧
        f.said.attested = false ∧ AboutS d.val c.val f.said) ∧
      (s.attested_any = true ↔ ∃ f ∈ l,
        Calculus.Author.takes (Calculus.Author.author f.witness) (pol .meets) = true ∧
        f.said.attested = true ∧ f.said.bound = true) ⦄ := by
  apply WP.spec_mono (statements_spec fs d c)
  rintro s ⟨hac, hwc, haa⟩
  rw [hfs] at hac hwc haa
  refine ⟨hac.trans ?_, hwc.trans ?_, haa.trans ?_⟩
  · constructor
    · rintro ⟨g, hg, ha, hab⟩
      obtain ⟨f, hf, hk, rfl⟩ := (mem_counted pol l g).mp hg
      refine ⟨f, hf, ?_, ha, hab⟩
      simpa [countsS, ha, Calculus.Author.countsStmt_attested] using hk
    · rintro ⟨f, hf, ht, ha, hab⟩
      refine ⟨f.said, (mem_counted pol l _).mpr ⟨f, hf, ?_, rfl⟩, ha, hab⟩
      simpa [countsS, ha, Calculus.Author.countsStmt_attested] using ht
  · constructor
    · rintro ⟨g, hg, ha, hab⟩
      obtain ⟨f, hf, hk, rfl⟩ := (mem_counted pol l g).mp hg
      refine ⟨f, hf, ?_, ha, hab⟩
      simpa [countsS, ha, Calculus.Author.countsStmt_waived] using hk
    · rintro ⟨f, hf, ht, ha, hab⟩
      refine ⟨f.said, (mem_counted pol l _).mpr ⟨f, hf, ?_, rfl⟩, ha, hab⟩
      simpa [countsS, ha, Calculus.Author.countsStmt_waived] using ht
  · constructor
    · rintro ⟨g, hg, ha, hb⟩
      obtain ⟨f, hf, hk, rfl⟩ := (mem_counted pol l g).mp hg
      refine ⟨f, hf, ?_, ha, hb⟩
      simpa [countsS, ha, Calculus.Author.countsStmt_attested] using hk
    · rintro ⟨f, hf, ht, ha, hb⟩
      refine ⟨f.said, (mem_counted pol l _).mpr ⟨f, hf, ?_, rfl⟩, ha, hb⟩
      simpa [countsS, ha, Calculus.Author.countsStmt_attested] using ht

/-- A statement that does not count changes no standing. -/
theorem untaken_statement_changes_nothing (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (l₁ l₂ : List Filed) (x : Filed) (h : countsS pol x = false) :
    counted pol (l₁ ++ x :: l₂) = counted pol (l₁ ++ l₂) := by
  unfold counted
  rw [Calculus.Author.untaken_changes_nothing (countsS pol) l₁ l₂ x h]

/-- With every author taken the fold is given today's list. -/
theorem all_taken_statements_are_today (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (l : List Filed) (h : ∀ f ∈ l, countsS pol f = true) :
    counted pol l = l.map (·.said) := by
  unfold counted
  rw [Calculus.Author.all_taken_is_today (countsS pol) l h]

/-- A checked gate none of whose waivers comes from a taken author is met
only by its check. -/
theorem untaken_waiver_is_owed (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (l : List Filed) (fs : Slice gate.Said) (hfs : fs.val = counted pol l)
    (d c : Slice U8) (s : gate.State) (a : policy.Accept)
    (h : ∀ f ∈ l, f.said.attested = false →
      Calculus.Author.takes (Calculus.Author.author f.witness) (pol .setsAside) = false) :
    (do let st ← gate.statements fs d c
        let x ← gate.standing false s st
        policy.met x a) ⦃ b => b = true → s = .Satisfied ∧ a.satisfied = true ⦄ := by
  step with counted_statements_spec pol l fs hfs d c as ⟨ st, _, hwc, _ ⟩
  have hw : st.waived_current = false := by
    cases hst : st.waived_current
    · rfl
    · obtain ⟨f, hf, ht, ha, _⟩ := hwc.mp hst
      rw [h f hf ha] at ht
      exact absurd ht (by decide)
  step with standing_spec as ⟨ x, hx ⟩
  apply WP.spec_mono (Writfold.Core.Policy.met_spec x a)
  intro b hb hbt
  have hm := hb.mp hbt
  subst hx
  rcases st with ⟨ac', aa, wc⟩
  simp only at hw
  subst hw
  unfold standingOf at hm
  cases s <;> simp_all

/-- An attested gate none of whose statements comes from a taken author is met
by no attestation. -/
theorem untaken_attestation_never_attests (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (l : List Filed) (fs : Slice gate.Said) (hfs : fs.val = counted pol l)
    (d c : Slice U8) (s : gate.State)
    (h : ∀ f ∈ l, f.said.attested = true →
      Calculus.Author.takes (Calculus.Author.author f.witness) (pol .meets) = false) :
    (do let st ← gate.statements fs d c
        gate.standing true s st) ⦃ x => x ≠ .Attested ∧ x ≠ .Checked .Stale ⦄ := by
  step with counted_statements_spec pol l fs hfs d c as ⟨ st, hac, _, haa ⟩
  have h1 : st.attested_current = false := by
    cases hst : st.attested_current
    · rfl
    · obtain ⟨f, hf, ht, ha, _⟩ := hac.mp hst
      rw [h f hf ha] at ht
      exact absurd ht (by decide)
  have h2 : st.attested_any = false := by
    cases hst : st.attested_any
    · rfl
    · obtain ⟨f, hf, ht, ha, _⟩ := haa.mp hst
      rw [h f hf ha] at ht
      exact absurd ht (by decide)
  apply WP.spec_mono (standing_spec true s st)
  intro x hx
  subst hx
  rcases st with ⟨ac', aa, wc⟩
  simp only at h1 h2
  subst h1; subst h2
  unfold standingOf
  cases wc <;> simp

/-- Counting by author raises no flag that the recorded statements do not raise. -/
theorem counted_raises_no_flag (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (l : List Filed) (fs gs : Slice gate.Said) (hfs : fs.val = counted pol l)
    (hgs : gs.val = l.map (·.said)) (d c : Slice U8) :
    (do let a ← gate.statements fs d c
        let b ← gate.statements gs d c
        ok (a, b)) ⦃ r =>
      (r.1.attested_current = true → r.2.attested_current = true) ∧
      (r.1.waived_current = true → r.2.waived_current = true) ∧
      (r.1.attested_any = true → r.2.attested_any = true) ⦄ := by
  step with counted_statements_spec pol l fs hfs d c as ⟨ a, hac, hwc, haa ⟩
  step with statements_spec gs d c as ⟨ b, hac', hwc', haa' ⟩
  rw [hgs] at hac' hwc' haa'
  refine ⟨fun h => ?_, fun h => ?_, fun h => ?_⟩
  · obtain ⟨f, hf, _, ha, hab⟩ := hac.mp h
    exact hac'.mpr ⟨f.said, List.mem_map.mpr ⟨f, hf, rfl⟩, ha, hab⟩
  · obtain ⟨f, hf, _, ha, hab⟩ := hwc.mp h
    exact hwc'.mpr ⟨f.said, List.mem_map.mpr ⟨f, hf, rfl⟩, ha, hab⟩
  · obtain ⟨f, hf, _, ha, hb⟩ := haa.mp h
    exact haa'.mpr ⟨f.said, List.mem_map.mpr ⟨f, hf, rfl⟩, ha, hb⟩

/-- Under a gate that accepts every standing the author adds no pass. -/
theorem counted_met_was_met (ac : Bool) (s : gate.State) (x y : gate.Statements)
    (h1 : x.attested_current = true → y.attested_current = true)
    (h2 : x.waived_current = true → y.waived_current = true) :
    Met (standingOf ac s x) → Met (standingOf ac s y) := by
  rw [standingOf_met, standingOf_met]
  cases ac
  · simp only [Bool.false_eq_true, ↓reduceIte]
    rintro (h | h)
    · exact Or.inl h
    · exact Or.inr (h2 h)
  · simp only [↓reduceIte]
    rintro (h | h)
    · exact Or.inl (h1 h)
    · exact Or.inr (h2 h)

/-! ## Plan skips -/

/-- A step none of whose skips comes from a taken author is not skipped. -/
theorem untaken_skip_closes_nothing (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (skips : List Calculus.Author.Witness) (locked : Bool)
    (h : ∀ w ∈ skips, Calculus.Author.takes (Calculus.Author.author w) (pol .setsAside) = false) :
    plan.skipped (Calculus.Author.skipRecorded pol skips) locked ⦃ b => b = false ⦄ := by
  apply WP.spec_mono (Writfold.Core.Plan.skipped_spec _ locked)
  intro b hb
  rw [Calculus.Author.untaken_skip_unrecorded pol skips h] at hb
  simp [hb]

/-- The author closes no step that its record alone did not close, and never a locked one. -/
theorem author_closes_no_step (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (skips : List Calculus.Author.Witness) (locked : Bool) :
    plan.skipped (Calculus.Author.skipRecorded pol skips) locked ⦃ b =>
      b = true → skips ≠ [] ∧ locked = false ⦄ := by
  apply WP.spec_mono (Writfold.Core.Plan.skipped_spec _ locked)
  intro b hb hbt
  rw [hb] at hbt
  cases locked
  · refine ⟨?_, rfl⟩
    rintro rfl
    simp [Calculus.Author.skipRecorded, Calculus.Author.kept] at hbt
  · simp at hbt

/-! ## Checklist cover rows -/

/-- The act of a checklist cover outcome. -/
def coverAct : checklist.Outcome → Calculus.Author.Act
  | .Supported => .coverSupported
  | .NoneFound => .coverNoneFound
  | .NotApplicable => .coverNotApplicable
  | .Unsupported => .coverUnsupported

/-- An `unsupported` cover row always counts, whoever filed it. -/
theorem unsupported_cover_always_counts (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (w : Calculus.Author.Witness) :
    Calculus.Author.counts pol (coverAct .Unsupported) w = true :=
  rfl

/-- Filtering a cover row list drops untaken rows so `checklist::item` reads `.Open`
when no cover row counts. -/
theorem untaken_cover_rows_are_open (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (rows : List (checklist.Row × Calculus.Author.Witness))
    (h : ∀ r ∈ rows, Calculus.Author.counts pol (coverAct r.1.outcome) r.2 = false) :
    checklist.item
      ((Calculus.Author.kept (fun r => Calculus.Author.counts pol (coverAct r.1.outcome) r.2) rows).head?.map (·.1))
      ⦃ i => i = .Open ⦄ := by
  have hempty :
      Calculus.Author.kept (fun r => Calculus.Author.counts pol (coverAct r.1.outcome) r.2) rows = [] :=
    Calculus.Author.none_taken_is_empty _ _ h
  rw [hempty]
  simpa [Writfold.Core.Checklist.itemOf] using Writfold.Core.Checklist.item_spec none

/-! ## Readers of `accepted` (`conflict::live` and `decision::step`) -/

/-- The decision state handed to `conflict::live` and `decision::step`: an
acceptance that counts stays `.Accepted`; one that does not reads `.Proposed`. -/
def effectiveState (s : decision.State) (acceptedCounts : Bool) : decision.State :=
  match s with
  | .Accepted => if acceptedCounts then .Accepted else .Proposed
  | other => other

/-- `conflict::live` on the state `author::accepts` gives is today's `.Accepted`
when the acceptance counts, and today's `.Proposed` when it does not. -/
theorem conflict_live_accepted {α : Type} [BEq α]
    (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (k : Calculus.Author.Kept α) (d : Calculus.Author.Decision α) :
    conflict.live (effectiveState .Accepted (Calculus.Author.accepts pol k d)) ⦃ f =>
      (Calculus.Author.accepts pol k d = true → f = Writfold.Core.Conflict.liveOf .Accepted) ∧
      (Calculus.Author.accepts pol k d = false → f = Writfold.Core.Conflict.liveOf .Proposed) ⦄ := by
  apply WP.spec_mono (Writfold.Core.Conflict.live_spec _)
  intro f hf
  cases ha : Calculus.Author.accepts pol k d <;> simp [effectiveState, ha] at hf ⊢ <;> exact hf

/-- `decision::step` on the state `author::accepts` gives is today's `.Accepted`
when the acceptance counts, and today's `.Proposed` when it does not. -/
theorem decision_step_accepted {α : Type} [BEq α]
    (pol : Calculus.Author.Class → Calculus.Author.Takes)
    (k : Calculus.Author.Kept α) (d : Calculus.Author.Decision α) (t : decision.State) :
    decision.step (effectiveState .Accepted (Calculus.Author.accepts pol k d)) t ⦃ r =>
      (Calculus.Author.accepts pol k d = true → r = Writfold.Core.Decision.stepOf .Accepted t) ∧
      (Calculus.Author.accepts pol k d = false → r = Writfold.Core.Decision.stepOf .Proposed t) ⦄ := by
  apply WP.spec_mono (Writfold.Core.Decision.step_spec _ t)
  intro r hr
  cases ha : Calculus.Author.accepts pol k d <;> simp [effectiveState, ha] at hr ⊢ <;> exact hr

end Writfold.Core.Author
