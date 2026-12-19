import Writfold.GateBase
import Writfold.GateInput
import Writfold.Conform.Settle
import Calculus.Inputs

/-!
# Gate inputs linked (#116)

`gate.input.whole` is `Calculus.inputsRead` (law I over law U): the
inputs bind exactly when `Tri.all` of one word per declared input and per
member is `yes`; a flag that does not hold is `unknown`, never `no`.
`gate.input.held` is `Calculus.inputsHeld`: the same members and the same
bytes, read whole again. `gate.input.outcome` is `Calculus.inputsSettle`
joined with the retained evidence, as `gate.outcome_kept` is `settle`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

open Admit (keptTri)

/-- `gate::input::whole` is `Calculus.inputsRead`: the inputs bind exactly
when that word admits. -/
theorem gate_input_whole_implements (l m : Slice Bool) :
    gate.input.whole l m ⦃ b => b = (Calculus.inputsRead l.val m.val).admits ⦄ := by
  apply WP.spec_mono (Core.GateInput.whole_spec l m)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.Tri.admits_iff, Calculus.inputs_read_iff]

/-- `gate::input::held` is `Calculus.inputsHeld` over the member paths and
digests as byte lists: held exactly when that word admits. -/
theorem gate_input_held_implements (p d pa da : Slice (alloc.vec.Vec U8)) (w : Bool) :
    gate.input.held p d pa da w ⦃ b => b = (Calculus.inputsHeld w (p.val.map (·.val))
      (d.val.map (·.val)) (pa.val.map (·.val)) (da.val.map (·.val))).admits ⦄ := by
  apply WP.spec_mono (Core.GateInput.held_spec p d pa da w)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.Tri.admits_iff, Calculus.inputs_held_iff]

/-- `gate::input::outcome` is `Calculus.inputsSettle` over the ending's
word, joined with the retained evidence's word. -/
theorem gate_input_outcome_implements (e : gate.Ending) (moved answered : Bool)
    (k : gate.Kept) (h : Bool) :
    gate.input.outcome e moved answered k h ⦃ o => outcomeTri o = Calculus.Tri.and
      (Calculus.inputsSettle moved answered h (endingTri e)) (keptTri k) ⦄ := by
  apply WP.spec_mono (Core.GateInput.outcome_spec e moved answered k h)
  intro o ho
  rw [ho]
  have hs : Calculus.inputsSettle moved answered h (endingTri e) =
      Calculus.settle Calculus.Tri.words (!(moved || !h) && answered) true (endingTri e) := by
    cases moved <;> cases h <;> cases answered <;> rfl
  rw [hs, ← outcomeOf_settle]
  cases k <;> cases Core.Gate.outcomeOf e (moved || !h) answered <;> rfl

/-- `gate::base::outcome` is `Calculus.inputsSettle` over the ending's word,
with a base that moved while the command ran counted as inputs that did not
hold (#507), joined with the retained evidence's word. -/
theorem gate_base_outcome_implements (e : gate.Ending) (moved answered : Bool)
    (k : gate.Kept) (ih : Bool) (before after : Slice U8) :
    gate.base.outcome e moved answered k ih before after ⦃ o => outcomeTri o = Calculus.Tri.and
      (Calculus.inputsSettle moved answered (ih && !Core.GateBase.movedOf before.val after.val)
        (endingTri e)) (keptTri k) ⦄ := by
  apply WP.spec_mono (Core.GateBase.outcome_spec e moved answered k ih before after)
  intro o ho
  rw [ho]
  generalize (ih && !Core.GateBase.movedOf before.val after.val) = h
  have hs : Calculus.inputsSettle moved answered h (endingTri e) =
      Calculus.settle Calculus.Tri.words (!(moved || !h) && answered) true (endingTri e) := by
    cases moved <;> cases h <;> cases answered <;> rfl
  rw [hs, ← outcomeOf_settle]
  cases k <;> cases Core.Gate.outcomeOf e (moved || !h) answered <;> rfl

end Writfold.Core.Conform
