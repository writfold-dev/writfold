import Calculus.Turn
import Extracted.WritfoldCore.Native.Turn
import Extracted.WritfoldCore.Native.Turn.Op
import Writfold.Conform.Read
import Writfold.Round

/-!
# The turn kernel (#464)

`native::turn::step` is the whole decision of what may happen next in a
turn, linked to the calculus for every input: every phase, every input,
every call identity and every bound. The engine's bookkeeping around it
(which call is pending, what is recorded, how a site is consulted) is
tested, not proved.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- Each phase, keeping the exact call and wait token it is about. -/
def phaseOf : native.turn.Phase → Calculus.Turn.Phase U64 U64
  | .Idle => .idle
  | .Opening k => .opening k
  | .Model => .model
  | .Judging c k => .judging c k
  | .Asking c k => .asking c k
  | .Running c => .running c
  | .Settling c k => .settling c k
  | .Stopping k => .stopping k

theorem phaseOf_onto (p : Calculus.Turn.Phase U64 U64) : ∃ r, phaseOf r = p := by
  cases p with
  | idle => exact ⟨.Idle, rfl⟩
  | opening k => exact ⟨.Opening k, rfl⟩
  | model => exact ⟨.Model, rfl⟩
  | judging c k => exact ⟨.Judging c k, rfl⟩
  | asking c k => exact ⟨.Asking c k, rfl⟩
  | running c => exact ⟨.Running c, rfl⟩
  | settling c k => exact ⟨.Settling c k, rfl⟩
  | stopping k => exact ⟨.Stopping k, rfl⟩

def turnOf (t : native.turn.Turn) : Calculus.Turn.State U64 U64 := ⟨phaseOf t.phase, t.blocked.val⟩

def inputOf : native.turn.Input → Calculus.Turn.Input U64 U64
  | .Prompt k => .prompt k
  | .Prompted k d => .prompted k (decisionOf d)
  | .Wants c k => .wants c k
  | .Judged k d => .judged k (decisionOf d)
  | .Answered k ok => .answered k ok
  | .Reask c k => .reask c k
  | .Returned c k => .returned c k
  | .Recorded c => .recorded c
  | .Done k => .done k
  | .StopJudged k d => .stopJudged k (decisionOf d)
  | .StopCarried k => .stopCarried k
  | .Expired k => .expired k
  | .Interrupt => .interrupt

def endedOf : native.turn.Ended → Calculus.Turn.Ended
  | .Settled => .settled
  | .Unsettled => .unsettled
  | .Declined => .declined
  | .Held => .held
  | .Interrupted => .interrupted

def outputOf : native.turn.Output → Calculus.Turn.Output U64 U64
  | .Reject => .reject
  | .JudgePrompt k => .judgePrompt k
  | .Request => .request
  | .Judge c k => .judge c k
  | .AskOperator c k => .askOperator c k
  | .Dispatch c => .dispatch c
  | .Refuse c => .refuse c
  | .Record c k => .record c k
  | .Release c => .release c
  | .JudgeStop k => .judgeStop k
  | .Continue => .resume
  | .End e => .ended (endedOf e)

/-- The stop site's answer, including the bound's arithmetic: the count
moves past `limit` never, so the `u8` addition cannot overflow. -/
theorem turn_stop_spec (t : native.turn.Turn) (d : guard.Decision) (limit : U8) :
    native.turn.stop t d limit ⦃ r =>
      (turnOf r.1, outputOf r.2) = Calculus.Turn.stop (turnOf t) (decisionOf d) limit.val ⦄ := by
  rcases t with ⟨p, b⟩
  unfold native.turn.stop
  cases d <;> simp only [decisionOf, Calculus.Turn.stop]
  · simp [native.turn.ended, turnOf, phaseOf, outputOf, endedOf, Calculus.Turn.idle]
  all_goals
    split
    · step as ⟨i, hi⟩
      have lt : (b.val : Nat) < limit.val := by scalar_tac
      simp [turnOf, phaseOf, outputOf, hi, lt]
    · have ge : ¬ (b.val : Nat) < limit.val := by scalar_tac
      simp [native.turn.ended, turnOf, phaseOf, outputOf, endedOf, Calculus.Turn.idle, ge]

/-- What the last turn already ended owing, read off each obligation the
refusal names. -/
theorem turn_carried_implements (known : Slice Bool) :
    native.turn.carried known ⦃ b => b = Calculus.Turn.carried known.val ⦄ := by
  unfold native.turn.carried
  step with core.slice.Slice.is_empty_spec as ⟨e, he⟩
  split
  · rename_i h
    simp_all [Calculus.Turn.carried]
  · rename_i h
    apply WP.spec_mono (Core.Round.all_met_spec known)
    intro b hb
    rw [Bool.eq_iff_iff, hb, Option.isNone_iff_eq_none, Core.Plan.firstOwed_none_iff,
      Calculus.Turn.carried_iff]
    simp_all

/-- The operator's question: only its own consult's answer or deadline moves
the call on, an approval dispatches once, anything else changes nothing. -/
theorem turn_asking_spec (b : U8) (c : native.turn.CallId) (k : native.turn.Consult)
    (i : native.turn.Input) (limit : U8) :
    native.turn.asking ⟨.Asking c k, b⟩ c k i ⦃ r =>
      (turnOf r.1, outputOf r.2) =
        Calculus.Turn.step (turnOf ⟨.Asking c k, b⟩) (inputOf i) limit.val ⦄ := by
  unfold native.turn.asking
  cases i with
  | Answered a ok =>
    by_cases hk : a = k
    · cases ok <;> simp [hk, WP.spec_ok, native.turn.at, turnOf, phaseOf, inputOf, outputOf,
        Calculus.Turn.step]
    · simp [hk, WP.spec_ok, turnOf, phaseOf, inputOf, outputOf, Calculus.Turn.step]
  | Expired a =>
    by_cases hk : a = k
    · simp [hk, WP.spec_ok, native.turn.at, turnOf, phaseOf, inputOf, outputOf,
        Calculus.Turn.step]
    · simp [hk, WP.spec_ok, turnOf, phaseOf, inputOf, outputOf, Calculus.Turn.step]
  | Interrupt =>
    simp [WP.spec_ok, native.turn.ended, turnOf, phaseOf, inputOf, outputOf, endedOf,
      Calculus.Turn.step, Calculus.Turn.idle]
  | _ => simp [WP.spec_ok, turnOf, phaseOf, inputOf, outputOf, Calculus.Turn.step]

/-- The actual Rust step implements the turn's calculus for every turn,
input and bound, and never fails. -/
theorem step_implements (t : native.turn.Turn) (i : native.turn.Input) (limit : U8) :
    native.turn.step t i limit ⦃ r =>
      (turnOf r.1, outputOf r.2) = Calculus.Turn.step (turnOf t) (inputOf i) limit.val ⦄ := by
  rcases t with ⟨p, b⟩
  unfold native.turn.step
  cases p
  case Asking c k =>
    refine WP.spec_mono (turn_asking_spec b c k i limit) ?_
    intro r hr
    simpa [turnOf, phaseOf] using hr
  all_goals
    cases i <;> (try (rename_i d; cases d)) <;>
      simp only [turnOf, phaseOf, inputOf, decisionOf, Calculus.Turn.step, native.turn.idle,
        native.turn.opening, native.turn.model, native.turn.judging, native.turn.running,
        native.turn.settling, native.turn.stopping]
    all_goals first
      | (simp [WP.spec_ok, turnOf, phaseOf, outputOf, endedOf, Calculus.Turn.idle,
          native.turn.ended, native.turn.judged, native.turn.prompted, native.turn.at,
          Calculus.Turn.judged, Calculus.Turn.prompted]; done)
      | (split <;> rename_i h <;> simp [h, WP.spec_ok, turnOf, phaseOf, outputOf, endedOf,
          native.turn.judged, native.turn.prompted, native.turn.ended, native.turn.at,
          Calculus.Turn.judged, Calculus.Turn.prompted, Calculus.Turn.idle]; done)
      | (split <;> rename_i h
         · apply WP.spec_mono (turn_stop_spec _ _ _); intro r hr
           simpa [h, turnOf, phaseOf, decisionOf] using hr
         · simp [h, WP.spec_ok, turnOf, phaseOf, outputOf]; done)
      | (apply WP.spec_mono (turn_stop_spec _ _ _); intro r hr
         simpa [turnOf, phaseOf, decisionOf] using hr)

/-! ## First-order operation admission (#1744) -/

def opKindOf : native.turn.op.OpKind → Calculus.Turn.OpKind
  | .Look => .look
  | .Change => .change
  | .Start => .start
  | .Tell => .tell

def opRequestOf (r : native.turn.op.OpRequest) : Calculus.Turn.OpRequest :=
  ⟨opKindOf r.kind, r.in_scope, r.within_bound, r.verdict_passed, r.stamp_fresh⟩

def opStepOf : native.turn.op.OpStep → Calculus.Turn.OpStep
  | .Perform k => .perform (opKindOf k)
  | .Refuse => .refuse
  | .Rejudge => .rejudge
  | .FaultOutOfBound => .faultOutOfBound

/-- `native::turn::op::judge_op` implements `Calculus.Turn.judgeOp` for
every operation request. -/
theorem turn_judge_op_implements (req : native.turn.op.OpRequest) :
    native.turn.op.judge_op req ⦃ r =>
      opStepOf r = Calculus.Turn.judgeOp (opRequestOf req) ⦄ := by
  rcases req with ⟨kind, s, b, v, f⟩
  cases b <;> cases s <;> cases v <;> cases f <;>
    simp [native.turn.op.judge_op, opRequestOf, opStepOf, Calculus.Turn.judgeOp]

end Writfold.Core.Conform
