import Extracted.WritfoldCore.Guard.After
import Writfold.Guard
import Calculus.After

/-!
# A file a shell call wrote where a write rule applies (#748)

Theorems over the Aeneas translation of `writfold_core::guard::after`
(`docs/rfcs/2026-12-19-shell-written-files.md`).

- `owed_spec`: the files taken and not judged, in order, as
  `Calculus.After.reported` says, each below the number of files.
- `found_spec`: met when one file is owed; unmet only from two states that
  were both read; unknown otherwise.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.After

theorem filter_range_succ (p : Nat → Bool) (n : Nat) :
    (List.range (n + 1)).filter p =
      (List.range n).filter p ++ (if p n = true then [n] else []) := by
  rw [List.range_succ, List.filter_append]
  simp only [List.filter_cons, List.filter_nil]

/-- The judged entry of file `i`, `false` past the list. -/
theorem covered_spec (judged : Slice Bool) (i : Usize) :
    (if i < judged.len then judged.index_usize i else ok false) ⦃ c =>
      c = judged.val.getD i.val false ⦄ := by
  split
  · rename_i hlt
    have hil : i.val < judged.val.length := by scalar_tac
    step as ⟨ c, hc ⟩
    simp [hc, List.getD_eq_getElem?_getD, List.getElem?_eq_getElem hil]
  · rename_i hge
    have : judged.val.length ≤ i.val := by scalar_tac
    simp [WP.spec_ok, List.getD_eq_getElem?_getD, List.getElem?_eq_none this]

theorem owed_loop_spec (taken judged : Slice Bool) (out : alloc.vec.Vec Std.Usize) (i : Usize)
    (hi : i.val ≤ taken.val.length)
    (hout : out.val.map (fun u => u.val) =
      (List.range i.val).filter fun j => taken.val.getD j false && !(judged.val.getD j false))
    (hlen : out.val.length ≤ i.val) :
    guard.after.owed_loop taken judged out i ⦃ r =>
      r.val.map (fun u => u.val) = Calculus.After.reported taken.val judged.val ⦄ := by
  unfold guard.after.owed_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec Std.Usize × Usize => taken.val.length - p.2.val)
    (fun p : alloc.vec.Vec Std.Usize × Usize => p.2.val ≤ taken.val.length ∧
      p.1.val.map (fun u => u.val) =
        (List.range p.2.val).filter (fun j => taken.val.getD j false && !(judged.val.getD j false)) ∧
      p.1.val.length ≤ p.2.val)
  · intro ⟨out, i⟩ ⟨hi, hout, hlen⟩
    dsimp only at hi hout hlen
    unfold guard.after.owed_loop.body
    dsimp only
    split
    · rename_i hlt
      have hil : i.val < taken.val.length := by scalar_tac
      apply WP.spec_bind (covered_spec judged i)
      intro covered hc
      step as ⟨ b, hb ⟩
      have hb' : taken.val.getD i.val false = b := by
        simp [hb, List.getD_eq_getElem?_getD, List.getElem?_eq_getElem hil]
      have hrange := filter_range_succ
        (fun j => taken.val.getD j false && !(judged.val.getD j false)) i.val
      have hmax : i.val + 1 ≤ Usize.max := by scalar_tac
      have hlen' : out.val.length < Usize.max := by scalar_tac
      cases b <;> cases covered <;> simp only [Bool.false_eq_true, ↓reduceIte]
      all_goals first
        | (apply WP.spec_bind (alloc.vec.Vec.push_spec out i hlen')
           intro out1 hout1
           step as ⟨ i2, hi2 ⟩
           refine ⟨by omega, ?_, by simp only [hout1, List.length_append, List.length_singleton]; omega, by omega⟩
           have hp : (taken.val.getD i.val false && !(judged.val.getD i.val false)) = true := by
             rw [hb', ← hc]; rfl
           rw [hout1, List.map_append, hout, hi2, hrange, hp]
           simp only [↓reduceIte, List.map_cons, List.map_nil])
        | (step as ⟨ i2, hi2 ⟩
           refine ⟨by omega, ?_, by omega, by omega⟩
           have hf : (taken.val.getD i.val false && !(judged.val.getD i.val false)) = false := by
             rw [hb']; first | rfl | (rw [← hc]; rfl)
           rw [hout, hi2, hrange, hf]
           simp only [Bool.false_eq_true, ↓reduceIte, List.append_nil])
    · rename_i hge
      have : i.val = taken.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [hout, this]
      rfl
  · exact ⟨hi, hout, hlen⟩

/-- The report: the files taken and not judged, in order, each below the
number of files. -/
theorem owed_spec (taken judged : Slice Bool) :
    guard.after.owed taken judged ⦃ r =>
      r.val.map (fun u => u.val) = Calculus.After.reported taken.val judged.val ⦄ := by
  unfold guard.after.owed
  exact owed_loop_spec taken judged (alloc.vec.Vec.new Std.Usize) 0#usize (by simp)
    (by simp [alloc.vec.Vec.new]) (by simp [alloc.vec.Vec.new])

/-- Whether a state was read: only `Looked::Read` is. -/
def readB : guard.require.Looked → Bool
  | .Read => true
  | .No => false
  | .Failed => false

/-- Whether the call left an unjudged write: met when a file is owed;
unmet only when both states were read; unknown otherwise. -/
theorem found_spec (before after : guard.require.Looked) (owed : Usize) :
    guard.after.found before after owed ⦃ r =>
      r = if owed.val ≠ 0 then .Met
        else if readB before && readB after then .Unmet else .Unknown ⦄ := by
  unfold guard.after.found
  by_cases h : owed = 0#usize
  · subst h
    cases before <;> cases after <;> simp [WP.spec_ok, readB]
  · have : owed.val ≠ 0 := by scalar_tac
    simp [h, this, WP.spec_ok]

end Writfold.Core.After
