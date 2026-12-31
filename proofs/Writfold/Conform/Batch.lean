import Calculus.Batch
import Extracted.WritfoldCore.Native.Batch
import Writfold.Conform.Turn

/-!
# Several calls in one model step (#523)

`native::batch::step` is the whole decision of a model step that asks for
several calls: each call is moved by `native::turn::step` itself (linked in
`Conform.Turn`), the model is asked again only when every call is answered
and released, and results are released in call order. It is linked to
`Calculus.Batch.step` for every batch, input and limit, malformed batches
included. The engine's bookkeeping around it (the results it keeps, how
`Next` is pumped) is tested, not proved.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def slotOf : native.batch.Slot → Calculus.Batch.Slot U64 U64
  | .Open => .vacant
  | .Live p => .live (phaseOf p)
  | .Answered c => .answered c

/-- A batch as the calculus sees it: the slots past the array are vacant. -/
def batchOf (b : native.batch.Batch) : Calculus.Batch.State U64 U64 :=
  ⟨b.size.val, b.released.val, fun j => slotOf (b.slots.val.getD j .Open)⟩

def batchInputOf : native.batch.Input → Calculus.Batch.Input U64 U64
  | .Open n => .begin n.val
  | .Call p i => .call p.val (inputOf i)
  | .Next => .next
  | .Interrupt => .interrupt

def batchOutputOf : native.batch.Output → Calculus.Batch.Output U64 U64
  | .Reject => .reject
  | .Opened => .opened
  | .Oversized => .oversized
  | .Call o => .call (outputOf o)
  | .Answered c => .answered c
  | .Release c => .release c
  | .Wait => .wait
  | .Request => .request
  | .End e => .ended (endedOf e)

theorem getD_open (n j : Nat) :
    (List.replicate n native.batch.Slot.Open)[j]?.getD native.batch.Slot.Open =
      native.batch.Slot.Open := by
  rw [List.getElem?_replicate]
  split <;> simp

theorem batchOf_fresh (n : Usize) :
    batchOf ⟨n, 0#usize, Array.repeat 32#usize native.batch.Slot.Open⟩ =
      ⟨n.val, 0, fun _ => .vacant⟩ := by
  simp only [batchOf, Array.repeat_val, List.getD_eq_getElem?_getD, getD_open, slotOf]
  rfl

theorem batch_empty_spec : native.batch.empty ⦃ b => batchOf b = Calculus.Batch.empty ⦄ := by
  unfold native.batch.empty
  simp only [WP.spec_ok]
  exact batchOf_fresh 0#usize

theorem batch_put_spec (b : native.batch.Batch) (pos : Usize) (s : native.batch.Slot)
    (h : pos.val < 32) :
    native.batch.put b pos s ⦃ r => batchOf r = (batchOf b).put pos.val (slotOf s) ⦄ := by
  unfold native.batch.put
  have hm : native.batch.MAX_CALLS = 32#usize := by simp [native.batch.MAX_CALLS]
  have hp : pos < native.batch.MAX_CALLS := by rw [hm]; scalar_tac
  simp only [hp, ite_true]
  step as ⟨a, ha⟩
  subst ha
  have hl : pos.val < b.slots.val.length := by simp [Array.property]; omega
  simp only [batchOf, Calculus.Batch.State.put, Array.set_val_eq, List.getD_eq_getElem?_getD]
  congr 1
  funext j
  by_cases hj : j = pos.val
  · subst hj
    simp [h]
  · simp [hj, Ne.symm hj]

/-- Setting a position never fails, whatever the position. -/
theorem batch_put_total (b : native.batch.Batch) (pos : Usize) (s : native.batch.Slot) :
    native.batch.put b pos s ⦃ _ => True ⦄ := by
  by_cases h : pos.val < 32
  · exact WP.spec_mono (batch_put_spec b pos s h) (fun _ _ => trivial)
  · unfold native.batch.put
    have hm : native.batch.MAX_CALLS = 32#usize := by simp [native.batch.MAX_CALLS]
    have hp : ¬pos < native.batch.MAX_CALLS := by rw [hm]; scalar_tac
    simp [hp, WP.spec_ok]

theorem batch_open_spec (b : native.batch.Batch) (n limit : Usize) :
    native.batch.open b n limit ⦃ r =>
      (batchOf r.1, batchOutputOf r.2) = Calculus.Batch.begin (batchOf b) n.val limit.val ⦄ := by
  unfold native.batch.open
  have hm : native.batch.MAX_CALLS = 32#usize := by simp [native.batch.MAX_CALLS]
  simp only [hm, Calculus.Batch.begin, Calculus.Batch.maxCalls, batchOf]
  repeat' split
  all_goals simp only [WP.spec_ok, batchOutputOf]
  all_goals
    by_cases c1 : b.size.val ≠ 0 ∨ n.val = 0 <;> by_cases c2 : limit.val < n.val ∨ 32 < n.val <;>
    simp only [c1, c2, ite_true, ite_false] <;> (try (exfalso; scalar_tac))
  exact Prod.ext (batchOf_fresh n) rfl

theorem batch_delegate_spec (b : native.batch.Batch) (pos : Usize) (phase : native.turn.Phase)
    (input : native.turn.Input) (h : pos.val < 32) :
    native.batch.delegate b pos phase input ⦃ r =>
      (batchOf r.1, batchOutputOf r.2) =
        Calculus.Batch.delegate (batchOf b) pos.val (phaseOf phase) (inputOf input) ⦄ := by
  unfold native.batch.delegate
  step with step_implements as ⟨t, out, hr⟩
  have h1 := congrArg Prod.fst hr
  have h2 := congrArg Prod.snd hr
  simp only [turnOf] at h1 h2
  have e : Calculus.Batch.delegate (batchOf b) pos.val (phaseOf phase) (inputOf input) =
      Calculus.Batch.land (batchOf b) pos.val (turnOf t) (outputOf out) := by
    simp only [Calculus.Batch.delegate, turnOf]
    rw [h1, h2]
    rfl
  rw [e]
  cases out <;> simp only [Calculus.Batch.land, outputOf]
  all_goals first
    | (simp [WP.spec_ok, batchOutputOf]; done)
    | (step with batch_put_spec b pos _ h as ⟨b', hb'⟩
       simp [hb', batchOutputOf, outputOf, slotOf, turnOf])
    | (step with batch_empty_spec as ⟨b', hb'⟩
       simp [hb', batchOutputOf, endedOf])

theorem batch_slot_get (b : native.batch.Batch) (pos : Usize) (h : pos.val < 32) :
    (batchOf b).slots pos.val = slotOf (b.slots.val[pos.val]'(by simp [Array.property]; omega)) := by
  simp [batchOf, List.getD_eq_getElem?_getD, h]

theorem batch_call_spec (b : native.batch.Batch) (pos : Usize) (input : native.turn.Input) :
    native.batch.call b pos input ⦃ r =>
      (batchOf r.1, batchOutputOf r.2) =
        Calculus.Batch.call (batchOf b) pos.val (inputOf input) ⦄ := by
  unfold native.batch.call
  have hm : native.batch.MAX_CALLS = 32#usize := by simp [native.batch.MAX_CALLS]
  simp only [hm]
  by_cases c : b.size.val = 0 ∨ 32 < b.size.val ∨ b.size.val ≤ pos.val
  · have hc : (batchOf b).size = 0 ∨ Calculus.Batch.maxCalls < (batchOf b).size ∨
        (batchOf b).size ≤ pos.val := c
    have e : Calculus.Batch.call (batchOf b) pos.val (inputOf input) = (batchOf b, .reject) := by
      simp only [Calculus.Batch.call, hc, ite_true]
    rw [e]
    repeat' split
    all_goals first | (simp [WP.spec_ok, batchOutputOf]; done) | (exfalso; scalar_tac)
  · have hc : ¬((batchOf b).size = 0 ∨ Calculus.Batch.maxCalls < (batchOf b).size ∨
        (batchOf b).size ≤ pos.val) := c
    have hp : pos.val < 32 := by omega
    repeat' split
    all_goals try (exfalso; scalar_tac)
    all_goals
      step as ⟨slot, hs⟩
      have hb := batch_slot_get b pos hp
      simp only [← hs] at hb
      cases slot <;> simp only [Calculus.Batch.call, hc, hb, ite_false, slotOf, inputOf] <;>
      first
        | (simp [WP.spec_ok, batchOutputOf]; done)
        | (apply WP.spec_mono (batch_delegate_spec b pos _ _ hp); intro r hr; rw [hr]; rfl)

theorem batch_next_spec (b : native.batch.Batch) :
    native.batch.next b ⦃ r =>
      (batchOf r.1, batchOutputOf r.2) = Calculus.Batch.next (batchOf b) ⦄ := by
  unfold native.batch.next
  have hm : native.batch.MAX_CALLS = 32#usize := by simp [native.batch.MAX_CALLS]
  simp only [hm]
  by_cases c : b.size.val = 0 ∨ 32 < b.size.val ∨ b.size.val < b.released.val
  · have hc : (batchOf b).size = 0 ∨ Calculus.Batch.maxCalls < (batchOf b).size ∨
        (batchOf b).size < (batchOf b).released := c
    have e : Calculus.Batch.next (batchOf b) = (batchOf b, .reject) := by
      simp only [Calculus.Batch.next, hc, ite_true]
    rw [e]
    repeat' split
    all_goals first | (simp [WP.spec_ok, batchOutputOf]; done) | (exfalso; scalar_tac)
  · have hc : ¬((batchOf b).size = 0 ∨ Calculus.Batch.maxCalls < (batchOf b).size ∨
        (batchOf b).size < (batchOf b).released) := c
    obtain ⟨hc1, hc2, hc3⟩ : ¬(batchOf b).size = 0 ∧ ¬Calculus.Batch.maxCalls < (batchOf b).size ∧
        ¬(batchOf b).size < (batchOf b).released := by simpa only [not_or] using hc
    repeat' split
    all_goals try (exfalso; scalar_tac)
    · have hr : (batchOf b).released = (batchOf b).size := by
        show b.released.val = b.size.val
        scalar_tac
      step with batch_empty_spec as ⟨b', hb'⟩
      simp [Calculus.Batch.next, hc1, hc2, hr, hb', batchOutputOf]
    · have hr : ¬(batchOf b).released = (batchOf b).size := by
        show ¬b.released.val = b.size.val
        scalar_tac
      have hp : b.released.val < 32 := by scalar_tac
      step as ⟨slot, hs⟩
      have hb0 := batch_slot_get b b.released hp
      simp only [← hs] at hb0
      have hb : (batchOf b).slots (batchOf b).released = slotOf slot := hb0
      cases slot
      · simp [Calculus.Batch.next, hc1, hc2, hc3, hr, hb, slotOf, WP.spec_ok, batchOutputOf]
      · simp [Calculus.Batch.next, hc1, hc2, hc3, hr, hb, slotOf, WP.spec_ok, batchOutputOf]
      · step as ⟨i, hi⟩
        simp [Calculus.Batch.next, hc1, hc2, hc3, hr, hb, slotOf, batchOutputOf]
        simp [batchOf, hi]

theorem batch_interrupt_spec (b : native.batch.Batch) :
    native.batch.interrupt b ⦃ r =>
      (batchOf r.1, batchOutputOf r.2) = Calculus.Batch.interrupt (batchOf b) ⦄ := by
  unfold native.batch.interrupt
  split
  · rename_i h
    have hz : (batchOf b).size = 0 := by show b.size.val = 0; scalar_tac
    simp [Calculus.Batch.interrupt, hz, WP.spec_ok, batchOutputOf]
  · rename_i h
    have hz : ¬(batchOf b).size = 0 := by show ¬b.size.val = 0; scalar_tac
    step with batch_empty_spec as ⟨b', hb'⟩
    simp [Calculus.Batch.interrupt, hz, hb', batchOutputOf, endedOf]

/-- The actual Rust step implements the batch's calculus for every batch
(malformed ones included), input and limit, and never fails. -/
theorem batch_step_implements (b : native.batch.Batch) (i : native.batch.Input) (limit : Usize) :
    native.batch.step b i limit ⦃ r =>
      (batchOf r.1, batchOutputOf r.2) =
        Calculus.Batch.step (batchOf b) (batchInputOf i) limit.val ⦄ := by
  unfold native.batch.step
  cases i with
  | Open n => exact batch_open_spec b n limit
  | Call pos inner => exact batch_call_spec b pos inner
  | Next => exact batch_next_spec b
  | Interrupt => exact batch_interrupt_spec b

/-- `native::batch::apart` implements `Calculus.Batch.apart` for every
combination of box, cell, and verdict-read overlap flags (#1748). -/
theorem batch_apart_implements (aBox bBox ww wr rw av bv : Bool) :
    native.batch.apart aBox bBox ww wr rw av bv ⦃ r =>
      r = Calculus.Batch.apart aBox bBox ww wr rw av bv ⦄ := by
  unfold native.batch.apart Calculus.Batch.apart
  cases aBox
  · cases bBox
    · cases ww
      · cases wr
        · cases rw
          · cases av
            · cases bv <;> simp
            · simp
          · simp
        · simp
      · simp
    · simp
  · simp

end Writfold.Core.Conform
