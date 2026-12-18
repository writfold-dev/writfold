import Calculus.Turn
import Calculus.Admit
import Extracted.WritfoldCore.Native
import Extracted.WritfoldCore.Native.Turn
import Writfold.Conform.Read

/-!
# The turn kernel and the admission of any call (#464)

`native::turn::step` is the whole decision of what may happen next in a
turn, and `native::admit` the closed admission of one call of any kind.
Both are linked to the calculus for every input: every phase, every input,
every call identity and every bound. The engine's bookkeeping around them
(which call is pending, what is recorded, how a site is consulted) is
tested, not proved.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- Each phase, keeping the exact call it is about. -/
def phaseOf : native.turn.Phase → Calculus.Turn.Phase U64
  | .Idle => .idle
  | .Opening => .opening
  | .Model => .model
  | .Judging c => .judging c
  | .Running c => .running c
  | .Settling c => .settling c
  | .Stopping => .stopping

theorem phaseOf_onto (p : Calculus.Turn.Phase U64) : ∃ r, phaseOf r = p := by
  cases p with
  | idle => exact ⟨.Idle, rfl⟩
  | opening => exact ⟨.Opening, rfl⟩
  | model => exact ⟨.Model, rfl⟩
  | judging c => exact ⟨.Judging c, rfl⟩
  | running c => exact ⟨.Running c, rfl⟩
  | settling c => exact ⟨.Settling c, rfl⟩
  | stopping => exact ⟨.Stopping, rfl⟩

def turnOf (t : native.turn.Turn) : Calculus.Turn.State U64 := ⟨phaseOf t.phase, t.blocked.val⟩

def inputOf : native.turn.Input → Calculus.Turn.Input U64
  | .Prompt => .prompt
  | .Prompted d => .prompted (decisionOf d)
  | .Wants c => .wants c
  | .Judged c d => .judged c (decisionOf d)
  | .Returned c => .returned c
  | .Recorded c => .recorded c
  | .Done => .done
  | .StopJudged d => .stopJudged (decisionOf d)
  | .Expired => .expired
  | .Interrupt => .interrupt

def endedOf : native.turn.Ended → Calculus.Turn.Ended
  | .Settled => .settled
  | .Unsettled => .unsettled
  | .Declined => .declined
  | .Held => .held
  | .Interrupted => .interrupted

def outputOf : native.turn.Output → Calculus.Turn.Output U64
  | .Reject => .reject
  | .JudgePrompt => .judgePrompt
  | .Request => .request
  | .Judge c => .judge c
  | .AskOperator c => .askOperator c
  | .Dispatch c => .dispatch c
  | .Refuse c => .refuse c
  | .Record c => .record c
  | .Release c => .release c
  | .JudgeStop => .judgeStop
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

/-- The actual Rust step implements the turn's calculus for every turn,
input and bound, and never fails. -/
theorem step_implements (t : native.turn.Turn) (i : native.turn.Input) (limit : U8) :
    native.turn.step t i limit ⦃ r =>
      (turnOf r.1, outputOf r.2) = Calculus.Turn.step (turnOf t) (inputOf i) limit.val ⦄ := by
  rcases t with ⟨p, b⟩
  unfold native.turn.step
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;>
    simp only [turnOf, phaseOf, inputOf, decisionOf, Calculus.Turn.step, native.turn.idle,
      native.turn.opening, native.turn.model, native.turn.judging, native.turn.running,
      native.turn.settling, native.turn.stopping]
  all_goals first
    | (simp [WP.spec_ok, turnOf, phaseOf, outputOf, endedOf, Calculus.Turn.idle, native.turn.ended,
        native.turn.judged, native.turn.at, Calculus.Turn.judged]; done)
    | (split <;> rename_i h <;> simp [h, WP.spec_ok, turnOf, phaseOf, outputOf, native.turn.judged,
        native.turn.at, Calculus.Turn.judged]; done)
    | (apply WP.spec_mono (turn_stop_spec _ _ _); intro r hr; simpa [turnOf, phaseOf, decisionOf] using hr)

/-- General admission composes Core's two closed sites, then the project's
hooks, closed too, and the strictest decision. -/
theorem admit_implements (a : native.read.Authority) (hooks : site.Basis)
    (call approval : Option Usize) :
    native.admit a hooks call approval ⦃ d =>
      decisionOf d = Calculus.admitCall (authorityOf a) (basisOf hooks) call approval ⦄ := by
  cases call with
  | none => simp [native.admit, decisionOf, Calculus.admitCall]
  | some key =>
    simp only [native.admit, lift, Calculus.admitCall]
    step with Core.Guard.all_met_spec as ⟨b, hb⟩
    have eq : b = (Calculus.Tri.all [factTri a.live, factTri a.decoded, factTri a.granted,
        factTri a.covered, factTri a.contained, factTri a.active]).admits := by
      rw [Bool.eq_iff_iff, hb, Calculus.Tri.admits_iff, Calculus.Tri.all_eq_yes]
      have met (f : guard.Fact) : factTri f = .yes ↔ f = .Met := by cases f <;> simp [factTri]
      simp [Array.to_slice, Array.make, met]
    simp only [authorityOf, ← eq]
    split
    · step with site_decide_implements as ⟨d, hd⟩
      step with site_decide_implements as ⟨r, hr⟩
      step with site_decide_implements as ⟨o, ho⟩
      step with Core.Guard.combine_spec as ⟨v, hv⟩
      step with Core.Guard.combine_spec as ⟨w, hw⟩
      have join (x y : guard.Decision) : decisionOf (Core.Guard.combineOf x y) =
          Calculus.Decision.join (decisionOf x) (decisionOf y) := by cases x <;> cases y <;> rfl
      have hg : Calculus.Decision.join (Calculus.Native.guards (authorityOf a))
          (Calculus.Site.decide (basisOf hooks) .deny) = decisionOf w := by
        rw [hw, join, hv, join, hd, hr, ho]; rfl
      simp only [authorityOf] at hg
      simp only [hg]
      cases w <;> cases approval <;> simp [decisionOf]
      split <;> simp
    · simp [decisionOf]

end Writfold.Core.Conform
