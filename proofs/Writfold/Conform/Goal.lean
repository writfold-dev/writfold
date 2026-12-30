import Calculus.Goal
import Extracted.WritfoldCore.Native.Goal

/-!
# Conformance of `writfold_core::native::goal` to `Calculus.Goal` (#1601)

Every decision of `native::goal` is total and implements its `Calculus.Goal`
specification (`step`, `fuel`, `owes`, `stop`, `stops`, `may_start`, `wake`,
`reason`, `said`).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def goalWhoOf : native.goal.Who → Calculus.Goal.Who
  | .Operator => .operator
  | .Model => .model
  | .Child => .child
  | .Host => .host
  | .File => .file

def goalFactOf : guard.Fact → Calculus.Goal.Fact
  | .Met => .met
  | .Unmet => .unmet
  | .Unknown => .unknown

def goalDecisionOf : guard.Decision → Calculus.Goal.Decision
  | .Pass => .pass
  | .Deny => .deny
  | .Ask => .ask

def goalEvidenceOf (e : native.goal.Evidence) : Calculus.Goal.Evidence :=
  ⟨goalFactOf e.fact, e.fresh⟩

def goalOf (g : native.goal.Goal) : Calculus.Goal.Goal :=
  ⟨g.check.map (·.val), g.granted.val, g.left.val, g.stops.val, g.claims.val, g.asking⟩

def goalHowOf : native.goal.GoalHow → Calculus.Goal.How
  | .Reached => .reached
  | .Said => .said
  | .Dropped => .dropped

def goalStateOf : native.goal.GoalState → Calculus.Goal.State
  | .None => .none
  | .Open g => .open (goalOf g)
  | .Ended h => .ended (goalHowOf h)

def goalEventOf : native.goal.GoalEvent → Calculus.Goal.Event
  | .Set c n k => .set (c.map (·.val)) n.val k.val
  | .More n => .more n.val
  | .Finish r => .finish r
  | .Prompt => .prompt
  | .Answer y => .answer y
  | .Settle n => .settle n.val
  | .Witness e => .witness (goalEvidenceOf e)
  | .Claim => .claim
  | .Resume => .resume

def goalEndedOf : native.goal.GoalEnded → Calculus.Goal.Ended
  | .Settled => .settled
  | .Unsettled => .unsettled
  | .Declined => .declined
  | .Withheld => .withheld
  | .Interrupted => .interrupted
  | .Failed => .failed
  | .Spent => .spent
  | .None => .none

def goalReasonOf : native.goal.GoalReason → Calculus.Goal.Reason
  | .Allowance => .allowance
  | .EndedEarly => .endedEarly
  | .Declined => .declined
  | .Withheld => .withheld
  | .Stopped => .stopped
  | .Failed => .failed
  | .Resumed => .resumed
  | .Unwoken => .unwoken

def goalWordOf : native.goal.GoalWord → Calculus.Goal.Word
  | .Working => .working
  | .Asking => .asking
  | .Waiting => .waiting
  | .Held r => .held (goalReasonOf r)
  | .Idle => .idle

theorem goalWhoOf_onto (w : Calculus.Goal.Who) : ∃ r : native.goal.Who, goalWhoOf r = w := by
  cases w with
  | operator => exact ⟨.Operator, rfl⟩
  | model => exact ⟨.Model, rfl⟩
  | child => exact ⟨.Child, rfl⟩
  | host => exact ⟨.Host, rfl⟩
  | file => exact ⟨.File, rfl⟩

theorem goalHowOf_onto (h : Calculus.Goal.How) : ∃ r : native.goal.GoalHow, goalHowOf r = h := by
  cases h with
  | reached => exact ⟨.Reached, rfl⟩
  | said => exact ⟨.Said, rfl⟩
  | dropped => exact ⟨.Dropped, rfl⟩

theorem goalEndedOf_onto (e : Calculus.Goal.Ended) :
    ∃ r : native.goal.GoalEnded, goalEndedOf r = e := by
  cases e with
  | settled => exact ⟨.Settled, rfl⟩
  | unsettled => exact ⟨.Unsettled, rfl⟩
  | declined => exact ⟨.Declined, rfl⟩
  | withheld => exact ⟨.Withheld, rfl⟩
  | interrupted => exact ⟨.Interrupted, rfl⟩
  | failed => exact ⟨.Failed, rfl⟩
  | spent => exact ⟨.Spent, rfl⟩
  | none => exact ⟨.None, rfl⟩

theorem goalReasonOf_onto (r : Calculus.Goal.Reason) :
    ∃ x : native.goal.GoalReason, goalReasonOf x = r := by
  cases r with
  | allowance => exact ⟨.Allowance, rfl⟩
  | endedEarly => exact ⟨.EndedEarly, rfl⟩
  | declined => exact ⟨.Declined, rfl⟩
  | withheld => exact ⟨.Withheld, rfl⟩
  | stopped => exact ⟨.Stopped, rfl⟩
  | failed => exact ⟨.Failed, rfl⟩
  | resumed => exact ⟨.Resumed, rfl⟩
  | unwoken => exact ⟨.Unwoken, rfl⟩

theorem goal_by_operator_implements (w : native.goal.Who) :
    native.goal.by_operator w ⦃ b => b = Calculus.Goal.byOperator (goalWhoOf w) ⦄ := by
  cases w <;> simp [native.goal.by_operator, goalWhoOf, Calculus.Goal.byOperator]

theorem goal_by_host_implements (w : native.goal.Who) :
    native.goal.by_host w ⦃ b => b = Calculus.Goal.byHost (goalWhoOf w) ⦄ := by
  cases w <;> simp [native.goal.by_host, goalWhoOf, Calculus.Goal.byHost]

theorem goal_by_main_implements (w : native.goal.Who) :
    native.goal.by_main w ⦃ b => b = Calculus.Goal.byMain (goalWhoOf w) ⦄ := by
  cases w <;> simp [native.goal.by_main, goalWhoOf, Calculus.Goal.byMain]

theorem goal_proves_implements (e : native.goal.Evidence) :
    native.goal.proves e ⦃ b => b = Calculus.Goal.proves (goalEvidenceOf e) ⦄ := by
  rcases e with ⟨f, fr⟩
  cases f <;> cases fr <;>
    simp [native.goal.proves, goalEvidenceOf, goalFactOf, Calculus.Goal.proves]

theorem goal_reaches_implements (g : native.goal.Goal) (e : native.goal.Evidence) :
    native.goal.reaches g e ⦃ b => b = Calculus.Goal.reaches (goalOf g) (goalEvidenceOf e) ⦄ := by
  unfold native.goal.reaches
  cases hc : g.check with
  | none =>
    simp [goalOf, hc, Calculus.Goal.reaches]
  | some c =>
    simp only [Std.bind_ok, ite_true]
    step with goal_proves_implements e as ⟨b, hb⟩
    simp [goalOf, hc, Calculus.Goal.reaches, hb]

theorem goal_open_goal_implements (c : Option U64) (n k : U64) :
    native.goal.open_goal c n k ⦃ s =>
      goalStateOf s = .open ⟨c.map (·.val), n.val, n.val, k.val, k.val, false⟩ ⦄ := by
  simp [native.goal.open_goal, goalStateOf, goalOf]

theorem goal_step_open_total (g : native.goal.Goal) (w : native.goal.Who)
    (ev : native.goal.GoalEvent) :
    native.goal.step_open g w ev ⦃ _ => True ⦄ := by
  unfold native.goal.step_open
  have hmax : core.num.U64.MAX.val = 18446744073709551615 := by
    simp [core.num.U64.MAX, U64.rMax]
  cases ev with
  | Set _ _ _ => simp [WP.spec_ok]
  | More n =>
    step with goal_by_operator_implements w as ⟨b, _⟩
    cases b
    · simp [WP.spec_ok]
    · simp only [ite_true]
      have hg1 : g.granted.val ≤ core.num.U64.MAX.val := by
        have : g.granted.val ≤ 18446744073709551615 := by scalar_tac
        omega
      step as ⟨rem1, hrem1⟩
      have hrem1v : rem1.val = 18446744073709551615 - g.granted.val := by
        simp [U64.rMax] at hrem1; omega
      split
      · rename_i hle1
        have hg2 : g.left.val ≤ core.num.U64.MAX.val := by
          have : g.left.val ≤ 18446744073709551615 := by scalar_tac
          omega
        step as ⟨rem2, hrem2⟩
        have hrem2v : rem2.val = 18446744073709551615 - g.left.val := by
          simp [U64.rMax] at hrem2; omega
        split
        · rename_i hle2
          have hadd1 : g.granted.val + n.val ≤ U64.max := by scalar_tac
          have hadd2 : g.left.val + n.val ≤ U64.max := by scalar_tac
          step as ⟨_, _⟩
          step as ⟨_, _⟩
        · simp [WP.spec_ok]
      · simp [WP.spec_ok]
  | Finish r =>
    step with goal_by_operator_implements w as ⟨b, _⟩
    cases b <;> cases r <;> simp [WP.spec_ok]
  | Prompt =>
    step with goal_by_operator_implements w as ⟨b, _⟩
    cases b <;> simp [WP.spec_ok]
  | Answer y =>
    step with goal_by_operator_implements w as ⟨b, _⟩
    cases b
    · simp [WP.spec_ok]
    · cases g.asking <;> cases y <;> simp [WP.spec_ok]
  | Settle n =>
    step with goal_by_host_implements w as ⟨b, _⟩
    cases b
    · simp [WP.spec_ok]
    · simp only [ite_true]; split <;> simp [WP.spec_ok]
  | Witness e =>
    step with goal_by_host_implements w as ⟨b, _⟩
    cases b
    · simp [WP.spec_ok]
    · simp only [ite_true]
      step with goal_reaches_implements g e as ⟨b1, _⟩
      cases b1 <;> simp [WP.spec_ok]
  | Claim =>
    step with goal_by_main_implements w as ⟨b, _⟩
    cases b
    · simp [WP.spec_ok]
    · simp only [ite_true]
      cases g.asking
      · simp only [Bool.false_eq_true, ite_false]
        split
        · rename_i hpos
          have : 0 < g.claims.val := by scalar_tac
          step as ⟨_, _⟩
        · simp [WP.spec_ok]
      · simp [WP.spec_ok]
  | Resume =>
    step with goal_by_host_implements w as ⟨b, _⟩
    cases b <;> simp [WP.spec_ok]

theorem goal_step_open_implements (g : native.goal.Goal) (w : native.goal.Who)
    (ev : native.goal.GoalEvent)
    (hmore : ∀ n, ev = .More n →
      g.granted.val + n.val ≤ 18446744073709551615 ∧ g.left.val + n.val ≤ 18446744073709551615) :
    native.goal.step_open g w ev ⦃ r =>
      goalStateOf r = Calculus.Goal.step (.open (goalOf g)) (goalWhoOf w) (goalEventOf ev) ⦄ := by
  unfold native.goal.step_open
  have hmax : core.num.U64.MAX.val = 18446744073709551615 := by
    simp [core.num.U64.MAX, U64.rMax]
  cases ev with
  | Set _ _ _ => simp [WP.spec_ok, goalStateOf, goalEventOf, Calculus.Goal.step]
  | More n =>
    obtain ⟨hb1, hb2⟩ := hmore n rfl
    step with goal_by_operator_implements w as ⟨b, hb⟩
    cases b
    · simp [WP.spec_ok, goalStateOf, goalEventOf, Calculus.Goal.step, ← hb]
    · simp only [ite_true]
      have hg1 : g.granted.val ≤ core.num.U64.MAX.val := by
        have : g.granted.val ≤ 18446744073709551615 := by scalar_tac
        omega
      step as ⟨rem1, hrem1⟩
      have hrem1v : rem1.val = 18446744073709551615 - g.granted.val := by
        simp [U64.rMax] at hrem1; omega
      have hle1 : n <= rem1 := by scalar_tac
      simp only [hle1, ite_true]
      have hg2 : g.left.val ≤ core.num.U64.MAX.val := by
        have : g.left.val ≤ 18446744073709551615 := by scalar_tac
        omega
      step as ⟨rem2, hrem2⟩
      have hrem2v : rem2.val = 18446744073709551615 - g.left.val := by
        simp [U64.rMax] at hrem2; omega
      have hle2 : n <= rem2 := by scalar_tac
      simp only [hle2, ite_true]
      have hadd1 : g.granted.val + n.val ≤ U64.max := by scalar_tac
      have hadd2 : g.left.val + n.val ≤ U64.max := by scalar_tac
      step as ⟨i2, hi2⟩
      step as ⟨i3, hi3⟩
      simp [goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb, hi2, hi3]
  | Finish r =>
    step with goal_by_operator_implements w as ⟨b, hb⟩
    cases b <;> cases r <;>
      simp [WP.spec_ok, goalStateOf, goalHowOf, goalEventOf, Calculus.Goal.step, ← hb]
  | Prompt =>
    step with goal_by_operator_implements w as ⟨b, hb⟩
    cases b <;> simp [WP.spec_ok, goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb]
  | Answer y =>
    step with goal_by_operator_implements w as ⟨b, hb⟩
    cases b
    · simp [WP.spec_ok, goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb]
    · cases ha : g.asking <;> cases y <;>
        simp [WP.spec_ok, goalStateOf, goalOf, goalHowOf, goalEventOf, Calculus.Goal.step, ← hb, ha]
  | Settle n =>
    step with goal_by_host_implements w as ⟨b, hb⟩
    cases b
    · simp [WP.spec_ok, goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb]
    · by_cases hle : n <= g.left
      · have hlev : n.val ≤ g.left.val := by scalar_tac
        simp [hle, hlev, WP.spec_ok, goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb]
      · have hlev : ¬ n.val ≤ g.left.val := by scalar_tac
        simp [hle, hlev, WP.spec_ok, goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb]
  | Witness e =>
    step with goal_by_host_implements w as ⟨b, hb⟩
    cases b
    · simp [WP.spec_ok, goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb]
    · simp only [ite_true]
      step with goal_reaches_implements g e as ⟨b1, hb1⟩
      cases b1 <;>
        simp [WP.spec_ok, goalStateOf, goalHowOf, goalEventOf, Calculus.Goal.step, ← hb, ← hb1]
  | Claim =>
    step with goal_by_main_implements w as ⟨b, hb⟩
    cases b
    · simp [WP.spec_ok, goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb]
    · simp only [ite_true]
      cases ha : g.asking
      · simp only [Bool.false_eq_true, ite_false]
        by_cases hpos : g.claims > 0#u64
        · have hposv : 0 < g.claims.val := by scalar_tac
          simp only [hpos, ite_true]
          step as ⟨c1, hc1⟩
          simp [goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb, ha, hposv, hc1]
        · have hposv : ¬ 0 < g.claims.val := by scalar_tac
          simp [hpos, WP.spec_ok, goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb, ha, hposv]
      · simp [WP.spec_ok, goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb, ha]
  | Resume =>
    step with goal_by_host_implements w as ⟨b, hb⟩
    cases b <;> simp [WP.spec_ok, goalStateOf, goalOf, goalEventOf, Calculus.Goal.step, ← hb]

/-- `native::goal::step` never fails on any input. -/
theorem goal_step_total (s : native.goal.GoalState) (w : native.goal.Who)
    (ev : native.goal.GoalEvent) :
    native.goal.step s w ev ⦃ _ => True ⦄ := by
  unfold native.goal.step
  cases s with
  | Open g => exact goal_step_open_total g w ev
  | None =>
    cases ev with
    | Set c n k =>
      step with goal_by_operator_implements w as ⟨b, _⟩
      cases b
      · simp [WP.spec_ok]
      · simp only [ite_true]
        split
        · step with goal_open_goal_implements c n k as ⟨_, _⟩
        · simp [WP.spec_ok]
    | _ => simp [WP.spec_ok]
  | Ended h =>
    cases ev with
    | Set c n k =>
      step with goal_by_operator_implements w as ⟨b, _⟩
      cases b
      · simp [WP.spec_ok]
      · simp only [ite_true]
        split
        · step with goal_open_goal_implements c n k as ⟨_, _⟩
        · simp [WP.spec_ok]
    | Prompt =>
      step with goal_by_operator_implements w as ⟨b, _⟩
      cases b <;> simp [WP.spec_ok]
    | _ => simp [WP.spec_ok]

theorem goal_step_implements (s : native.goal.GoalState) (w : native.goal.Who)
    (ev : native.goal.GoalEvent)
    (hmore : ∀ n g, s = .Open g → ev = .More n →
      g.granted.val + n.val ≤ 18446744073709551615 ∧ g.left.val + n.val ≤ 18446744073709551615) :
    native.goal.step s w ev ⦃ r =>
      goalStateOf r = Calculus.Goal.step (goalStateOf s) (goalWhoOf w) (goalEventOf ev) ⦄ := by
  unfold native.goal.step
  cases s with
  | Open g => exact goal_step_open_implements g w ev (fun n hn => hmore n g rfl hn)
  | None =>
    cases ev with
    | Set c n k =>
      step with goal_by_operator_implements w as ⟨b, hb⟩
      cases b
      · simp [WP.spec_ok, goalStateOf, goalEventOf, Calculus.Goal.step, ← hb]
      · simp only [ite_true]
        by_cases hpos : n > 0#u64
        · have hposv : 0 < n.val := by scalar_tac
          simp only [hpos, ite_true]
          step with goal_open_goal_implements c n k as ⟨r, hr⟩
          simpa [goalStateOf, goalEventOf, Calculus.Goal.step, ← hb, hposv] using hr
        · have hposv : ¬ 0 < n.val := by scalar_tac
          simp [hpos, WP.spec_ok, goalStateOf, goalEventOf, Calculus.Goal.step, ← hb, hposv]
    | _ => simp [WP.spec_ok, goalStateOf, goalEventOf, Calculus.Goal.step]
  | Ended h =>
    cases ev with
    | Set c n k =>
      step with goal_by_operator_implements w as ⟨b, hb⟩
      cases b
      · simp [WP.spec_ok, goalStateOf, goalEventOf, Calculus.Goal.step, ← hb]
      · simp only [ite_true]
        by_cases hpos : n > 0#u64
        · have hposv : 0 < n.val := by scalar_tac
          simp only [hpos, ite_true]
          step with goal_open_goal_implements c n k as ⟨r, hr⟩
          simpa [goalStateOf, goalEventOf, Calculus.Goal.step, ← hb, hposv] using hr
        · have hposv : ¬ 0 < n.val := by scalar_tac
          simp [hpos, WP.spec_ok, goalStateOf, goalEventOf, Calculus.Goal.step, ← hb, hposv]
    | Prompt =>
      step with goal_by_operator_implements w as ⟨b, hb⟩
      cases b <;> simp [WP.spec_ok, goalStateOf, goalEventOf, Calculus.Goal.step, ← hb]
    | _ => simp [WP.spec_ok, goalStateOf, goalEventOf, Calculus.Goal.step]

theorem goal_fuel_implements (s : native.goal.GoalState) (turn : U64) :
    native.goal.fuel s turn ⦃ r => r.val = Calculus.Goal.fuel (goalStateOf s) turn.val ⦄ := by
  cases s <;> simp [native.goal.fuel, goalStateOf, goalOf, Calculus.Goal.fuel]

theorem goal_owes_implements (s : native.goal.GoalState) (e : native.goal.Evidence)
    (waiting : Bool) :
    native.goal.owes s e waiting ⦃ b =>
      b = Calculus.Goal.owes (goalStateOf s) (goalEvidenceOf e) waiting ⦄ := by
  unfold native.goal.owes
  cases s with
  | None => simp [goalStateOf, Calculus.Goal.owes]
  | Ended h => simp [goalStateOf, Calculus.Goal.owes]
  | Open g =>
    step with goal_reaches_implements g e as ⟨b, hb⟩
    cases b <;> cases waiting <;> (simp [goalStateOf, Calculus.Goal.owes, ← hb]; try rfl)

theorem goal_stop_implements (site : guard.Decision) (owed : Bool) :
    native.goal.stop site owed ⦃ r =>
      goalDecisionOf r = Calculus.Goal.stop (goalDecisionOf site) owed ⦄ := by
  cases site <;> cases owed <;> simp [native.goal.stop, goalDecisionOf, Calculus.Goal.stop]

theorem goal_stops_implements (s : native.goal.GoalState) (plain : U64) :
    native.goal.stops s plain ⦃ r => r.val = Calculus.Goal.stops (goalStateOf s) plain.val ⦄ := by
  cases s <;> simp [native.goal.stops, goalStateOf, goalOf, Calculus.Goal.stops]

theorem goal_has_open_work_implements (markedTask handedOver openQuestion : Bool) :
    native.goal.has_open_work markedTask handedOver openQuestion ⦃ b =>
      b = Calculus.Goal.hasOpenWork markedTask handedOver openQuestion ⦄ := by
  unfold native.goal.has_open_work Calculus.Goal.hasOpenWork
  cases markedTask <;> cases handedOver <;> cases openQuestion <;> simp [WP.spec_ok]

theorem goal_may_start_implements (s : native.goal.GoalState) :
    native.goal.may_start s ⦃ b => b = Calculus.Goal.mayStart (goalStateOf s) ⦄ := by
  unfold native.goal.may_start
  cases s with
  | None => simp [goalStateOf, Calculus.Goal.mayStart]
  | Ended h => simp [goalStateOf, Calculus.Goal.mayStart]
  | Open g =>
    by_cases hpos : g.left > 0#u64
    · have hposv : 0 < g.left.val := by scalar_tac
      simp [hpos, hposv, goalStateOf, goalOf, Calculus.Goal.mayStart]
    · have hposv : ¬ 0 < g.left.val := by scalar_tac
      simp [hpos, hposv, goalStateOf, goalOf, Calculus.Goal.mayStart]

theorem goal_wake_implements (task : Bool) (s : native.goal.GoalState) :
    native.goal.wake task s ⦃ b => b = Calculus.Goal.wake task (goalStateOf s) ⦄ := by
  unfold native.goal.wake
  cases task
  · simp [Calculus.Goal.wake]
  · simp only [ite_true]
    step with goal_may_start_implements s as ⟨b, hb⟩
    simp [Calculus.Goal.wake, hb]

theorem goal_reason_implements (g : native.goal.Goal) (last : native.goal.GoalEnded) :
    native.goal.reason g last ⦃ r =>
      goalReasonOf r = Calculus.Goal.reason (goalOf g) (goalEndedOf last) ⦄ := by
  unfold native.goal.reason
  by_cases hz : g.left = 0#u64
  · simp [hz, goalOf, goalReasonOf, Calculus.Goal.reason]
  · have hzv : g.left.val ≠ 0 := by scalar_tac
    simp only [hz, ite_false]
    cases last <;> simp [goalOf, goalEndedOf, goalReasonOf, Calculus.Goal.reason, hzv]

theorem goal_said_implements (g : native.goal.Goal) (running asking wakes : Bool)
    (last : native.goal.GoalEnded) :
    native.goal.said g running asking wakes last ⦃ w =>
      goalWordOf w = Calculus.Goal.said (goalOf g) running asking wakes (goalEndedOf last) ⦄ := by
  unfold native.goal.said
  cases asking
  · simp only [Bool.false_eq_true, ite_false]
    cases ha : g.asking
    · simp only [Bool.false_eq_true, ite_false]
      cases running
      · simp only [Bool.false_eq_true, ite_false]
        cases wakes
        · simp only [Bool.false_eq_true, ite_false]
          step with goal_reason_implements g last as ⟨r, hr⟩
          simp [goalWordOf, goalOf, Calculus.Goal.said, ha, hr]
        · simp only [ite_true]
          by_cases hpos : g.left > 0#u64
          · have hposv : 0 < g.left.val := by scalar_tac
            simp [hpos, hposv, goalWordOf, goalOf, Calculus.Goal.said, ha]
          · have hposv : ¬ 0 < g.left.val := by scalar_tac
            simp only [hpos, ite_false]
            step with goal_reason_implements g last as ⟨r, hr⟩
            simp [goalWordOf, goalOf, Calculus.Goal.said, ha, hposv, hr]
      · simp [goalWordOf, goalOf, Calculus.Goal.said, ha]
    · simp [goalWordOf, goalOf, Calculus.Goal.said, ha]
  · simp [goalWordOf, goalOf, Calculus.Goal.said]

end Writfold.Core.Conform
