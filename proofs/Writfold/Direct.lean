import Extracted.WritfoldCore.Command.Direct

/-!
# A gate `argv` that is not a program invocation (#228)

Theorems over the Aeneas translation of `writfold_core::command::direct`
(RFC `2026-11-29-unresolved-is-not-no`). `argv` is executed directly, so a
shell operator given to the program as an argument, or a shell word as the
program, names no check.

- `operator_spec`: a word is an operator exactly when it is `&&` or `||`.
- `semicolon_pipe_are_text`: `;` and `|` are never operators.
- `direct_spec`: a shell word first is `ShellWord`; else the answer is
  `Good`: `Program` when no element is an operator, `Operator k` when the
  element at `k` is the first one.
- `direct_program_iff`: `Program` exactly when the first element is no
  shell word and no element is an operator.
- `operator_is_witness`: `Operator k` names an element that is an
  operator, and none before it is.
- `sh_c_program`: `["sh", "-c", s]` is a program for every `s` that is not
  itself `&&` or `||`, so the fix the refusal prints is accepted.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Direct

/-- `&&` or `||`. -/
def Op (w : List U8) : Prop := w = [38#u8, 38#u8] ∨ w = [124#u8, 124#u8]

instance (w : List U8) : Decidable (Op w) := by unfold Op; infer_instance

theorem operator_spec (w : Slice U8) :
    command.direct.operator w ⦃ b => b = true ↔ Op w.val ⦄ := by
  unfold command.direct.operator
  dsimp only
  split
  · rename_i hlen
    have hl : w.val.length = 2 := by scalar_tac
    generalize hv : w.val = l at hl
    rcases l with _ | ⟨b0, _ | ⟨b1, _ | ⟨b2, l⟩⟩⟩ <;> simp at hl
    have h0 : (w.index_usize 0#usize) = ok b0 := by
      unfold Slice.index_usize; simp [hv]
    have h1 : (w.index_usize 1#usize) = ok b1 := by
      unfold Slice.index_usize; simp [hv]
    simp only [h0, h1]
    by_cases a0 : b0 = 38#u8 <;> by_cases a1 : b1 = 38#u8 <;>
      by_cases c0 : b0 = 124#u8 <;> by_cases c1 : b1 = 124#u8 <;>
        simp_all [Op]
  · rename_i hlen
    simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
    rintro (h | h) <;> (have := congrArg List.length h; simp at this; scalar_tac)

/-- `;` and `|` are text a program can be given. -/
theorem semicolon_pipe_are_text (w : Slice U8) (h : w.val = [59#u8] ∨ w.val = [124#u8]) :
    command.direct.operator w ⦃ b => b = false ⦄ := by
  apply WP.spec_mono (operator_spec w)
  intro b hb
  cases b
  · rfl
  · have := hb.mp rfl
    rcases h with h | h <;> rcases this with h' | h' <;> rw [h] at h' <;> simp at h'

/-- What `direct` answers when the first element is no shell word. -/
def Good (argv : List (alloc.vec.Vec U8)) : command.direct.Direct → Prop
  | .Program => ∀ j (h : j < argv.length), ¬ Op argv[j].val
  | .Operator k => ∃ h : k.val < argv.length, Op argv[k.val].val ∧
      ∀ j (_hj : j < k.val) (hl : j < argv.length), ¬ Op argv[j].val
  | .ShellWord => False

theorem direct_loop_spec (argv : Slice (alloc.vec.Vec U8)) (i : Usize)
    (hi : i.val ≤ argv.val.length)
    (hbefore : ∀ j (_hj : j < i.val) (hl : j < argv.val.length), ¬ Op argv.val[j].val) :
    command.direct.direct_loop argv i ⦃ d => Good argv.val d ⦄ := by
  unfold command.direct.direct_loop
  apply loop.spec_decr_nat
    (fun j : Usize => argv.val.length - j.val)
    (fun j : Usize => j.val ≤ argv.val.length ∧
      ∀ k (hk : k < j.val) (hl : k < argv.val.length), ¬ Op argv.val[k].val)
  · rintro j ⟨hj, hb⟩
    unfold command.direct.direct_loop.body
    dsimp only
    split
    · rename_i hlt
      have hjl : j.val < argv.val.length := by scalar_tac
      step as ⟨ v, hv ⟩
      step with operator_spec as ⟨ b, hb' ⟩
      split
      · rename_i hbt
        simp only [WP.spec_ok, Good]
        refine ⟨hjl, ?_, hb⟩
        have := hb'.mp hbt
        simpa [alloc.vec.Vec.deref, hv] using this
      · rename_i hbf
        step as ⟨ j', hj' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro k hk hkl
        by_cases hkj : k < j.val
        · exact hb k hkj hkl
        · have : k = j.val := by scalar_tac
          subst this
          intro hop
          apply hbf
          apply hb'.mpr
          simpa [alloc.vec.Vec.deref, hv] using hop
    · rename_i hge
      simp only [WP.spec_ok, Good]
      intro k hk
      exact hb k (by scalar_tac) hk
  · exact ⟨hi, hbefore⟩

/-- A shell word first is `ShellWord`; else the answer is `Good`. -/
theorem direct_spec (fr : Bool) (argv : Slice (alloc.vec.Vec U8)) :
    command.direct.direct fr argv ⦃ d =>
      if fr then d = .ShellWord else Good argv.val d ⦄ := by
  unfold command.direct.direct
  cases fr
  · simp only [Bool.false_eq_true, ↓reduceIte]
    exact direct_loop_spec argv 0#usize (by simp) (by intro j hj _; simp at hj)
  · simp

/-- `Program` exactly when the first element is no shell word and no
element is `&&` or `||`. -/
theorem direct_program_iff (fr : Bool) (argv : Slice (alloc.vec.Vec U8)) :
    command.direct.direct fr argv ⦃ d =>
      d = .Program ↔ fr = false ∧ ∀ w ∈ argv.val, ¬ Op w.val ⦄ := by
  apply WP.spec_mono (direct_spec fr argv)
  intro d hd
  cases fr
  · simp only [Bool.false_eq_true, ↓reduceIte] at hd
    simp only [true_and]
    cases d with
    | Program =>
      simp only [true_iff]
      intro w hw
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hw
      exact hd j hj
    | ShellWord => exact absurd hd (by simp [Good])
    | Operator k =>
      obtain ⟨hk, hop, _⟩ := hd
      simp only [reduceCtorEq, false_iff, not_forall, not_not]
      exact ⟨_, List.getElem_mem hk, hop⟩
  · simp only [↓reduceIte] at hd
    simp [hd]

/-- `Operator k` names an element that is `&&` or `||`, and no element
before it is one. -/
theorem operator_is_witness (fr : Bool) (argv : Slice (alloc.vec.Vec U8)) :
    command.direct.direct fr argv ⦃ d => ∀ k, d = .Operator k →
      ∃ h : k.val < argv.val.length, Op argv.val[k.val].val ∧
        ∀ j (_hj : j < k.val) (hl : j < argv.val.length), ¬ Op argv.val[j].val ⦄ := by
  apply WP.spec_mono (direct_spec fr argv)
  intro d hd k hk
  subst hk
  cases fr
  · simpa [Good] using hd
  · simp at hd

/-- `["sh", "-c", s]` is a program for every `s` that is not itself `&&`
or `||`. -/
theorem sh_c_program (argv : Slice (alloc.vec.Vec U8)) (s : List U8)
    (h : argv.val.map (fun w => w.val) = [[115#u8, 104#u8], [45#u8, 99#u8], s])
    (hs : ¬ Op s) :
    command.direct.direct false argv ⦃ d => d = .Program ⦄ := by
  apply WP.spec_mono (direct_program_iff false argv)
  intro d hd
  apply hd.mpr
  refine ⟨rfl, ?_⟩
  intro w hw
  have hm : w.val ∈ argv.val.map (fun w => w.val) := List.mem_map_of_mem hw
  rw [h] at hm
  simp only [List.mem_cons, List.not_mem_nil, or_false] at hm
  rcases hm with hm | hm | hm <;> rw [hm]
  · simp [Op]
  · simp [Op]
  · exact hs

end Writfold.Core.Direct
