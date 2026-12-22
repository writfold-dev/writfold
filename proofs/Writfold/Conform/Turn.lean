import Calculus.Turn
import Calculus.Admit
import Extracted.WritfoldCore.Native
import Extracted.WritfoldCore.Native.Turn
import Writfold.Conform.Read
import Writfold.Round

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
