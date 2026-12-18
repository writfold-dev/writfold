import Calculus.Word
/-!
# `checkpoint.fresh` (#474)

A checkpoint covers every effect a session recorded since the last
context cut: no write, shell or publish line follows the last checkpoint
line. A ledger that was not read whole is unknown, so a rule requiring it
never passes on doubt (`unknown_never_passes`).
-/
namespace Calculus.Checkpoint

open Calculus

/-- One ledger line since the last cut, as far as freshness cares. -/
inductive Line where
  | quiet | write | shell | publish | checkpoint
  deriving DecidableEq, Repr

/-- A line that changes something a checkpoint must cover. -/
def Line.effect : Line → Bool
  | .write | .shell | .publish => true
  | .quiet | .checkpoint => false

/-- Reading one more line: a checkpoint covers what came before, an
effect is not yet covered. -/
def step (fresh : Bool) : Line → Bool
  | .checkpoint => true
  | .write | .shell | .publish => false
  | .quiet => fresh

/-- `checkpoint.fresh` over the lines since the last cut, oldest first;
`whole` is whether every line could be read. -/
def fresh (whole : Bool) (ls : List Line) : Tri :=
  if whole then (if ls.foldl step true then .yes else .no) else .unknown

/-- Reading lines from a starting value: the result holds exactly when
every checkpoint-free tail holds no effect, and, if there is no checkpoint
at all, the starting value held. -/
theorem foldl_step_iff (ls : List Line) (b : Bool) :
    ls.foldl step b = true ↔
      (∀ post, post <:+ ls → .checkpoint ∉ post → ∀ e ∈ post, e.effect = false) ∧
      (.checkpoint ∉ ls → b = true) := by
  induction ls generalizing b with
  | nil => simp
  | cons x xs ih =>
    rw [List.foldl_cons, ih]
    simp only [List.suffix_cons_iff]
    constructor
    · rintro ⟨hs, hb⟩
      refine ⟨?_, ?_⟩
      · rintro post (rfl | hp) hc e he
        · simp only [List.mem_cons, not_or] at hc
          rcases List.mem_cons.mp he with rfl | he
          · cases e <;> simp_all [step, Line.effect]
          · exact hs xs (List.suffix_refl xs) hc.2 e he
        · exact hs post hp hc e he
      · intro hc
        simp only [List.mem_cons, not_or] at hc
        have := hb hc.2
        cases x <;> simp_all [step]
    · rintro ⟨hs, hb⟩
      refine ⟨fun post hp hc e he => hs post (.inr hp) hc e he, ?_⟩
      intro hc
      cases x with
      | checkpoint => rfl
      | quiet => exact hb (by simp [hc])
      | write | shell | publish =>
        exfalso
        have := hs _ (.inl rfl) (by simp [hc]) _ (List.mem_cons_self ..)
        simp [Line.effect] at this

/-- Over a whole ledger, `checkpoint.fresh` is met exactly when every
stretch at its end that holds no checkpoint holds no effect: no write,
shell or publish line follows the last checkpoint. -/
theorem fresh_iff (ls : List Line) :
    fresh true ls = .yes ↔
      ∀ post, post <:+ ls → .checkpoint ∉ post → ∀ e ∈ post, e.effect = false := by
  have key := foldl_step_iff ls true
  simp only [implies_true, and_true] at key
  unfold fresh
  simp only [ite_true]
  split
  · rename_i h; simp only [true_iff]; exact key.mp h
  · rename_i h
    simp only [reduceCtorEq, false_iff]
    exact fun hc => h (key.mpr hc)

/-- A ledger that was not read whole leaves `checkpoint.fresh` unknown. -/
theorem fresh_unknown_unless_whole (ls : List Line) : fresh false ls = .unknown := rfl

/-- A stop rule that requires `checkpoint.fresh` never passes on a ledger
that was not read whole. -/
theorem fresh_doubt_never_passes (a : Action) (reqs : List Tri) (ls : List Line) :
    admit a (fresh false ls :: reqs) ≠ .pass :=
  unknown_never_passes a (by simp [fresh])

end Calculus.Checkpoint
