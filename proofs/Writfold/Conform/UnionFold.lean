import Extracted.WritfoldCore.Plan
import Extracted.WritfoldCore.Reroute
import Extracted.WritfoldCore.Policy
import Extracted.WritfoldCore.Runs.Fold
import Writfold.Policy
import Calculus.Union

/-!
# Conformance of multi-writer plan & run-state fold kernels (#1775, #1776)

Links the extracted kernels in `plan` (`step_done`, `done_count`), `reroute`
(`in_set`, `window_member`, `kb_changed_since`), `policy`
(`summary_with_unseen_skip`), and `runs::fold` (`seen_in`, `is_change_head`,
`any_head`, `any_open_head`, `record_unseen_by_heads`, `count_unseen`,
`state_of`, `frees_key`, `close_incomplete`) directly to `Calculus.Union`.
-/

namespace Writfold.Core.Conform

open Aeneas Aeneas.Std Result
open writfold_core

/-! ## Pure model projections into `Calculus.Union` -/

/-- Project a list of `U32` to `List Nat`. -/
def u32Nats (xs : List U32) : List Nat :=
  xs.map (fun x => x.val)

/-- Project a list of done step IDs to `List Calculus.Union.Done`. -/
def doneRecs (xs : List U32) : List Calculus.Union.Done :=
  xs.map (fun x => ⟨x.val⟩)

/-- Project an extracted `StateChange` to `Calculus.Union.Change`. -/
def changeOf (sc : runs.fold.StateChange) : Calculus.Union.Change :=
  ⟨sc.id.val, sc.closes, fun x => (u32Nats sc.saw.val).contains x = true⟩

/-- Membership predicate of a `StateChange` slice as `Calculus.Union.Change → Prop`. -/
def hasChange (cs : List runs.fold.StateChange) : Calculus.Union.Change → Prop :=
  fun c => ∃ i, ∃ (hi : i < cs.length), changeOf cs[i] = c

/-- Membership predicate for `incomplete` on a `StateChange` slice. -/
def incompleteOf (cs : List runs.fold.StateChange) : Calculus.Union.Change → Prop :=
  fun c => ∃ i, ∃ (hi : i < cs.length), changeOf cs[i] = c ∧ cs[i].incomplete = true

/-- Project an extracted `FoldState` to `Calculus.Union.Reads`. -/
def foldReadsOf : runs.fold.FoldState → Calculus.Union.Reads
  | .Open => .isOpen
  | .Closed => .closed
  | .ClosedUnseen _ => .closedUnseen

theorem foldReadsOf_onto : ∀ r : Calculus.Union.Reads, ∃ s, foldReadsOf s = r
  | .isOpen => ⟨.Open, rfl⟩
  | .closed => ⟨.Closed, rfl⟩
  | .closedUnseen => ⟨.ClosedUnseen 1#usize, rfl⟩

/-! ## Shared helper lemmas on `u32Nats` -/

private theorem u32_eq_of_val {a b : U32} (h : a.val = b.val) : a = b := by
  scalar_tac

private theorem usize_eq_of_val {a b : Usize} (h : a.val = b.val) : a = b := by
  scalar_tac

private theorem u32Nats_drop_cons (xs : List U32) (i : Nat) (hi : i < xs.length) (v : Nat) :
    (u32Nats (xs.drop i)).contains v =
      ((xs[i].val == v) || (u32Nats (xs.drop (i + 1))).contains v) := by
  rw [List.drop_eq_getElem_cons hi]
  simp only [u32Nats, List.map_cons, List.contains_cons]
  have hcomm : (v == xs[i].val) = (xs[i].val == v) := by
    cases h : (xs[i].val == v) with
    | true => simp [beq_iff_eq.mp h]
    | false =>
      have hne : xs[i].val ≠ v := by intro he; rw [he] at h; simp at h
      simp [Ne.symm hne]
  rw [hcomm]

/-! ## 1. `plan.step_done` and `plan.done_count` (#1775) -/

theorem union_step_done_loop_spec (step : U32) (done_steps : Slice U32) (i : Usize)
    (hi : i.val ≤ done_steps.val.length)
    (hpre : ∀ j, j < i.val → ∀ (hj : j < done_steps.val.length), done_steps.val[j] ≠ step) :
    plan.step_done_loop step done_steps i ⦃ r =>
      r = true ↔ ∃ j, ∃ (hj : j < done_steps.val.length), done_steps.val[j] = step ⦄ := by
  unfold plan.step_done_loop
  apply loop.spec_decr_nat (fun k : Usize => done_steps.val.length - k.val)
    (fun k : Usize => k.val ≤ done_steps.val.length ∧
      ∀ j, j < k.val → ∀ (hj : j < done_steps.val.length), done_steps.val[j] ≠ step)
  · intro k ⟨hk, hpk⟩
    unfold plan.step_done_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < done_steps.val.length := by scalar_tac
      step as ⟨el, hel⟩
      split
      · rename_i heq
        simp only [WP.spec_ok, true_iff]
        exact ⟨k.val, hkl, by simpa [heq] using hel.symm⟩
      · rename_i hne
        step as ⟨k1, hk1⟩
        have hkv : k1.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        intro j hj hj_lt
        by_cases hjk : j < k.val
        · exact hpk j hjk hj_lt
        · have hjeq : j = k.val := by omega
          subst hjeq
          intro hbad
          apply hne
          rw [hel, hbad]
    · rename_i hge
      have hkl : k.val = done_steps.val.length := by scalar_tac
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
      intro ⟨j, hj, hjeq⟩
      exact absurd hjeq (hpk j (by omega) hj)
  · exact ⟨hi, hpre⟩

/-- `plan.step_done` implements `Calculus.Union.StepDone` (`done_stays`, #1775). -/
theorem union_step_done_spec (step : U32) (done_steps : Slice U32) :
    plan.step_done step done_steps ⦃ r =>
      r = true ↔ Calculus.Union.StepDone (fun d => d ∈ doneRecs done_steps.val) step.val ⦄ := by
  unfold plan.step_done
  step with union_step_done_loop_spec step done_steps 0#usize (by simp) (by intro j hj; simp at hj) as ⟨r, hr⟩
  rw [hr]
  constructor
  · intro ⟨j, hj, hget⟩
    refine ⟨⟨step.val⟩, ?_, rfl⟩
    dsimp only [doneRecs]
    rw [List.mem_map]
    exact ⟨done_steps.val[j], List.getElem_mem hj, by rw [hget]⟩
  · intro ⟨d, hmem, hd⟩
    dsimp only [doneRecs] at hmem
    rw [List.mem_map] at hmem
    obtain ⟨x, hx, hxd⟩ := hmem
    obtain ⟨j, hj, hjx⟩ := List.getElem_of_mem hx
    refine ⟨j, hj, u32_eq_of_val ?_⟩
    have : x.val = d.step := congrArg Calculus.Union.Done.step hxd
    rw [hjx]; omega

theorem union_done_count_loop_spec (steps done_steps : Slice U32) (n i : Usize)
    (hi : i.val ≤ steps.val.length)
    (hn : n.val + (steps.val.length - i.val) ≤ Usize.max) :
    plan.done_count_loop steps done_steps n i ⦃ r =>
      r.val = n.val + Calculus.Union.count (u32Nats (steps.val.drop i.val)) (doneRecs done_steps.val) ⦄ := by
  unfold plan.done_count_loop
  apply loop.spec_decr_nat (fun p : Usize × Usize => steps.val.length - p.2.val)
    (fun p : Usize × Usize => p.2.val ≤ steps.val.length ∧
      p.1.val + (steps.val.length - p.2.val) ≤ Usize.max ∧
      p.1.val + Calculus.Union.count (u32Nats (steps.val.drop p.2.val)) (doneRecs done_steps.val) =
      n.val + Calculus.Union.count (u32Nats (steps.val.drop i.val)) (doneRecs done_steps.val))
  · intro ⟨cur_n, cur_i⟩ ⟨h_i, h_n, h_eq⟩
    dsimp only at h_i h_n h_eq
    unfold plan.done_count_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : cur_i.val < steps.val.length := by scalar_tac
      step as ⟨el, hel⟩
      step with union_step_done_spec el done_steps as ⟨b, hb⟩
      have h_any : (doneRecs done_steps.val).any (fun d => d.step == el.val) = b := by
        cases b with
        | true =>
          apply List.any_eq_true.mpr
          obtain ⟨d, hd, hds⟩ := hb.mp rfl
          exact ⟨d, hd, by simp [hds]⟩
        | false =>
          cases h : (doneRecs done_steps.val).any (fun d => d.step == el.val) with
          | false => rfl
          | true =>
            obtain ⟨d, hd, hds⟩ := List.any_eq_true.mp h
            exact Bool.noConfusion (hb.mpr ⟨d, hd, by simpa using hds⟩)
      have hdrop : Calculus.Union.count (u32Nats (steps.val.drop cur_i.val)) (doneRecs done_steps.val) =
          (if b then 1 else 0) +
          Calculus.Union.count (u32Nats (steps.val.drop (cur_i.val + 1))) (doneRecs done_steps.val) := by
        unfold Calculus.Union.count u32Nats
        rw [List.drop_eq_getElem_cons hkl, List.map_cons, List.filter_cons, ← hel, h_any]
        cases b with
        | true => simp [Nat.add_comm]
        | false => simp
      cases b with
      | true =>
        simp only [↓reduceIte]
        step as ⟨n1, hn1⟩
        step as ⟨i1, hi1⟩
        have hnv : n1.val = cur_n.val + 1 := by scalar_tac
        have hiv : i1.val = cur_i.val + 1 := by scalar_tac
        refine ⟨by omega, by omega, ?_, by omega⟩
        simp only [↓reduceIte] at hdrop
        rw [hiv, hnv]; omega
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, bind_ok]
        step as ⟨i1, hi1⟩
        have hiv : i1.val = cur_i.val + 1 := by scalar_tac
        refine ⟨by omega, by omega, ?_, by omega⟩
        simp only [Bool.false_eq_true, ↓reduceIte, Nat.zero_add] at hdrop
        rw [hiv]; omega
    · rename_i hge
      have hkl : cur_i.val = steps.val.length := by scalar_tac
      simp only [WP.spec_ok]
      have hnil : steps.val.drop cur_i.val = [] := List.drop_eq_nil_of_le (by omega)
      rw [hnil] at h_eq
      simp only [u32Nats, List.map_nil, Calculus.Union.count, List.filter_nil, List.length_nil,
        Nat.add_zero] at h_eq
      exact h_eq
  · exact ⟨hi, hn, rfl⟩

/-- `plan.done_count` implements `Calculus.Union.count` (`second_done_counts_nothing`, #1775). -/
theorem union_done_count_spec (steps done_steps : Slice U32) :
    plan.done_count steps done_steps ⦃ r =>
      r.val = Calculus.Union.count (u32Nats steps.val) (doneRecs done_steps.val) ⦄ := by
  unfold plan.done_count
  have hmax : (0#usize).val + (steps.val.length - (0#usize).val) ≤ Usize.max := by
    scalar_tac
  step with union_done_count_loop_spec steps done_steps 0#usize 0#usize (by simp) hmax as ⟨r, hr⟩
  simpa using hr

/-! ## 2. `reroute.in_set`, `reroute.window_member`, `reroute.kb_changed_since` (#1775) -/

theorem union_in_set_loop_spec (id : U32) (set : Slice U32) (i : Usize)
    (hi : i.val ≤ set.val.length) :
    reroute.in_set_loop id set i ⦃ r =>
      r = (u32Nats (set.val.drop i.val)).contains id.val ⦄ := by
  unfold reroute.in_set_loop
  apply loop.spec_decr_nat (fun k : Usize => set.val.length - k.val)
    (fun k : Usize => k.val ≤ set.val.length ∧
      (u32Nats (set.val.drop k.val)).contains id.val =
      (u32Nats (set.val.drop i.val)).contains id.val)
  · intro k ⟨hk, hinv⟩
    unfold reroute.in_set_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < set.val.length := by scalar_tac
      step as ⟨el, hel⟩
      have hstep := u32Nats_drop_cons set.val k.val hkl id.val
      split
      · rename_i heq
        simp only [WP.spec_ok]
        rw [← hinv, hstep, ← hel, heq]
        simp
      · rename_i hne
        step as ⟨k1, hk1⟩
        have hkv : k1.val = k.val + 1 := by scalar_tac
        have hne_val : (set.val[k.val].val == id.val) = false := by
          cases h : (set.val[k.val].val == id.val) with
          | false => rfl
          | true =>
            exfalso; apply hne
            rw [hel]; exact u32_eq_of_val (by simpa using h)
        refine ⟨by omega, ?_, by omega⟩
        rw [← hinv, hstep, hne_val, hkv]
        simp
    · rename_i hge
      have hkl : k.val = set.val.length := by scalar_tac
      simp only [WP.spec_ok]
      have hnil : set.val.drop k.val = [] := List.drop_eq_nil_of_le (by omega)
      rw [← hinv, hnil]
      simp [u32Nats]
  · exact ⟨hi, rfl⟩

theorem union_in_set_spec (id : U32) (set : Slice U32) :
    reroute.in_set id set ⦃ r => r = (u32Nats set.val).contains id.val ⦄ := by
  unfold reroute.in_set
  step with union_in_set_loop_spec id set 0#usize (by simp) as ⟨r, hr⟩
  simpa using hr

/-- `reroute.window_member` implements `Calculus.Union.windowMember` (#1775). -/
theorem union_window_member_spec (record : U32) (prev_saw step_saw : Slice U32) (closed : Bool) :
    reroute.window_member record prev_saw step_saw closed ⦃ r =>
      r = Calculus.Union.windowMember record.val (u32Nats prev_saw.val) (u32Nats step_saw.val) closed ⦄ := by
  unfold reroute.window_member Calculus.Union.windowMember
  cases closed with
  | true =>
    simp only [↓reduceIte]
    step with union_in_set_spec record step_saw as ⟨bs, hbs⟩
    cases bs with
    | true =>
      simp only [↓reduceIte]
      step with union_in_set_spec record prev_saw as ⟨bp, hbp⟩
      simp only [← hbs, ← hbp, Bool.true_and]
      cases bp <;> rfl
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, ← hbs, Bool.false_and]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    step with union_in_set_spec record prev_saw as ⟨bp, hbp⟩
    simp only [← hbp]
    cases bp <;> rfl

/-- `reroute.kb_changed_since` implements `Calculus.Union.kbChangedSince` (#1775). -/
theorem union_kb_changed_since_spec (present : U32) (prev_digests : Slice U32) :
    reroute.kb_changed_since present prev_digests ⦃ r =>
      r = Calculus.Union.kbChangedSince present.val (u32Nats prev_digests.val) ⦄ := by
  unfold reroute.kb_changed_since Calculus.Union.kbChangedSince
  step with core.slice.Slice.is_empty_spec as ⟨e, he⟩
  cases e with
  | true =>
    simp only [↓reduceIte, WP.spec_ok]
    have hnil : prev_digests.val = [] := by
      have h0 : prev_digests.length = 0 := by simpa using he.symm
      exact List.eq_nil_of_length_eq_zero (by simpa [Slice.length] using h0)
    simp [hnil, u32Nats]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    step with union_in_set_spec present prev_digests as ⟨b, hb⟩
    have hne : (u32Nats prev_digests.val).isEmpty = false := by
      cases h : prev_digests.val with
      | nil =>
        have h0 : prev_digests.length = 0 := by simp [Slice.length, h]
        have : false = true := by simp [h0] at he
        exact Bool.noConfusion this
      | cons _ _ => simp [u32Nats]
    simp only [hne, Bool.not_false, Bool.true_and, ← hb]
    cases b <;> rfl

/-! ## 3. `policy.summary_with_unseen_skip` (#1775) -/

/-- `policy.summary_with_unseen_skip` implements `Calculus.Union.unseenSkipComplete` (#1775):
it agrees with `policy.summary` everywhere except turning `Complete` into
`CompleteWithExceptions` whenever `unseen_skip = true`. -/
theorem union_summary_with_unseen_skip_spec
    (closes : Slice policy.Close) (unseen_skip : Bool) (facts : policy.Facts) :
    policy.summary_with_unseen_skip closes unseen_skip facts ⦃ r =>
      ∃ s, Writfold.Core.Policy.SummarySpec closes.val facts s ∧
        ((r == policy.Summary.Complete) =
          Calculus.Union.unseenSkipComplete (s == policy.Summary.Complete) unseen_skip) ∧
        (s ≠ policy.Summary.Complete → r = s) ∧
        (s = policy.Summary.Complete → unseen_skip = true → r = policy.Summary.CompleteWithExceptions) ⦄ := by
  unfold policy.summary_with_unseen_skip
  step with Writfold.Core.Policy.summary_spec closes facts as ⟨s, hs⟩
  cases s with
  | Complete =>
    cases unseen_skip with
    | true =>
      simp only [↓reduceIte, WP.spec_ok]
      exact ⟨.Complete, hs, by decide, fun h => absurd rfl h, fun _ _ => trivial⟩
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
      exact ⟨.Complete, hs, by decide, fun h => absurd rfl h, fun _ h => False.elim h⟩
  | NoPlan =>
    simp only [WP.spec_ok]
    exact ⟨.NoPlan, hs, by simp [Calculus.Union.unseenSkipComplete], fun _ => rfl, fun h => nomatch h⟩
  | Incomplete =>
    simp only [WP.spec_ok]
    exact ⟨.Incomplete, hs, by simp [Calculus.Union.unseenSkipComplete], fun _ => rfl, fun h => nomatch h⟩
  | ClosedIncomplete =>
    simp only [WP.spec_ok]
    exact ⟨.ClosedIncomplete, hs, by simp [Calculus.Union.unseenSkipComplete], fun _ => rfl, fun h => nomatch h⟩
  | PolicyMoved =>
    simp only [WP.spec_ok]
    exact ⟨.PolicyMoved, hs, by simp [Calculus.Union.unseenSkipComplete], fun _ => rfl, fun h => nomatch h⟩
  | CompleteStale =>
    simp only [WP.spec_ok]
    exact ⟨.CompleteStale, hs, by simp [Calculus.Union.unseenSkipComplete], fun _ => rfl, fun h => nomatch h⟩
  | CompleteWithExceptions =>
    simp only [WP.spec_ok]
    exact ⟨.CompleteWithExceptions, hs, by simp [Calculus.Union.unseenSkipComplete], fun _ => rfl, fun h => nomatch h⟩

/-! ## 4. `runs::fold` (`state_of`, `frees_key`, `close_incomplete`, #1776) -/

theorem union_seen_in_loop_spec (id : U32) (saw : Slice U32) (i : Usize)
    (hi : i.val ≤ saw.val.length) :
    runs.fold.seen_in_loop id saw i ⦃ r =>
      r = (u32Nats (saw.val.drop i.val)).contains id.val ⦄ := by
  unfold runs.fold.seen_in_loop
  apply loop.spec_decr_nat (fun k : Usize => saw.val.length - k.val)
    (fun k : Usize => k.val ≤ saw.val.length ∧
      (u32Nats (saw.val.drop k.val)).contains id.val =
      (u32Nats (saw.val.drop i.val)).contains id.val)
  · intro k ⟨hk, hinv⟩
    unfold runs.fold.seen_in_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < saw.val.length := by scalar_tac
      step as ⟨el, hel⟩
      have hstep := u32Nats_drop_cons saw.val k.val hkl id.val
      split
      · rename_i heq
        simp only [WP.spec_ok]
        rw [← hinv, hstep, ← hel, heq]
        simp
      · rename_i hne
        step as ⟨k1, hk1⟩
        have hkv : k1.val = k.val + 1 := by scalar_tac
        have hne_val : (saw.val[k.val].val == id.val) = false := by
          cases h : (saw.val[k.val].val == id.val) with
          | false => rfl
          | true =>
            exfalso; apply hne
            rw [hel]; exact u32_eq_of_val (by simpa using h)
        refine ⟨by omega, ?_, by omega⟩
        rw [← hinv, hstep, hne_val, hkv]
        simp
    · rename_i hge
      have hkl : k.val = saw.val.length := by scalar_tac
      simp only [WP.spec_ok]
      have hnil : saw.val.drop k.val = [] := List.drop_eq_nil_of_le (by omega)
      rw [← hinv, hnil]
      simp [u32Nats]
  · exact ⟨hi, rfl⟩

theorem union_seen_in_spec (id : U32) (saw : Slice U32) :
    runs.fold.seen_in id saw ⦃ r => r = (u32Nats saw.val).contains id.val ⦄ := by
  unfold runs.fold.seen_in
  step with union_seen_in_loop_spec id saw 0#usize (by simp) as ⟨r, hr⟩
  simpa using hr

theorem union_is_change_head_loop_spec (changes : Slice runs.fold.StateChange)
    (id : U32) (j : Usize) (hj : j.val ≤ changes.val.length)
    (hpre : ∀ k, k < j.val → ∀ (hk : k < changes.val.length),
      (u32Nats changes.val[k].saw.val).contains id.val = false) :
    runs.fold.is_change_head_loop changes id j ⦃ r =>
      r = true ↔ ∀ k, ∀ (hk : k < changes.val.length),
        (u32Nats changes.val[k].saw.val).contains id.val = false ⦄ := by
  unfold runs.fold.is_change_head_loop
  apply loop.spec_decr_nat (fun m : Usize => changes.val.length - m.val)
    (fun m : Usize => m.val ≤ changes.val.length ∧
      ∀ k, k < m.val → ∀ (hk : k < changes.val.length),
        (u32Nats changes.val[k].saw.val).contains id.val = false)
  · intro m ⟨hm, hpm⟩
    unfold runs.fold.is_change_head_loop.body
    dsimp only
    split
    · rename_i hlt
      have hml : m.val < changes.val.length := by scalar_tac
      step as ⟨sc, hsc⟩
      step with union_seen_in_spec id (alloc.vec.Vec.deref sc.saw) as ⟨b, hb⟩
      have hb_val : b = (u32Nats changes.val[m.val].saw.val).contains id.val := by
        have hval : (alloc.vec.Vec.deref sc.saw).val = sc.saw.val := by
          simp [alloc.vec.Vec.deref]
        rw [hb, hval, hsc]
      cases b with
      | true =>
        simp only [↓reduceIte, WP.spec_ok, Bool.false_eq_true, false_iff]
        intro hall
        have hfalse := hall m.val hml
        rw [← hb_val] at hfalse
        exact Bool.noConfusion hfalse
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨m1, hm1⟩
        have hmv : m1.val = m.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        intro k hk hk_lt
        by_cases hkm : k < m.val
        · exact hpm k hkm hk_lt
        · have hkeq : k = m.val := by omega
          subst hkeq
          exact hb_val.symm
    · rename_i hge
      have hml : m.val = changes.val.length := by scalar_tac
      simp only [WP.spec_ok, true_iff]
      intro k hk
      exact hpm k (by omega) hk
  · exact ⟨hj, hpre⟩

/-- `runs.fold.is_change_head` implements `Calculus.Union.CHead` (#1776). -/
theorem union_is_change_head_spec (changes : Slice runs.fold.StateChange) (idx : Usize) :
    runs.fold.is_change_head changes idx ⦃ r =>
      r = true ↔ ∃ (hi : idx.val < changes.val.length),
        Calculus.Union.CHead (hasChange changes.val) (changeOf changes.val[idx.val]) ⦄ := by
  unfold runs.fold.is_change_head
  dsimp only
  split
  · rename_i hge
    have : ¬(idx.val < changes.val.length) := by scalar_tac
    simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
    intro ⟨hi, _⟩
    exact absurd hi this
  · rename_i hlt
    have hidx_lt : idx.val < changes.val.length := by scalar_tac
    step as ⟨sc, hsc⟩
    step with union_is_change_head_loop_spec changes sc.id 0#usize (by simp)
      (by intro k hk; simp at hk) as ⟨r, hr⟩
    rw [hr, hsc]
    constructor
    · intro hall
      refine ⟨hidx_lt, ⟨⟨idx.val, hidx_lt, rfl⟩, ?_⟩⟩
      intro d ⟨k, hk, hdk⟩ hsaw
      subst hdk
      have hfalse := hall k hk
      unfold changeOf at hsaw
      dsimp only at hsaw
      rw [hfalse] at hsaw
      exact Bool.noConfusion hsaw
    · intro ⟨_, _, hno⟩ k hk
      cases h : (u32Nats changes.val[k].saw.val).contains changes.val[idx.val].id.val with
      | false => rfl
      | true => exact absurd h (hno (changeOf changes.val[k]) ⟨k, hk, rfl⟩)

theorem union_any_head_loop_spec (changes : Slice runs.fold.StateChange) (i : Usize)
    (hi : i.val ≤ changes.val.length)
    (hpre : ∀ j, j < i.val → ∀ (hj : j < changes.val.length),
      ¬ Calculus.Union.CHead (hasChange changes.val) (changeOf changes.val[j])) :
    runs.fold.any_head_loop changes i ⦃ r =>
      r = true ↔ ∃ c, Calculus.Union.CHead (hasChange changes.val) c ⦄ := by
  unfold runs.fold.any_head_loop
  apply loop.spec_decr_nat (fun k : Usize => changes.val.length - k.val)
    (fun k : Usize => k.val ≤ changes.val.length ∧
      ∀ j, j < k.val → ∀ (hj : j < changes.val.length),
        ¬ Calculus.Union.CHead (hasChange changes.val) (changeOf changes.val[j]))
  · intro k ⟨hk, hpk⟩
    unfold runs.fold.any_head_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < changes.val.length := by scalar_tac
      step with union_is_change_head_spec changes k as ⟨b, hb⟩
      cases b with
      | true =>
        simp only [↓reduceIte, WP.spec_ok, true_iff]
        obtain ⟨_, hhead⟩ := hb.mp rfl
        exact ⟨changeOf changes.val[k.val], hhead⟩
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k1, hk1⟩
        have hkv : k1.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        intro j hj hj_lt
        by_cases hjk : j < k.val
        · exact hpk j hjk hj_lt
        · have hjeq : j = k.val := by omega
          subst hjeq
          intro hhead
          exact Bool.noConfusion (hb.mpr ⟨hj_lt, hhead⟩)
    · rename_i hge
      have hkl : k.val = changes.val.length := by scalar_tac
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
      intro ⟨c, hc⟩
      obtain ⟨j, hj, rfl⟩ := hc.1
      exact absurd hc (hpk j (by omega) hj)
  · exact ⟨hi, hpre⟩

theorem union_any_head_spec (changes : Slice runs.fold.StateChange) :
    runs.fold.any_head changes ⦃ r =>
      r = true ↔ ∃ c, Calculus.Union.CHead (hasChange changes.val) c ⦄ := by
  unfold runs.fold.any_head
  exact union_any_head_loop_spec changes 0#usize (by simp) (by intro j hj; simp at hj)

theorem union_any_open_head_loop_spec (changes : Slice runs.fold.StateChange) (i : Usize)
    (hi : i.val ≤ changes.val.length)
    (hpre : ∀ j, j < i.val → ∀ (hj : j < changes.val.length),
      Calculus.Union.CHead (hasChange changes.val) (changeOf changes.val[j]) →
      changes.val[j].closes = true) :
    runs.fold.any_open_head_loop changes i ⦃ r =>
      r = true ↔ ∃ c, Calculus.Union.CHead (hasChange changes.val) c ∧ c.closes = false ⦄ := by
  unfold runs.fold.any_open_head_loop
  apply loop.spec_decr_nat (fun k : Usize => changes.val.length - k.val)
    (fun k : Usize => k.val ≤ changes.val.length ∧
      ∀ j, j < k.val → ∀ (hj : j < changes.val.length),
        Calculus.Union.CHead (hasChange changes.val) (changeOf changes.val[j]) →
        changes.val[j].closes = true)
  · intro k ⟨hk, hpk⟩
    unfold runs.fold.any_open_head_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < changes.val.length := by scalar_tac
      step with union_is_change_head_spec changes k as ⟨b, hb⟩
      cases b with
      | true =>
        simp only [↓reduceIte]
        step as ⟨sc, hsc⟩
        cases hcl : sc.closes with
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, true_iff]
          obtain ⟨_, hhead⟩ := hb.mp rfl
          have hcl' : (changeOf changes.val[k.val]).closes = false := by
            simp [changeOf, ← hsc, hcl]
          exact ⟨changeOf changes.val[k.val], hhead, hcl'⟩
        | true =>
          simp only [↓reduceIte]
          step as ⟨k1, hk1⟩
          have hkv : k1.val = k.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, by omega⟩
          intro j hj hj_lt hhead
          by_cases hjk : j < k.val
          · exact hpk j hjk hj_lt hhead
          · have hjeq : j = k.val := by omega
            subst hjeq
            rw [← hsc]; exact hcl
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k1, hk1⟩
        have hkv : k1.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        intro j hj hj_lt hhead
        by_cases hjk : j < k.val
        · exact hpk j hjk hj_lt hhead
        · have hjeq : j = k.val := by omega
          subst hjeq
          exact Bool.noConfusion (hb.mpr ⟨hj_lt, hhead⟩)
    · rename_i hge
      have hkl : k.val = changes.val.length := by scalar_tac
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
      intro ⟨c, hc, hcf⟩
      obtain ⟨j, hj, rfl⟩ := hc.1
      have ht := hpk j (by omega) hj hc
      simp [changeOf, ht] at hcf
  · exact ⟨hi, hpre⟩

theorem union_any_open_head_spec (changes : Slice runs.fold.StateChange) :
    runs.fold.any_open_head changes ⦃ r =>
      r = true ↔ ∃ c, Calculus.Union.CHead (hasChange changes.val) c ∧ c.closes = false ⦄ := by
  unfold runs.fold.any_open_head
  exact union_any_open_head_loop_spec changes 0#usize (by simp) (by intro j hj; simp at hj)

theorem union_record_unseen_by_heads_loop_spec (changes : Slice runs.fold.StateChange)
    (record_id : U32) (i : Usize) (hi : i.val ≤ changes.val.length)
    (hpre : ∀ j, j < i.val → ∀ (hj : j < changes.val.length),
      Calculus.Union.CHead (hasChange changes.val) (changeOf changes.val[j]) →
      (changeOf changes.val[j]).saw record_id.val) :
    runs.fold.record_unseen_by_heads_loop changes record_id i ⦃ r =>
      r = true ↔ ∃ c, Calculus.Union.CHead (hasChange changes.val) c ∧ ¬ c.saw record_id.val ⦄ := by
  unfold runs.fold.record_unseen_by_heads_loop
  apply loop.spec_decr_nat (fun k : Usize => changes.val.length - k.val)
    (fun k : Usize => k.val ≤ changes.val.length ∧
      ∀ j, j < k.val → ∀ (hj : j < changes.val.length),
        Calculus.Union.CHead (hasChange changes.val) (changeOf changes.val[j]) →
        (changeOf changes.val[j]).saw record_id.val)
  · intro k ⟨hk, hpk⟩
    unfold runs.fold.record_unseen_by_heads_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < changes.val.length := by scalar_tac
      step with union_is_change_head_spec changes k as ⟨b, hb⟩
      cases b with
      | true =>
        simp only [↓reduceIte]
        step as ⟨sc, hsc⟩
        step with union_seen_in_spec record_id (alloc.vec.Vec.deref sc.saw) as ⟨b1, hb1⟩
        have hb1_val : b1 = (u32Nats changes.val[k.val].saw.val).contains record_id.val := by
          have hval : (alloc.vec.Vec.deref sc.saw).val = sc.saw.val := by
            simp [alloc.vec.Vec.deref]
          rw [hb1, hval, hsc]
        cases b1 with
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, true_iff]
          obtain ⟨_, hhead⟩ := hb.mp rfl
          refine ⟨changeOf changes.val[k.val], hhead, ?_⟩
          unfold changeOf; dsimp only; rw [← hb1_val]; simp
        | true =>
          simp only [↓reduceIte]
          step as ⟨k1, hk1⟩
          have hkv : k1.val = k.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, by omega⟩
          intro j hj hj_lt hhead
          by_cases hjk : j < k.val
          · exact hpk j hjk hj_lt hhead
          · have hjeq : j = k.val := by omega
            subst hjeq
            unfold changeOf; dsimp only; rw [← hb1_val]
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k1, hk1⟩
        have hkv : k1.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        intro j hj hj_lt hhead
        by_cases hjk : j < k.val
        · exact hpk j hjk hj_lt hhead
        · have hjeq : j = k.val := by omega
          subst hjeq
          exact Bool.noConfusion (hb.mpr ⟨hj_lt, hhead⟩)
    · rename_i hge
      have hkl : k.val = changes.val.length := by scalar_tac
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
      intro ⟨c, hc, hns⟩
      obtain ⟨j, hj, rfl⟩ := hc.1
      exact absurd (hpk j (by omega) hj hc) hns
  · exact ⟨hi, hpre⟩

theorem union_record_unseen_by_heads_spec (changes : Slice runs.fold.StateChange) (record_id : U32) :
    runs.fold.record_unseen_by_heads changes record_id ⦃ r =>
      r = true ↔ ∃ c, Calculus.Union.CHead (hasChange changes.val) c ∧ ¬ c.saw record_id.val ⦄ := by
  unfold runs.fold.record_unseen_by_heads
  exact union_record_unseen_by_heads_loop_spec changes record_id 0#usize (by simp) (by intro j hj; simp at hj)

theorem union_count_unseen_loop_spec (changes : Slice runs.fold.StateChange)
    (records : Slice U32) (count k : Usize)
    (hk : k.val ≤ records.val.length)
    (hcnt : count.val + (records.val.length - k.val) ≤ Usize.max) :
    runs.fold.count_unseen_loop changes records count k ⦃ r =>
      r.val = 0 ↔ count.val = 0 ∧
        ∀ m, k.val ≤ m → ∀ (hm : m < records.val.length),
          ∀ c, Calculus.Union.CHead (hasChange changes.val) c → c.saw records.val[m].val ⦄ := by
  unfold runs.fold.count_unseen_loop
  apply loop.spec_decr_nat (fun p : Usize × Usize => records.val.length - p.2.val)
    (fun p : Usize × Usize => p.2.val ≤ records.val.length ∧
      p.1.val + (records.val.length - p.2.val) ≤ Usize.max ∧
      ((p.1.val = 0 ∧ ∀ m, p.2.val ≤ m → ∀ (hm : m < records.val.length),
          ∀ c, Calculus.Union.CHead (hasChange changes.val) c → c.saw records.val[m].val) ↔
       (count.val = 0 ∧ ∀ m, k.val ≤ m → ∀ (hm : m < records.val.length),
          ∀ c, Calculus.Union.CHead (hasChange changes.val) c → c.saw records.val[m].val)))
  · intro ⟨cur_c, cur_k⟩ ⟨h_k, h_le, h_iff⟩
    dsimp only at h_k h_le h_iff
    unfold runs.fold.count_unseen_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : cur_k.val < records.val.length := by scalar_tac
      step as ⟨el, hel⟩
      step with union_record_unseen_by_heads_spec changes el as ⟨b, hb⟩
      cases b with
      | true =>
        simp only [↓reduceIte]
        step as ⟨c1, hc1⟩
        step as ⟨k1, hk1⟩
        have hcv : c1.val = cur_c.val + 1 := by scalar_tac
        have hkv : k1.val = cur_k.val + 1 := by scalar_tac
        refine ⟨by omega, by omega, ?_, by omega⟩
        rw [← h_iff]
        obtain ⟨c_wit, hc_wit, hns_wit⟩ := hb.mp rfl
        constructor
        · intro ⟨hc1z, _⟩; omega
        · intro ⟨_, hall⟩
          have hs := hall cur_k.val (Nat.le_refl _) hkl c_wit hc_wit
          rw [← hel] at hs
          exact absurd hs hns_wit
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, bind_ok]
        step as ⟨k1, hk1⟩
        have hkv : k1.val = cur_k.val + 1 := by scalar_tac
        refine ⟨by omega, by omega, ?_, by omega⟩
        rw [← h_iff]
        constructor
        · intro ⟨hcz, hall⟩
          refine ⟨hcz, fun m hm_ge hm_lt c hc => ?_⟩
          by_cases hmk : m = cur_k.val
          · subst hmk
            by_cases hs : c.saw records.val[cur_k.val].val
            · exact hs
            · rw [← hel] at hs
              exact Bool.noConfusion (hb.mpr ⟨c, hc, hs⟩)
          · exact hall m (by omega) hm_lt c hc
        · intro ⟨hcz, hall⟩
          exact ⟨hcz, fun m hm_ge hm_lt c hc => hall m (by omega) hm_lt c hc⟩
    · rename_i hge
      have hkl : cur_k.val = records.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [← h_iff]
      constructor
      · intro hcz; exact ⟨hcz, fun m hm_ge hm_lt _ _ => by omega⟩
      · intro ⟨hcz, _⟩; exact hcz
  · exact ⟨hk, hcnt, Iff.rfl⟩

theorem union_count_unseen_spec (changes : Slice runs.fold.StateChange) (records : Slice U32) :
    runs.fold.count_unseen changes records ⦃ r =>
      r.val = 0 ↔ ∀ c, Calculus.Union.CHead (hasChange changes.val) c →
        ∀ rec, rec ∈ u32Nats records.val → c.saw rec ⦄ := by
  unfold runs.fold.count_unseen
  have hmax : (0#usize).val + (records.val.length - (0#usize).val) ≤ Usize.max := by
    scalar_tac
  step with union_count_unseen_loop_spec changes records 0#usize 0#usize (by simp) hmax as ⟨r, hr⟩
  rw [hr]
  constructor
  · intro ⟨_, hall⟩ c hc rec hmem
    unfold u32Nats at hmem
    rw [List.mem_map] at hmem
    obtain ⟨x, hx, rfl⟩ := hmem
    obtain ⟨m, hm, hmx⟩ := List.getElem_of_mem hx
    rw [← hmx]
    exact hall m (by scalar_tac) hm c hc
  · intro hall
    refine ⟨by simp, fun m _ hm c hc => hall c hc records.val[m].val ?_⟩
    unfold u32Nats
    rw [List.mem_map]
    exact ⟨records.val[m], List.getElem_mem hm, rfl⟩

/-- `runs.fold.state_of` implements `Calculus.Union.RunOpen` and
`Calculus.Union.RunClosed` (`closed_not_open`, `unseen_record_not_closed`,
`unseen_opening_opens`, #1776). -/
theorem union_state_of_spec (changes : Slice runs.fold.StateChange) (records : Slice U32) :
    runs.fold.state_of changes records ⦃ r =>
      (r = .Open ↔
        (¬ ∃ c, Calculus.Union.CHead (hasChange changes.val) c) ∨
        (∃ c, Calculus.Union.CHead (hasChange changes.val) c ∧ c.closes = false)) ∧
      (r = .Closed ↔
        Calculus.Union.RunClosed (hasChange changes.val) (fun x => x ∈ u32Nats records.val)) ∧
      (Calculus.Union.RunOpen (hasChange changes.val) → r = .Open) ⦄ := by
  unfold runs.fold.state_of
  step with union_any_head_spec changes as ⟨b_any, h_any⟩
  cases b_any with
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, true_iff, reduceCtorEq, false_iff]
    have hno : ¬ ∃ c, Calculus.Union.CHead (hasChange changes.val) c := fun h =>
      Bool.noConfusion (h_any.mpr h)
    refine ⟨Or.inl hno, ?_, fun _ => trivial⟩
    intro ⟨hhead, _, _⟩
    exact absurd hhead hno
  | true =>
    simp only [↓reduceIte]
    have hsome : ∃ c, Calculus.Union.CHead (hasChange changes.val) c := h_any.mp rfl
    step with union_any_open_head_spec changes as ⟨b_open, h_open⟩
    cases b_open with
    | true =>
      simp only [↓reduceIte, WP.spec_ok, true_iff, reduceCtorEq, false_iff]
      have hoh : ∃ c, Calculus.Union.CHead (hasChange changes.val) c ∧ c.closes = false :=
        h_open.mp rfl
      refine ⟨Or.inr hoh, ?_, fun _ => trivial⟩
      intro hcl
      exact absurd (Or.inr hoh) (Calculus.Union.closed_not_open _ _ hcl)
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      have hno_open : ¬ ∃ c, Calculus.Union.CHead (hasChange changes.val) c ∧ c.closes = false :=
        fun h => Bool.noConfusion (h_open.mpr h)
      have hall_close : ∀ c, Calculus.Union.CHead (hasChange changes.val) c → c.closes = true := by
        intro c hc
        cases hcl : c.closes with
        | true => rfl
        | false => exact absurd ⟨c, hc, hcl⟩ hno_open
      step with union_count_unseen_spec changes records as ⟨unseen, h_unseen⟩
      split
      · rename_i hzero
        simp only [WP.spec_ok, reduceCtorEq, false_iff, true_iff]
        have hcov : ∀ c, Calculus.Union.CHead (hasChange changes.val) c →
            ∀ x, x ∈ u32Nats records.val → c.saw x := h_unseen.mp (by rw [hzero]; rfl)
        refine ⟨?_, ⟨hsome, hall_close, hcov⟩, ?_⟩
        · intro h; rcases h with h1 | h2
          · exact absurd hsome h1
          · exact absurd h2 hno_open
        · intro hopen
          rcases hopen with hnone | hoh
          · obtain ⟨c, hc⟩ := hsome; exact absurd ⟨c, hc.1⟩ hnone
          · exact absurd hoh hno_open
      · rename_i hne
        simp only [WP.spec_ok, reduceCtorEq, false_iff]
        have hnz : unseen.val ≠ 0 := fun hv => hne (usize_eq_of_val hv)
        refine ⟨?_, ?_, ?_⟩
        · intro h; rcases h with h1 | h2
          · exact absurd hsome h1
          · exact absurd h2 hno_open
        · intro ⟨_, _, hcov⟩
          exact absurd (h_unseen.mpr hcov) hnz
        · intro hopen
          rcases hopen with hnone | hoh
          · obtain ⟨c, hc⟩ := hsome; exact absurd ⟨c, hc.1⟩ hnone
          · exact absurd hoh hno_open

/-- `runs.fold.frees_key` implements `Calculus.Union.freesKey` (`unseen_keeps_key`, #1776). -/
theorem union_frees_key_spec (state : runs.fold.FoldState) :
    runs.fold.frees_key state ⦃ r => r = Calculus.Union.freesKey (foldReadsOf state) ⦄ := by
  cases state <;> simp [runs.fold.frees_key, foldReadsOf, Calculus.Union.freesKey, WP.spec_ok]

theorem union_close_incomplete_loop_spec (changes : Slice runs.fold.StateChange) (i : Usize)
    (hi : i.val ≤ changes.val.length)
    (hpre : ∀ j, j < i.val → ∀ (hj : j < changes.val.length),
      Calculus.Union.CHead (hasChange changes.val) (changeOf changes.val[j]) →
      changes.val[j].closes = true → changes.val[j].incomplete = false) :
    runs.fold.close_incomplete_loop changes i ⦃ r =>
      r = true ↔
        Calculus.Union.anyCloseIncomplete (hasChange changes.val) (incompleteOf changes.val) ⦄ := by
  unfold runs.fold.close_incomplete_loop
  apply loop.spec_decr_nat (fun k : Usize => changes.val.length - k.val)
    (fun k : Usize => k.val ≤ changes.val.length ∧
      ∀ j, j < k.val → ∀ (hj : j < changes.val.length),
        Calculus.Union.CHead (hasChange changes.val) (changeOf changes.val[j]) →
        changes.val[j].closes = true → changes.val[j].incomplete = false)
  · intro k ⟨hk, hpk⟩
    unfold runs.fold.close_incomplete_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < changes.val.length := by scalar_tac
      step with union_is_change_head_spec changes k as ⟨b, hb⟩
      cases b with
      | true =>
        simp only [↓reduceIte]
        step as ⟨sc, hsc⟩
        cases hcl : sc.closes with
        | true =>
          simp only [↓reduceIte]
          cases hinc : sc.incomplete with
          | true =>
            simp only [↓reduceIte, WP.spec_ok, true_iff]
            obtain ⟨_, hhead⟩ := hb.mp rfl
            have hcl' : (changeOf changes.val[k.val]).closes = true := by
              simp [changeOf, ← hsc, hcl]
            have hinc' : changes.val[k.val].incomplete = true := by
              rw [← hsc]; exact hinc
            exact ⟨changeOf changes.val[k.val], hhead, hcl', ⟨k.val, hkl, rfl, hinc'⟩⟩
          | false =>
            simp only [Bool.false_eq_true, ↓reduceIte]
            step as ⟨k1, hk1⟩
            have hkv : k1.val = k.val + 1 := by scalar_tac
            refine ⟨by omega, ?_, by omega⟩
            intro j hj hj_lt hhead hj_cl
            by_cases hjk : j < k.val
            · exact hpk j hjk hj_lt hhead hj_cl
            · have hjeq : j = k.val := by omega
              subst hjeq; rw [← hsc]; exact hinc
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k1, hk1⟩
          have hkv : k1.val = k.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, by omega⟩
          intro j hj hj_lt hhead hj_cl
          by_cases hjk : j < k.val
          · exact hpk j hjk hj_lt hhead hj_cl
          · have hjeq : j = k.val := by omega
            subst hjeq; rw [← hsc] at hj_cl; rw [hcl] at hj_cl; exact Bool.noConfusion hj_cl
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k1, hk1⟩
        have hkv : k1.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        intro j hj hj_lt hhead hj_cl
        by_cases hjk : j < k.val
        · exact hpk j hjk hj_lt hhead hj_cl
        · have hjeq : j = k.val := by omega
          subst hjeq; exact Bool.noConfusion (hb.mpr ⟨hj_lt, hhead⟩)
    · rename_i hge
      have hkl : k.val = changes.val.length := by scalar_tac
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
      intro ⟨c, hhead, hcl, ⟨j, hj, hceq, hinc⟩⟩
      subst hceq
      have hf := hpk j (by omega) hj hhead hcl
      rw [hf] at hinc
      exact Bool.noConfusion hinc
  · exact ⟨hi, hpre⟩

/-- `runs.fold.close_incomplete` implements `Calculus.Union.anyCloseIncomplete`
(`incomplete_dominates_complete`, #1776). -/
theorem union_close_incomplete_spec (changes : Slice runs.fold.StateChange) :
    runs.fold.close_incomplete changes ⦃ r =>
      r = true ↔
        Calculus.Union.anyCloseIncomplete (hasChange changes.val) (incompleteOf changes.val) ⦄ := by
  unfold runs.fold.close_incomplete
  exact union_close_incomplete_loop_spec changes 0#usize (by simp) (by intro j hj; simp at hj)

end Writfold.Core.Conform
