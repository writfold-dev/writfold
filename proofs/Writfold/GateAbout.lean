import Extracted.WritfoldCore.Gate.About
import Extracted.WritfoldCore.Gate.About.Types
import Writfold.Bytes
import Writfold.Gate

/-!
# What a gate run is about (#1214)

Theorems over the Aeneas translation of `writfold_core::gate::about`
(`docs/rfcs/2026-12-24-gate-about.md`).

- `same_spec`, `bound_spec`, `about_bound_iff`: a receipt or a waiver binds
  the subject it recorded and no other (`other_subject_never_bound`,
  `two_subjects_never_share`, `declared_about_requires_record`,
  `undeclared_about_refuses_record`, `about_only_withholds`,
  `no_about_unchanged`, `record_and_about`).
- `fresh_spec`, `file_is_state`, `other_file_never_fresh`: files are the
  state, asked only when a reader gives one.
- `unseen_receipt_spends_withdrawal`, `unbound_withdrawal_covers_nothing`:
  a withdrawal covers its subject only when it is bound and saw every
  receipt about it.
- `unnamed_met_needs_every_subject`, `unmet_is_named`, `named_judges_one`,
  `withdrawal_never_meets`, `withdrawal_needs_another_met`: the answer over
  subjects.

Each theorem a mutant names unfolds the function it is about.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.GateAbout

/-! ## One subject -/

/-- Two subjects are one exactly when both are read and the bytes agree. -/
theorem same_spec (r w : Slice U8) :
    gate.about.same r w ⦃ b => b = true ↔ r.val ≠ [] ∧ w.val ≠ [] ∧ r.val = w.val ⦄ := by
  unfold gate.about.same
  step with core.slice.Slice.is_empty_spec as ⟨ e1, he1 ⟩
  split
  · rename_i h1
    have : r.val = [] := by
      have : r.length = 0 := by simpa [h1] using he1.symm
      simpa [Slice.length] using this
    simp [this]
  · rename_i h1
    have hr : r.val ≠ [] := by
      intro h; apply h1; simp [he1, Slice.length, h]
    step with core.slice.Slice.is_empty_spec as ⟨ e2, he2 ⟩
    split
    · rename_i h2
      have : w.val = [] := by
        have : w.length = 0 := by simpa [h2] using he2.symm
        simpa [Slice.length] using this
      simp [this]
    · rename_i h2
      have hw : w.val ≠ [] := by
        intro h; apply h2; simp [he2, Slice.length, h]
      apply WP.spec_mono (Bytes.same_spec r w)
      intro b hb
      simp [hr, hw, hb]

theorem same_total (r w : Slice U8) : gate.about.same r w ⦃ _ => True ⦄ :=
  WP.spec_mono (same_spec r w) (fun _ _ => trivial)

/-- Bound: this run, this subject, intact, and about what is asked: the
recorded subject when the definition declares names, none when it declares
none. -/
theorem about_bound_iff (sr ss d intact : Bool) (r w : Slice U8) :
    gate.about.bound sr ss d r w intact ⦃ b => b = true ↔
      sr = true ∧ ss = true ∧ intact = true ∧
        (if d then r.val ≠ [] ∧ r.val = w.val else r.val = []) ⦄ := by
  unfold gate.about.bound
  cases d
  · simp only [Bool.false_eq_true, ↓reduceIte, bind_assoc_eq, bind_tc_ok]
    step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
    have he' : e = true ↔ r.val = [] := by
      rw [he]; simp [Slice.length]
    cases e
    · have : r.val ≠ [] := by simpa using he'
      simp only [Bool.and_false]
      apply WP.spec_mono (Gate.bound_spec sr false intact)
      intro b hb; simp [hb, this]
    · have : r.val = [] := he'.mp rfl
      simp only [Bool.and_true]
      apply WP.spec_mono (Gate.bound_spec sr ss intact)
      intro b hb; simp [hb, this, and_assoc]
  · simp only [↓reduceIte]
    step with same_spec as ⟨ a, ha ⟩
    have hiff : a = true ↔ r.val ≠ [] ∧ r.val = w.val := by
      rw [ha]
      exact ⟨fun h => ⟨h.1, h.2.2⟩, fun h => ⟨h.1, h.2 ▸ h.1, h.2⟩⟩
    cases a
    · simp only [Bool.and_false]
      apply WP.spec_mono (Gate.bound_spec sr false intact)
      intro b hb
      have hn : ¬ (r.val ≠ [] ∧ r.val = w.val) := fun h => by simpa using hiff.mpr h
      simp [hb, hn]
    · have h := hiff.mp rfl
      simp only [Bool.and_true]
      apply WP.spec_mono (Gate.bound_spec sr ss intact)
      intro b hb; simp [hb, h, and_assoc]

theorem bound_total (sr ss d intact : Bool) (r w : Slice U8) :
    gate.about.bound sr ss d r w intact ⦃ _ => True ⦄ :=
  WP.spec_mono (about_bound_iff sr ss d intact r w) (fun _ _ => trivial)

/-- A receipt about one subject is never bound for another. -/
theorem other_subject_never_bound (sr ss intact : Bool) (r w : Slice U8) (h : r.val ≠ w.val) :
    gate.about.bound sr ss true r w intact ⦃ b => b = false ⦄ := by
  unfold gate.about.bound
  simp only [↓reduceIte]
  step with same_spec as ⟨ a, ha ⟩
  have : a = false := by
    cases a
    · rfl
    · exact absurd (ha.mp rfl).2.2 h
  subst this
  simp only [Bool.and_false]
  apply WP.spec_mono (Gate.bound_spec sr false intact)
  intro b hb; simp [hb]

/-- No receipt is bound to two subjects. -/
theorem two_subjects_never_share (sr ss intact : Bool) (r one two : Slice U8)
    (h : one.val ≠ two.val) :
    gate.about.bound sr ss true r one intact ⦃ a =>
      gate.about.bound sr ss true r two intact ⦃ b => ¬ (a = true ∧ b = true) ⦄ ⦄ := by
  apply WP.spec_mono (about_bound_iff sr ss true intact r one)
  intro a ha
  apply WP.spec_mono (about_bound_iff sr ss true intact r two)
  rintro b hb ⟨rfl, rfl⟩
  exact h ((ha.mp rfl).2.2.2.2.symm.trans (hb.mp rfl).2.2.2.2)

/-- A definition that declares names binds nothing that recorded none. -/
theorem declared_about_requires_record (sr ss intact : Bool) (r w : Slice U8) (h : r.val = []) :
    gate.about.bound sr ss true r w intact ⦃ b => b = false ⦄ := by
  unfold gate.about.bound
  simp only [↓reduceIte]
  step with same_spec as ⟨ a, ha ⟩
  have : a = false := by
    cases a
    · rfl
    · exact absurd h (ha.mp rfl).1
  subst this
  simp only [Bool.and_false]
  apply WP.spec_mono (Gate.bound_spec sr false intact)
  intro b hb; simp [hb]

/-- A definition that declares no names binds nothing that recorded one. -/
theorem undeclared_about_refuses_record (sr ss intact : Bool) (r w : Slice U8)
    (h : r.val ≠ []) : gate.about.bound sr ss false r w intact ⦃ b => b = false ⦄ := by
  apply WP.spec_mono (about_bound_iff sr ss false intact r w)
  intro b hb
  cases b
  · rfl
  · exact absurd (hb.mp rfl).2.2.2 h

/-- The condition only withholds: what it binds, `gate::bound` binds. -/
theorem about_only_withholds (sr ss d intact : Bool) (r w : Slice U8) :
    gate.about.bound sr ss d r w intact ⦃ b => b = true → (sr && ss && intact) = true ⦄ := by
  unfold gate.about.bound
  cases d
  · simp only [Bool.false_eq_true, ↓reduceIte, bind_assoc_eq, bind_tc_ok]
    step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
    apply WP.spec_mono (Gate.bound_spec sr (ss && e) intact)
    intro b hb h
    rw [hb] at h
    simp only [Bool.and_eq_true] at h ⊢
    exact ⟨⟨h.1.1, h.1.2.1⟩, h.2⟩
  · simp only [↓reduceIte]
    step with same_spec as ⟨ a, ha ⟩
    apply WP.spec_mono (Gate.bound_spec sr (ss && a) intact)
    intro b hb h
    rw [hb] at h
    simp only [Bool.and_eq_true] at h ⊢
    exact ⟨⟨h.1.1, h.1.2.1⟩, h.2⟩

/-- With no names declared and none recorded, the answer is
`gate::bound`'s. -/
theorem no_about_unchanged (sr ss intact : Bool) (r w : Slice U8) (h : r.val = []) :
    gate.about.bound sr ss false r w intact ⦃ b => b = (sr && ss && intact) ⦄ := by
  apply WP.spec_mono (about_bound_iff sr ss false intact r w)
  intro b hb
  rw [Bool.eq_iff_iff, hb]
  simp [h, and_assoc, and_comm]

/-- A gate on a KB record that declares names needs both: the same record
(`same_record`) and the same subject. -/
theorem record_and_about (sr intact : Bool) (ri rd i d r w : Slice U8) :
    (do
      let s ← gate.same_record ri rd i d
      gate.about.bound sr s true r w intact) ⦃ b => b = true →
        ri.val = i.val ∧ rd.val = d.val ∧ r.val = w.val ⦄ := by
  step with Gate.same_record_spec as ⟨ s, hs ⟩
  apply WP.spec_mono (about_bound_iff sr s true intact r w)
  intro b hb h
  have h' := hb.mp h
  exact ⟨(hs.mp h'.2.1).2.2.1, (hs.mp h'.2.1).2.2.2, h'.2.2.2.2⟩

/-! ## The files are state -/

/-- What `file_holds` answers: the name is recorded, every record of it has
this digest, and the digest was read. -/
def Holds (recorded : List gate.about.File) (g : gate.about.File) : Prop :=
  (∃ r ∈ recorded, r.name.val = g.name.val) ∧
    (∀ r ∈ recorded, r.name.val = g.name.val → r.digest.val = g.digest.val) ∧
    g.digest.val ≠ []

theorem file_holds_loop_spec (recorded : Slice gate.about.File) (g : gate.about.File) :
    gate.about.file_holds_loop recorded g false false 0#usize ⦃ p =>
      (p.1 = true ↔ ∃ r ∈ recorded.val, r.name.val = g.name.val) ∧
      (p.2 = false ↔ ∀ r ∈ recorded.val, r.name.val = g.name.val →
        r.digest.val = g.digest.val) ⦄ := by
  unfold gate.about.file_holds_loop
  apply loop.spec_decr_nat
    (fun q : Bool × Bool × Usize => recorded.val.length - q.2.2.val)
    (fun q : Bool × Bool × Usize => q.2.2.val ≤ recorded.val.length ∧
      (q.1 = true ↔ ∃ r ∈ recorded.val.take q.2.2.val, r.name.val = g.name.val) ∧
      (q.2.1 = false ↔ ∀ r ∈ recorded.val.take q.2.2.val, r.name.val = g.name.val →
        r.digest.val = g.digest.val))
  · rintro ⟨named, other, i⟩ ⟨hi, hn, ho⟩
    unfold gate.about.file_holds_loop.body
    dsimp only at hi hn ho ⊢
    split
    · rename_i hlt
      have hl : i.val < recorded.val.length := by scalar_tac
      step as ⟨ f, hf ⟩
      step with Bytes.same_spec as ⟨ b, hb ⟩
      split
      · rename_i hbt
        step with Bytes.same_spec as ⟨ c, hc ⟩
        split <;>
        · step as ⟨ j, hj ⟩
          refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩ <;>
            rw [hj, List.take_succ_eq_append_getElem hl, ← hf] <;>
            simp_all [List.mem_append, or_imp, forall_and]
      · rename_i hbt
        step as ⟨ j, hj ⟩
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩ <;>
          rw [hj, List.take_succ_eq_append_getElem hl, ← hf] <;>
          simp_all [List.mem_append, or_imp, forall_and]
    · rename_i hge
      have : recorded.val.length ≤ i.val := by scalar_tac
      rw [List.take_of_length_le this] at hn ho
      simp only [WP.spec_ok]
      exact ⟨hn, ho⟩
  · simp

theorem file_holds_spec (recorded : Slice gate.about.File) (g : gate.about.File) :
    gate.about.file_holds recorded g ⦃ b => b = true ↔ Holds recorded.val g ⦄ := by
  unfold gate.about.file_holds Holds
  step with file_holds_loop_spec as ⟨ named, other, hn, ho ⟩
  split
  · rename_i h
    split
    · rename_i h2
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_and]
      intro _ hall
      exact absurd (ho.mpr hall) (by simp [h2])
    · rename_i h2
      step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
      simp_all [Slice.length, alloc.vec.Vec.deref]
  · rename_i h
    simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_and]
    intro hex
    exact absurd (hn.mpr hex) h

theorem file_holds_total (recorded : Slice gate.about.File) (g : gate.about.File) :
    gate.about.file_holds recorded g ⦃ _ => True ⦄ :=
  WP.spec_mono (file_holds_spec recorded g) (fun _ _ => trivial)

theorem fresh_loop_spec (recorded given : Slice gate.about.File) :
    gate.about.fresh_loop recorded given 0#usize ⦃ i =>
      i.val ≤ given.val.length ∧
      (∀ g ∈ given.val.take i.val, Holds recorded.val g) ∧
      (∀ h : i.val < given.val.length, ¬ Holds recorded.val given.val[i.val]) ⦄ := by
  unfold gate.about.fresh_loop
  apply loop.spec_decr_nat (fun i : Usize => given.val.length - i.val)
    (fun i : Usize => i.val ≤ given.val.length ∧
      ∀ g ∈ given.val.take i.val, Holds recorded.val g)
  · rintro i ⟨hi, hall⟩
    unfold gate.about.fresh_loop.body
    dsimp only
    split
    · rename_i hlt
      have hl : i.val < given.val.length := by scalar_tac
      step as ⟨ g, hg ⟩
      step with file_holds_spec as ⟨ b, hb ⟩
      split
      · rename_i hbt
        step as ⟨ j, hj ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hj, List.take_succ_eq_append_getElem hl, ← hg]
        intro x hx
        rcases List.mem_append.mp hx with hx | hx
        · exact hall x hx
        · rw [List.mem_singleton.mp hx]; exact hb.mp hbt
      · rename_i hbt
        simp only [WP.spec_ok]
        exact ⟨hi, hall, fun _ h => hbt (hb.mpr (hg ▸ h))⟩
    · rename_i hge
      simp only [WP.spec_ok]
      exact ⟨hi, hall, fun h => absurd h (by scalar_tac)⟩
  · simp

/-- Fresh exactly when every given file holds. -/
theorem fresh_spec (recorded given : Slice gate.about.File) :
    gate.about.fresh recorded given ⦃ b => b = true ↔
      ∀ g ∈ given.val, Holds recorded.val g ⦄ := by
  unfold gate.about.fresh
  step with fresh_loop_spec as ⟨ i, hi, hall, hstop ⟩
  simp only [WP.spec_ok, decide_eq_true_eq]
  constructor
  · intro h
    have : given.val.length ≤ i.val := by scalar_tac
    rwa [List.take_of_length_le this] at hall
  · intro h
    by_contra hn
    have hl : i.val < given.val.length := by scalar_tac
    exact hstop hl (h _ (List.getElem_mem hl))

theorem fresh_total (recorded given : Slice gate.about.File) :
    gate.about.fresh recorded given ⦃ _ => True ⦄ :=
  WP.spec_mono (fresh_spec recorded given) (fun _ _ => trivial)

/-- A reader that gives no file takes the recorded state, whatever was
recorded: files never make its question another one. -/
theorem file_is_state (recorded given : Slice gate.about.File) (h : given.val = []) :
    gate.about.fresh recorded given ⦃ b => b = true ⦄ := by
  unfold gate.about.fresh
  step with fresh_loop_spec as ⟨ i, hi, _, _ ⟩
  have : i.val = 0 := by simpa [h] using hi
  simp only [WP.spec_ok, decide_eq_true_eq]
  scalar_tac

/-- A given file with another digest than the one recorded for its name is
never fresh. -/
theorem other_file_never_fresh (recorded given : Slice gate.about.File)
    (r g : gate.about.File) (hr : r ∈ recorded.val) (hg : g ∈ given.val)
    (hn : r.name.val = g.name.val) (h : r.digest.val ≠ g.digest.val) :
    gate.about.fresh recorded given ⦃ b => b = false ⦄ := by
  unfold gate.about.fresh
  step with fresh_loop_spec as ⟨ i, hi, hall, _ ⟩
  simp only [WP.spec_ok, decide_eq_false_iff_not]
  intro hle
  have : given.val.length ≤ i.val := by scalar_tac
  rw [List.take_of_length_le this] at hall
  exact h ((hall g hg).2.1 r hr hn)

/-! ## A withdrawal -/

/-- Read, and among the digests the withdrawal named. -/
def Seen (seen : List (alloc.vec.Vec U8)) (receipt : List U8) : Prop :=
  receipt ≠ [] ∧ ∃ s ∈ seen, s.val = receipt

theorem among_loop_spec (seen : Slice (alloc.vec.Vec U8)) (receipt : Slice U8) :
    gate.about.among_loop seen receipt 0#usize ⦃ i =>
      i.val ≤ seen.val.length ∧
      (∀ s ∈ seen.val.take i.val, s.val ≠ receipt.val) ∧
      (∀ h : i.val < seen.val.length, seen.val[i.val].val = receipt.val) ⦄ := by
  unfold gate.about.among_loop
  apply loop.spec_decr_nat (fun i : Usize => seen.val.length - i.val)
    (fun i : Usize => i.val ≤ seen.val.length ∧
      ∀ s ∈ seen.val.take i.val, s.val ≠ receipt.val)
  · rintro i ⟨hi, hall⟩
    unfold gate.about.among_loop.body
    dsimp only
    split
    · rename_i hlt
      have hl : i.val < seen.val.length := by scalar_tac
      step as ⟨ s, hs ⟩
      step with Bytes.same_spec as ⟨ b, hb ⟩
      split
      · rename_i hbt
        simp only [WP.spec_ok]
        refine ⟨hi, hall, fun _ => ?_⟩
        rw [← hs]
        simpa [alloc.vec.Vec.deref] using hb.mp hbt
      · rename_i hbt
        step as ⟨ j, hj ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hj, List.take_succ_eq_append_getElem hl, ← hs]
        intro x hx
        rcases List.mem_append.mp hx with hx | hx
        · exact hall x hx
        · rw [List.mem_singleton.mp hx]
          exact fun e => hbt (hb.mpr (by simpa [alloc.vec.Vec.deref] using e))
    · rename_i hge
      simp only [WP.spec_ok]
      exact ⟨hi, hall, fun h => absurd h (by scalar_tac)⟩
  · simp

theorem among_spec (seen : Slice (alloc.vec.Vec U8)) (receipt : Slice U8) :
    gate.about.among seen receipt ⦃ b => b = true ↔ Seen seen.val receipt.val ⦄ := by
  unfold gate.about.among Seen
  step with among_loop_spec as ⟨ i, hi, hall, hstop ⟩
  step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
  have he' : e = true ↔ receipt.val = [] := by
    rw [he]; simp [Slice.length]
  split
  · rename_i h
    simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_and]
    intro hne
    exact absurd (he'.mp h) hne
  · rename_i h
    have hne : receipt.val ≠ [] := fun x => h (he'.mpr x)
    simp only [WP.spec_ok, decide_eq_true_eq]
    constructor
    · intro hlt
      have hl : i.val < seen.val.length := by scalar_tac
      exact ⟨hne, _, List.getElem_mem hl, hstop hl⟩
    · rintro ⟨_, s, hs, e'⟩
      by_contra hn
      have : seen.val.length ≤ i.val := by scalar_tac
      rw [List.take_of_length_le this] at hall
      exact hall s hs e'

theorem among_total (seen : Slice (alloc.vec.Vec U8)) (receipt : Slice U8) :
    gate.about.among seen receipt ⦃ _ => True ⦄ :=
  WP.spec_mono (among_spec seen receipt) (fun _ _ => trivial)

theorem saw_every_loop_spec (seen receipts : Slice (alloc.vec.Vec U8)) :
    gate.about.saw_every_loop seen receipts 0#usize ⦃ i =>
      i.val ≤ receipts.val.length ∧
      (∀ r ∈ receipts.val.take i.val, Seen seen.val r.val) ∧
      (∀ h : i.val < receipts.val.length, ¬ Seen seen.val receipts.val[i.val].val) ⦄ := by
  unfold gate.about.saw_every_loop
  apply loop.spec_decr_nat (fun i : Usize => receipts.val.length - i.val)
    (fun i : Usize => i.val ≤ receipts.val.length ∧
      ∀ r ∈ receipts.val.take i.val, Seen seen.val r.val)
  · rintro i ⟨hi, hall⟩
    unfold gate.about.saw_every_loop.body
    dsimp only
    split
    · rename_i hlt
      have hl : i.val < receipts.val.length := by scalar_tac
      step as ⟨ r, hr ⟩
      step with among_spec as ⟨ b, hb ⟩
      split
      · rename_i hbt
        step as ⟨ j, hj ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hj, List.take_succ_eq_append_getElem hl, ← hr]
        intro x hx
        rcases List.mem_append.mp hx with hx | hx
        · exact hall x hx
        · rw [List.mem_singleton.mp hx]
          simpa [alloc.vec.Vec.deref] using hb.mp hbt
      · rename_i hbt
        simp only [WP.spec_ok]
        refine ⟨hi, hall, fun _ h => hbt (hb.mpr ?_)⟩
        rw [← hr] at h
        simpa [alloc.vec.Vec.deref] using h
    · rename_i hge
      simp only [WP.spec_ok]
      exact ⟨hi, hall, fun h => absurd h (by scalar_tac)⟩
  · simp

theorem saw_every_spec (seen receipts : Slice (alloc.vec.Vec U8)) :
    gate.about.saw_every seen receipts ⦃ b => b = true ↔
      ∀ r ∈ receipts.val, Seen seen.val r.val ⦄ := by
  unfold gate.about.saw_every
  step with saw_every_loop_spec as ⟨ i, hi, hall, hstop ⟩
  simp only [WP.spec_ok, decide_eq_true_eq]
  constructor
  · intro h
    have : receipts.val.length ≤ i.val := by scalar_tac
    rwa [List.take_of_length_le this] at hall
  · intro h
    by_contra hn
    have hl : i.val < receipts.val.length := by scalar_tac
    exact hstop hl (h _ (List.getElem_mem hl))

theorem saw_every_total (seen receipts : Slice (alloc.vec.Vec U8)) :
    gate.about.saw_every seen receipts ⦃ _ => True ⦄ :=
  WP.spec_mono (saw_every_spec seen receipts) (fun _ _ => trivial)

/-- A withdrawal covers its subject exactly when it is bound to it and saw
every receipt about it. -/
theorem withdrawn_spec (sr ss intact : Bool) (r w : Slice U8)
    (seen receipts : Slice (alloc.vec.Vec U8)) :
    gate.about.withdrawn sr ss r w intact seen receipts ⦃ b => b = true ↔
      (sr = true ∧ ss = true ∧ intact = true ∧ r.val ≠ [] ∧ r.val = w.val) ∧
        ∀ x ∈ receipts.val, Seen seen.val x.val ⦄ := by
  unfold gate.about.withdrawn
  step with about_bound_iff as ⟨ b, hb ⟩
  simp only [↓reduceIte] at hb
  split
  · rename_i hbt
    apply WP.spec_mono (saw_every_spec seen receipts)
    intro c hc
    rw [hc]
    exact ⟨fun h => ⟨hb.mp hbt, h⟩, fun h => h.2⟩
  · rename_i hbt
    simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_and]
    intro h
    exact absurd (hb.mpr h) hbt

theorem withdrawn_total (sr ss intact : Bool) (r w : Slice U8)
    (seen receipts : Slice (alloc.vec.Vec U8)) :
    gate.about.withdrawn sr ss r w intact seen receipts ⦃ _ => True ⦄ :=
  WP.spec_mono (withdrawn_spec sr ss intact r w seen receipts) (fun _ _ => trivial)

/-- A receipt the withdrawal did not name spends it, whatever its number and
however many it did name. -/
theorem unseen_receipt_spends_withdrawal (sr ss intact : Bool) (r w : Slice U8)
    (seen receipts : Slice (alloc.vec.Vec U8)) (x : alloc.vec.Vec U8)
    (hx : x ∈ receipts.val) (h : ∀ s ∈ seen.val, s.val ≠ x.val) :
    gate.about.withdrawn sr ss r w intact seen receipts ⦃ b => b = false ⦄ := by
  unfold gate.about.withdrawn
  step with about_bound_iff as ⟨ b, _ ⟩
  split
  · unfold gate.about.saw_every
    step with saw_every_loop_spec as ⟨ i, hi, hall, _ ⟩
    simp only [WP.spec_ok, decide_eq_false_iff_not]
    intro hle
    have : receipts.val.length ≤ i.val := by scalar_tac
    rw [List.take_of_length_le this] at hall
    obtain ⟨_, s, hs, e⟩ := hall x hx
    exact h s hs e
  · simp

/-- A withdrawal that is not intact, or not of this run or subject, covers
nothing. -/
theorem unbound_withdrawal_covers_nothing (sr ss intact : Bool) (r w : Slice U8)
    (seen receipts : Slice (alloc.vec.Vec U8))
    (h : sr = false ∨ ss = false ∨ intact = false ∨ r.val ≠ w.val) :
    gate.about.withdrawn sr ss r w intact seen receipts ⦃ b => b = false ⦄ := by
  unfold gate.about.withdrawn
  step with about_bound_iff as ⟨ b, hb ⟩
  simp only [↓reduceIte] at hb
  split
  · rename_i hbt
    obtain ⟨h1, h2, h3, _, h4⟩ := hb.mp hbt
    rcases h with h | h | h | h
    · simp [h1] at h
    · simp [h2] at h
    · simp [h3] at h
    · exact absurd h4 h
  · simp

/-! ## The answer over subjects -/

/-- Asked about and not met. -/
def Unmet (s : gate.about.Subject) : Prop := s.withdrawn = false ∧ s.met = false

theorem asked_unmet_spec (s : gate.about.Subject) :
    gate.about.asked_unmet s ⦃ b => b = true ↔ Unmet s ⦄ := by
  unfold gate.about.asked_unmet Unmet
  obtain ⟨m, w⟩ := s
  cases m <;> cases w <;> simp [WP.spec_ok]

theorem asked_unmet_total (s : gate.about.Subject) : gate.about.asked_unmet s ⦃ _ => True ⦄ :=
  WP.spec_mono (asked_unmet_spec s) (fun _ _ => trivial)

theorem some_asked_loop_spec (ss : Slice gate.about.Subject) :
    gate.about.some_asked_loop ss 0#usize ⦃ i =>
      i.val ≤ ss.val.length ∧
      (∀ s ∈ ss.val.take i.val, s.withdrawn = true) ∧
      (∀ h : i.val < ss.val.length, ss.val[i.val].withdrawn = false) ⦄ := by
  unfold gate.about.some_asked_loop
  apply loop.spec_decr_nat (fun i : Usize => ss.val.length - i.val)
    (fun i : Usize => i.val ≤ ss.val.length ∧ ∀ s ∈ ss.val.take i.val, s.withdrawn = true)
  · rintro i ⟨hi, hall⟩
    unfold gate.about.some_asked_loop.body
    dsimp only
    split
    · rename_i hlt
      have hl : i.val < ss.val.length := by scalar_tac
      step as ⟨ s, hs ⟩
      split
      · rename_i hw
        step as ⟨ j, hj ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hj, List.take_succ_eq_append_getElem hl, ← hs]
        intro x hx
        rcases List.mem_append.mp hx with hx | hx
        · exact hall x hx
        · rw [List.mem_singleton.mp hx]; exact hw
      · rename_i hw
        simp only [WP.spec_ok]
        exact ⟨hi, hall, fun _ => by rw [← hs]; simpa using hw⟩
    · rename_i hge
      simp only [WP.spec_ok]
      exact ⟨hi, hall, fun h => absurd h (by scalar_tac)⟩
  · simp

theorem some_asked_spec (ss : Slice gate.about.Subject) :
    gate.about.some_asked ss ⦃ b => b = true ↔ ∃ s ∈ ss.val, s.withdrawn = false ⦄ := by
  unfold gate.about.some_asked
  step with some_asked_loop_spec as ⟨ i, hi, hall, hstop ⟩
  simp only [WP.spec_ok, decide_eq_true_eq]
  constructor
  · intro h
    have hl : i.val < ss.val.length := by scalar_tac
    exact ⟨_, List.getElem_mem hl, hstop hl⟩
  · rintro ⟨s, hs, hw⟩
    by_contra hn
    have : ss.val.length ≤ i.val := by scalar_tac
    rw [List.take_of_length_le this] at hall
    simp [hall s hs] at hw

theorem some_asked_total (ss : Slice gate.about.Subject) :
    gate.about.some_asked ss ⦃ _ => True ⦄ :=
  WP.spec_mono (some_asked_spec ss) (fun _ _ => trivial)

theorem named_one_spec (i : Usize) (ss : Slice gate.about.Subject) :
    gate.about.named_one i ss ⦃ a => a =
      match ss.val[i.val]? with
      | none => .NoneYet
      | some s => if s.met then .Met else .Unmet i ⦄ := by
  unfold gate.about.named_one
  dsimp only
  split
  · rename_i h
    have : ss.val.length ≤ i.val := by scalar_tac
    simp [List.getElem?_eq_none this]
  · rename_i h
    have hl : i.val < ss.val.length := by scalar_tac
    step as ⟨ s, hs ⟩
    rw [List.getElem?_eq_getElem hl, ← hs]
    cases hm : s.met <;> simp [hm]

theorem named_one_total (i : Usize) (ss : Slice gate.about.Subject) :
    gate.about.named_one i ss ⦃ _ => True ⦄ :=
  WP.spec_mono (named_one_spec i ss) (fun _ _ => trivial)

/-- The loop stops just past the newest subject that is asked about and not
met, or at 0. -/
theorem all_subjects_loop_spec (ss : Slice gate.about.Subject) (i : Usize)
    (hi : i.val ≤ ss.val.length)
    (hnewer : ∀ j (hj : j < ss.val.length), i.val ≤ j → ¬ Unmet ss.val[j]) :
    gate.about.all_subjects_loop ss i ⦃ r =>
      r.val ≤ ss.val.length ∧
      (∀ j (hj : j < ss.val.length), r.val ≤ j → ¬ Unmet ss.val[j]) ∧
      (0 < r.val → ∃ h : r.val - 1 < ss.val.length, Unmet ss.val[r.val - 1]) ⦄ := by
  unfold gate.about.all_subjects_loop
  apply loop.spec_decr_nat (fun i : Usize => i.val)
    (fun i : Usize => i.val ≤ ss.val.length ∧
      ∀ j (hj : j < ss.val.length), i.val ≤ j → ¬ Unmet ss.val[j])
  · rintro i ⟨hi, hnewer⟩
    unfold gate.about.all_subjects_loop.body
    split
    · rename_i hpos
      step as ⟨ k, hk ⟩
      step as ⟨ s, hs ⟩
      step with asked_unmet_spec as ⟨ b, hb ⟩
      have hl : k.val < ss.val.length := by scalar_tac
      split
      · rename_i hbt
        simp only [WP.spec_ok]
        refine ⟨hi, hnewer, fun _ => ?_⟩
        have e : i.val - 1 = k.val := by scalar_tac
        refine ⟨by omega, ?_⟩
        simp only [e]
        rw [← hs]; exact hb.mp hbt
      · rename_i hbt
        simp only [WP.spec_ok]
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hle
        by_cases e : k.val = j
        · subst e; rw [← hs]; exact fun h => hbt (hb.mpr h)
        · exact hnewer j hj (by scalar_tac)
    · rename_i hpos
      simp only [WP.spec_ok]
      exact ⟨hi, hnewer, fun h => absurd h (by scalar_tac)⟩
  · exact ⟨hi, hnewer⟩

/-- What a reader that names no subject is answered. -/
def AllSpec (l : List gate.about.Subject) (a : gate.about.Answer) : Prop :=
  (∃ i : Usize, a = .Unmet i ∧ ∃ h : i.val < l.length, Unmet l[i.val] ∧
      ∀ j (hj : j < l.length), i.val < j → ¬ Unmet l[j]) ∨
  ((∀ s ∈ l, ¬ Unmet s) ∧
    ((a = .Met ∧ ∃ s ∈ l, s.withdrawn = false) ∨
      (a = .NoneYet ∧ l = []) ∨
      (a = .AllWithdrawn ∧ l ≠ [] ∧ ∀ s ∈ l, s.withdrawn = true)))

theorem all_subjects_spec (ss : Slice gate.about.Subject) :
    gate.about.all_subjects ss ⦃ a => AllSpec ss.val a ⦄ := by
  unfold gate.about.all_subjects
  dsimp only
  step with all_subjects_loop_spec as ⟨ r, hr, hnewer, hstop ⟩
  · simp [Slice.len]
  · intro j hj hle; simp [Slice.len] at hle; omega
  split
  · rename_i hpos
    have h0 : 0 < r.val := by scalar_tac
    obtain ⟨hl, hu⟩ := hstop h0
    step as ⟨ k, hk ⟩
    have e : k.val = r.val - 1 := by scalar_tac
    left
    refine ⟨k, rfl, by omega, by simpa only [e] using hu, ?_⟩
    intro j hj hlt
    exact hnewer j hj (by omega)
  · rename_i hpos
    have h0 : r.val = 0 := by scalar_tac
    have none : ∀ s ∈ ss.val, ¬ Unmet s := by
      intro s hs
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hs
      exact hnewer j hj (by omega)
    step with some_asked_spec as ⟨ b, hb ⟩
    split
    · rename_i hbt
      exact Or.inr ⟨none, Or.inl ⟨rfl, hb.mp hbt⟩⟩
    · rename_i hbt
      have gone : ∀ s ∈ ss.val, s.withdrawn = true := by
        intro s hs
        cases hw : s.withdrawn
        · exact absurd (hb.mpr ⟨s, hs, hw⟩) hbt
        · rfl
      step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
      have he' : e = true ↔ ss.val = [] := by
        rw [he]; simp [Slice.length]
      split
      · rename_i het
        exact Or.inr ⟨none, Or.inr (Or.inl ⟨rfl, he'.mp het⟩)⟩
      · rename_i het
        exact Or.inr ⟨none, Or.inr (Or.inr ⟨rfl, fun x => het (he'.mpr x), gone⟩)⟩

theorem all_subjects_total (ss : Slice gate.about.Subject) :
    gate.about.all_subjects ss ⦃ _ => True ⦄ :=
  WP.spec_mono (all_subjects_spec ss) (fun _ _ => trivial)

theorem answer_spec (named : Option Usize) (ss : Slice gate.about.Subject) :
    gate.about.answer named ss ⦃ a =>
      match named with
      | none => AllSpec ss.val a
      | some i => a =
          match ss.val[i.val]? with
          | none => .NoneYet
          | some s => if s.met then .Met else .Unmet i ⦄ := by
  unfold gate.about.answer
  cases named with
  | none => exact all_subjects_spec ss
  | some i => exact named_one_spec i ss

theorem answer_total (named : Option Usize) (ss : Slice gate.about.Subject) :
    gate.about.answer named ss ⦃ _ => True ⦄ :=
  WP.spec_mono (answer_spec named ss) (fun _ _ => trivial)

/-- A reader that names no subject is answered `Met` only when a subject is
asked about and every one asked about is met. -/
theorem unnamed_met_needs_every_subject (ss : Slice gate.about.Subject) :
    gate.about.answer none ss ⦃ a => a = .Met →
      (∃ s ∈ ss.val, s.withdrawn = false) ∧
        ∀ s ∈ ss.val, s.withdrawn = false → s.met = true ⦄ := by
  unfold gate.about.answer gate.about.all_subjects
  dsimp only
  step with all_subjects_loop_spec as ⟨ r, hr, hnewer, hstop ⟩
  · simp [Slice.len]
  · intro j hj hle; simp [Slice.len] at hle; omega
  split
  · rename_i hpos
    have h0 : 0 < r.val := by scalar_tac
    step as ⟨ k, hk ⟩
    intro h; cases h
  · rename_i hpos
    have h0 : r.val = 0 := by scalar_tac
    step with some_asked_spec as ⟨ b, hb ⟩
    split
    · rename_i hbt
      intro _
      refine ⟨hb.mp hbt, fun s hs hw => ?_⟩
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hs
      cases hm : ss.val[j].met
      · exact absurd ⟨hw, hm⟩ (hnewer j hj (by omega))
      · rfl
    · step with core.slice.Slice.is_empty_spec as ⟨ e, _ ⟩
      split <;> intro h <;> cases h

/-- The subject an unnamed answer names is asked about, not met, and no
newer one is. -/
theorem unmet_is_named (ss : Slice gate.about.Subject) :
    gate.about.answer none ss ⦃ a => ∀ i, a = .Unmet i →
      ∃ h : i.val < ss.val.length, Unmet ss.val[i.val] ∧
        ∀ j (hj : j < ss.val.length), i.val < j → ¬ Unmet ss.val[j] ⦄ := by
  apply WP.spec_mono (answer_spec none ss)
  intro a ha i hi
  rcases ha with ⟨k, rfl, h⟩ | ⟨_, ⟨rfl, _⟩ | ⟨rfl, _⟩ | ⟨rfl, _⟩⟩
  · cases hi; exact h
  · cases hi
  · cases hi
  · cases hi

/-- A reader that names a subject is answered `Met` exactly when that one is
met. -/
theorem named_judges_one (i : Usize) (ss : Slice gate.about.Subject) :
    gate.about.answer (some i) ss ⦃ a => a = .Met ↔
      ∃ s, ss.val[i.val]? = some s ∧ s.met = true ⦄ := by
  unfold gate.about.answer
  dsimp only
  apply WP.spec_mono (named_one_spec i ss)
  intro a ha
  rw [ha]
  cases h : ss.val[i.val]? with
  | none => simp
  | some s => cases hm : s.met <;> simp [hm]

/-- With every subject withdrawn the answer is never `Met`. -/
theorem withdrawal_never_meets (ss : Slice gate.about.Subject)
    (h : ∀ s ∈ ss.val, s.withdrawn = true) :
    gate.about.answer none ss ⦃ a => a ≠ .Met ⦄ := by
  unfold gate.about.answer gate.about.all_subjects gate.about.some_asked
  dsimp only
  step with all_subjects_loop_spec as ⟨ r, hr, hnewer, hstop ⟩
  · simp [Slice.len]
  · intro j hj hle; simp [Slice.len] at hle; omega
  split
  · rename_i hpos
    have h0 : 0 < r.val := by scalar_tac
    step as ⟨ k, hk ⟩
  · step with some_asked_loop_spec as ⟨ i, hi, _, hstop' ⟩
    have : ¬ i < Slice.len ss := by
      intro hlt
      have hl : i.val < ss.val.length := by scalar_tac
      have := h _ (List.getElem_mem hl)
      rw [hstop' hl] at this
      cases this
    simp only [this, ↓reduceIte]
    step with core.slice.Slice.is_empty_spec as ⟨ e, _ ⟩
    split <;> simp

/-- With subjects and every one withdrawn, the answer says so; with none, it
says there is none yet. -/
theorem nothing_asked_says_why (ss : Slice gate.about.Subject)
    (h : ∀ s ∈ ss.val, s.withdrawn = true) :
    gate.about.answer none ss ⦃ a =>
      (ss.val = [] → a = .NoneYet) ∧ (ss.val ≠ [] → a = .AllWithdrawn) ⦄ := by
  unfold gate.about.answer gate.about.all_subjects
  dsimp only
  step with all_subjects_loop_spec as ⟨ r, hr, hnewer, hstop ⟩
  · simp [Slice.len]
  · intro j hj hle; simp [Slice.len] at hle; omega
  split
  · rename_i hpos
    have h0 : 0 < r.val := by scalar_tac
    obtain ⟨hl, hu⟩ := hstop h0
    have := h _ (List.getElem_mem hl)
    rw [hu.1] at this
    cases this
  · step with some_asked_spec as ⟨ b, hb ⟩
    split
    · rename_i hbt
      obtain ⟨s, hs, hw⟩ := hb.mp hbt
      rw [h s hs] at hw
      cases hw
    · step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
      have he' : e = true ↔ ss.val = [] := by
        rw [he]; simp [Slice.length]
      split
      · rename_i het
        exact ⟨fun _ => rfl, fun x => absurd (he'.mp het) x⟩
      · rename_i het
        exact ⟨fun x => absurd (he'.mpr x) het, fun _ => rfl⟩

/-- A yes after a subject is withdrawn rests on another subject that is met
on its own. -/
theorem withdrawal_needs_another_met (ss after : Slice gate.about.Subject) (i : Nat)
    (s : gate.about.Subject) (hi : ss.val[i]? = some s)
    (hw : after.val = ss.val.set i { s with withdrawn := true }) :
    gate.about.answer none after ⦃ a => a = .Met →
      ∃ j t, j ≠ i ∧ ss.val[j]? = some t ∧ t.withdrawn = false ∧ t.met = true ⦄ := by
  apply WP.spec_mono (unnamed_met_needs_every_subject after)
  intro a ha hm
  obtain ⟨⟨u, hu, huw⟩, hall⟩ := ha hm
  have hmet := hall u hu huw
  rw [hw] at hu
  obtain ⟨j, hj⟩ := List.getElem?_of_mem hu
  have hlt : i < ss.val.length := (List.getElem?_eq_some_iff.mp hi).1
  have hne : j ≠ i := by
    intro e
    subst e
    rw [List.getElem?_set_self hlt] at hj
    cases hj
    simp at huw
  rw [List.getElem?_set_ne (Ne.symm hne)] at hj
  exact ⟨j, u, hne, hj, huw, hmet⟩

end Writfold.Core.GateAbout
