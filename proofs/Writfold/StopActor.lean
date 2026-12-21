import Extracted.WritfoldCore.Stopactor
import Writfold.StopAudit
import Writfold.Guard
import Calculus.StopActor

/-!
# Whose stop a stop rule judges, and whose blocks it spends (#709)

Theorems over the Aeneas translation of `writfold_core::stopactor`
(`docs/rfcs/2026-12-19-child-start-and-stop.md`).

- `stop_applies_spec`: without `agents` the main agent's stop only; with
  them `guard::applies`.
- `count_of_spec`: an actor's count is its first entry, or nothing.
- `with_count_spec`: setting an actor's count drops its entries and puts
  the new one last; no other actor's entry is touched.
- `spend_for_spec`: one rule's judgement moves the actor's own count by
  `guard::stop_spend` and nobody else's.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.StopActor

/-- The calculus's count. -/
def cOf (c : stopactor.Count) : Calculus.StopActor.Count := ⟨c.actor.val, c.blocked.val⟩

theorem stop_applies_spec (hasAgents main : Bool) (i e : guard.Fact) :
    stopactor.stop_applies hasAgents main i e ⦃ r =>
      r = if hasAgents then Writfold.Core.Guard.appliesB i e else main ⦄ := by
  unfold stopactor.stop_applies
  cases hasAgents
  · simp [WP.spec_ok]
  · simp only [if_true]
    exact Writfold.Core.Guard.applies_spec i e

theorem count_of_loop_spec (counts : Slice stopactor.Count) (a : U64) (i0 : Usize)
    (hi : i0.val ≤ counts.val.length) :
    stopactor.count_of_loop counts a i0 ⦃ r =>
      r.val = Calculus.StopActor.countOf ((counts.val.drop i0.val).map cOf) a.val ⦄ := by
  unfold stopactor.count_of_loop
  apply loop.spec_decr_nat (fun i : Usize => counts.val.length - i.val)
    (fun i : Usize => i.val ≤ counts.val.length ∧
      Calculus.StopActor.countOf ((counts.val.drop i.val).map cOf) a.val =
        Calculus.StopActor.countOf ((counts.val.drop i0.val).map cOf) a.val)
  · intro i ⟨hi, heq⟩
    unfold stopactor.count_of_loop.body
    dsimp only
    split
    · rename_i hlt
      have hil : i.val < counts.val.length := by scalar_tac
      step as ⟨ c, hc ⟩
      have hd : counts.val.drop i.val = c :: counts.val.drop (i.val + 1) := by
        rw [List.drop_eq_getElem_cons hil, hc]
      rw [hd] at heq
      split
      · rename_i hh
        have hh' : c.actor.val = a.val := by scalar_tac
        simp only [WP.spec_ok]
        rw [← heq]
        simp [Calculus.StopActor.countOf, cOf, hh']
      · rename_i hh
        have hh' : c.actor.val ≠ a.val := by intro e; apply hh; scalar_tac
        step as ⟨ i2, hi2 ⟩
        have hi2' : i2.val = i.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi2', ← heq]
        simp [Calculus.StopActor.countOf, cOf, hh']
    · rename_i hge
      have : i.val = counts.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [← heq, this]
      simp [Calculus.StopActor.countOf]
  · exact ⟨hi, rfl⟩

theorem count_of_spec (counts : Slice stopactor.Count) (a : U64) :
    stopactor.count_of counts a ⦃ r =>
      r.val = Calculus.StopActor.countOf (counts.val.map cOf) a.val ⦄ := by
  unfold stopactor.count_of
  simpa using count_of_loop_spec counts a 0#usize (by simp)


theorem with_count_loop_spec (counts : Slice stopactor.Count) (a : U64)
    (out : alloc.vec.Vec stopactor.Count) (i : Usize)
    (hi : i.val ≤ counts.val.length)
    (hout : out.val.map cOf = ((counts.val.take i.val).map cOf).filter (fun c => c.actor ≠ a.val))
    (hlen : out.val.length ≤ i.val) :
    stopactor.with_count_loop counts a out i ⦃ r =>
      r.val.map cOf = (counts.val.map cOf).filter (fun c => c.actor ≠ a.val) ∧
        r.val.length ≤ counts.val.length ⦄ := by
  unfold stopactor.with_count_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec stopactor.Count × Usize => counts.val.length - p.2.val)
    (fun p : alloc.vec.Vec stopactor.Count × Usize => p.2.val ≤ counts.val.length ∧
      p.1.val.map cOf = ((counts.val.take p.2.val).map cOf).filter (fun c => c.actor ≠ a.val) ∧
      p.1.val.length ≤ p.2.val)
  · intro ⟨out, i⟩ ⟨hi, hout, hlen⟩
    dsimp only at hi hout hlen
    unfold stopactor.with_count_loop.body
    dsimp only
    split
    · rename_i hlt
      have hil : i.val < counts.val.length := by scalar_tac
      step as ⟨ c, hc ⟩
      have htake : (counts.val.take (i.val + 1)).map cOf =
          (counts.val.take i.val).map cOf ++ [cOf c] := by
        rw [List.take_succ, List.map_append]
        simp [List.getElem?_eq_getElem hil, hc]
      split
      · rename_i hne
        have hne' : c.actor.val ≠ a.val := by
          intro e
          have : c.actor = a := by scalar_tac
          simp [this] at hne
        have hmax : out.val.length < Usize.max := by scalar_tac
        apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hmax)
        intro out1 hout1
        step as ⟨ i2, hi2 ⟩
        have hi2' : i2.val = i.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, by simp [hout1]; scalar_tac⟩
        rw [hout1, hi2', htake, List.map_append, hout]
        simp [List.filter_append, cOf, hne']
      · rename_i hne
        have hne' : c.actor.val = a.val := by
          by_contra e
          apply hne
          have : c.actor ≠ a := fun h => e (by rw [h])
          simpa using this
        step as ⟨ i2, hi2 ⟩
        have hi2' : i2.val = i.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi2', htake, hout]
        simp [List.filter_append, cOf, hne']
    · rename_i hge
      have : i.val = counts.val.length := by scalar_tac
      simp only [WP.spec_ok]
      refine ⟨?_, by scalar_tac⟩
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout, hlen⟩


/-- A slice's length is the maximum exactly when it is not below it. -/
theorem len_is_max_iff {α : Type} (s : Slice α) :
    Slice.len s = core.num.Usize.MAX ↔ ¬ s.val.length < Usize.max := by
  have hv : (Slice.len s).val = s.val.length := by simp [Slice.len]
  have hmax : core.num.Usize.MAX.val = Usize.max := UScalar.ofNatCore_val_eq _
  have hle : s.val.length ≤ Usize.max := s.property
  constructor
  · intro h
    have := congrArg (fun x => x.val) h
    simp only [hv, hmax] at this
    omega
  · intro h
    apply UScalar.eq_of_val_eq
    rw [hv, hmax]
    omega

/-- Setting an actor's count: the others' entries in order, then the new one. -/
theorem with_count_spec (counts : Slice stopactor.Count) (a : U64) (n : Usize)
    (hlen : counts.val.length < Usize.max) :
    stopactor.with_count counts a n ⦃ r =>
      r.val.map cOf = Calculus.StopActor.withCount (counts.val.map cOf) a.val n.val ⦄ := by
  unfold stopactor.with_count
  have hnm : ¬ (Slice.len counts = core.num.Usize.MAX) := fun h =>
    (len_is_max_iff counts).mp h hlen
  simp only [hnm, if_false]
  step with with_count_loop_spec counts a (alloc.vec.Vec.new stopactor.Count) 0#usize
    (by simp) (by simp [alloc.vec.Vec.new]) (by simp [alloc.vec.Vec.new]) as ⟨ out, hout, hl ⟩
  have hmax : out.val.length < Usize.max := by scalar_tac
  apply WP.spec_mono (alloc.vec.Vec.push_spec _ _ hmax)
  intro out1 hout1
  rw [hout1, List.map_append, hout]
  simp [Calculus.StopActor.withCount, cOf]

open Calculus.StopActor in
/-- One rule's judgement moves the actor's own count by `stop_spend` and
nobody else's. -/
theorem spend_for_spec (counts : Slice stopactor.Count) (a : U64) (m : guard.Mode) (here : Bool)
    (hlen : counts.val.length < Usize.max) :
    stopactor.spend_for counts a m here ⦃ r =>
      r.val.map cOf = withCount (counts.val.map cOf) a.val
        (Writfold.Core.StopAudit.spendOf m here (countOf (counts.val.map cOf) a.val) Usize.max) ⦄ := by
  unfold stopactor.spend_for
  step with count_of_spec as ⟨ n, hn ⟩
  step with Writfold.Core.StopAudit.stop_spend_spec as ⟨ spent, hs ⟩
  apply WP.spec_mono (with_count_spec counts a spent hlen)
  intro r hr
  rw [hr, hs, hn]

/-- With the length at the maximum `with_count` returns nothing. -/
theorem with_count_at_max (counts : Slice stopactor.Count) (a : U64) (n : Usize)
    (h : ¬ counts.val.length < Usize.max) :
    stopactor.with_count counts a n = ok (alloc.vec.Vec.new stopactor.Count) := by
  unfold stopactor.with_count
  simp [(len_is_max_iff counts).mpr h]

/-- `with_count` never fails. -/
theorem with_count_total (counts : Slice stopactor.Count) (a : U64) (n : Usize) :
    stopactor.with_count counts a n ⦃ _ => True ⦄ := by
  by_cases h : counts.val.length < Usize.max
  · exact WP.spec_mono (with_count_spec counts a n h) (fun _ _ => trivial)
  · rw [with_count_at_max counts a n h]; simp [WP.spec_ok]

/-- `spend_for` never fails. -/
theorem spend_for_total (counts : Slice stopactor.Count) (a : U64) (m : guard.Mode) (here : Bool) :
    stopactor.spend_for counts a m here ⦃ _ => True ⦄ := by
  unfold stopactor.spend_for
  step with count_of_spec as ⟨ n, hn ⟩
  step with Writfold.Core.StopAudit.stop_spend_spec as ⟨ spent, hs ⟩
  exact with_count_total counts a spent

end Writfold.Core.StopActor
