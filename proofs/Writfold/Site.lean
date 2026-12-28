import Extracted.WritfoldCore.Site
import Extracted.WritfoldCore.Guard.Types
import Extracted.WritfoldCore.Site.Types
import Extracted.WritfoldCore.Types

/-!
# The guard site (#184)

Theorems over the Aeneas translation of `writfold_core::site`, the decision
`kb hook pre-tool-use` and `kb guard check` make for one event once they
know how far they got with it (law S, `proofs/Calculus/Site.lean`).

- `decide_spec`, `open_is_today`: under `open` an undecided event passes,
  as every site did before postures existed.
- `closed_pass_iff`: under `ask` or `deny` an event passes only with no
  rules, no match, or a judged pass.
- `judged_unchanged`, `posture_only_narrows`: a posture never changes a
  judged decision, and what passes under any posture passes under `open`.
- `stricter_spec`, `stricter_comm`, `stricter_assoc`, `stricter_open_left`:
  the effective posture is the stricter of the registration's and the KB's,
  in any order.
- `block_again_spec`, `block_bounded`: a blocking stop rule blocks only
  while its requirement is unmet, at most `limit` times.
- `carried_not_blocked`, `carried_still_reported`: an obligation carried
  from an earlier turn (#932) blocks no more and is still reported.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Site

/-- The site's decision, as a model. -/
def decideOf : site.Basis → site.Posture → guard.Decision
  | .NoRules, _ => .Pass
  | .NoMatch, _ => .Pass
  | .Judged d, _ => d
  | .Undecided, .Open => .Pass
  | .Undecided, .Ask => .Ask
  | .Undecided, .Deny => .Deny

theorem decide_spec (b : site.Basis) (p : site.Posture) :
    site.decide b p ⦃ d => d = decideOf b p ⦄ := by
  unfold site.decide
  cases b <;> cases p <;> simp [decideOf]

/-- Under `open` an event passes unless a rule judged it ask or deny. -/
theorem open_is_today (b : site.Basis) :
    site.decide b .Open ⦃ d => d = .Pass ↔ b ≠ .Judged .Deny ∧ b ≠ .Judged .Ask ⦄ :=
  WP.spec_mono (decide_spec b .Open) (fun d h => by
    subst h; cases b with
    | Judged x => cases x <;> simp [decideOf]
    | _ => simp [decideOf])

/-- Under a closed posture an undecided event never passes. -/
theorem closed_pass_iff (b : site.Basis) (p : site.Posture) (h : p ≠ .Open) :
    site.decide b p ⦃ d => d = .Pass ↔ b = .NoRules ∨ b = .NoMatch ∨ b = .Judged .Pass ⦄ :=
  WP.spec_mono (decide_spec b p) (fun d hd => by
    subst hd; cases b <;> cases p <;> simp_all [decideOf])

/-- A posture never changes a judged decision. -/
theorem judged_unchanged (d : guard.Decision) (p : site.Posture) :
    site.decide (.Judged d) p ⦃ r => r = d ⦄ :=
  WP.spec_mono (decide_spec (.Judged d) p) (fun r h => by simpa [decideOf] using h)

/-- What passes under any posture passes under `open`. -/
theorem posture_only_narrows (b : site.Basis) (p : site.Posture) (h : decideOf b p = .Pass) :
    site.decide b .Open ⦃ d => d = .Pass ⦄ :=
  WP.spec_mono (decide_spec b .Open) (fun d hd => by
    subst hd; revert h; cases b <;> cases p <;> simp [decideOf])

/-- The stricter posture, as a model. -/
def stricterOf : site.Posture → site.Posture → site.Posture
  | .Deny, _ => .Deny
  | _, .Deny => .Deny
  | .Ask, _ => .Ask
  | _, .Ask => .Ask
  | .Open, .Open => .Open

theorem stricter_spec (a b : site.Posture) :
    site.stricter a b ⦃ r => r = stricterOf a b ⦄ := by
  unfold site.stricter
  cases a <;> cases b <;> simp [stricterOf]

theorem stricterOf_comm (a b : site.Posture) : stricterOf a b = stricterOf b a := by
  cases a <;> cases b <;> rfl

theorem stricterOf_assoc (a b c : site.Posture) :
    stricterOf (stricterOf a b) c = stricterOf a (stricterOf b c) := by
  cases a <;> cases b <;> cases c <;> rfl

/-- The order of the two postures does not matter. -/
theorem stricter_comm (a b : site.Posture) :
    site.stricter a b ⦃ r => r = stricterOf b a ⦄ :=
  WP.spec_mono (stricter_spec a b) (fun r h => by rw [h, stricterOf_comm])

/-- Three postures combine in any grouping. -/
theorem stricter_assoc (a b c : site.Posture) :
    site.stricter (stricterOf a b) c ⦃ r => r = stricterOf a (stricterOf b c) ⦄ :=
  WP.spec_mono (stricter_spec _ c) (fun r h => by rw [h, stricterOf_assoc])

/-- `open` adds nothing. -/
theorem stricter_open_left (a : site.Posture) :
    site.stricter .Open a ⦃ r => r = a ⦄ :=
  WP.spec_mono (stricter_spec .Open a) (fun r h => by rw [h]; cases a <;> rfl)

theorem block_again_spec (u c : Bool) (b l : Usize) :
    site.block_again u c b l ⦃ r => r = (u && !c && decide (b.val < l.val)) ⦄ := by
  unfold site.block_again
  cases u <;> cases c <;> simp

/-- At `limit` blocks a stop rule blocks no more. -/
theorem block_bounded (u c : Bool) (b l : Usize) (h : l.val ≤ b.val) :
    site.block_again u c b l ⦃ r => r = false ⦄ :=
  WP.spec_mono (block_again_spec u c b l) (fun r hr => by
    rw [hr]; cases u <;> cases c <;> simp; omega)

/-- An obligation carried from an earlier turn blocks no more, whatever is
left of the bound. -/
theorem carried_not_blocked (u : Bool) (b l : Usize) :
    site.block_again u true b l ⦃ r => r = false ⦄ := by
  unfold site.block_again
  cases u <;> simp

theorem still_owed_spec (u again : Bool) :
    site.still_owed u again ⦃ r => r = (u && !again) ⦄ := by
  unfold site.still_owed
  cases u <;> cases again <;> simp

/-- What is owed and blocks no more is still reported: carrying is no way
round a rule. -/
theorem carried_still_reported (b l : Usize) :
    (do
      let again ← site.block_again true true b l
      site.still_owed true again) ⦃ r => r = true ⦄ := by
  unfold site.block_again site.still_owed
  simp

/-- The hook's decision at its deadline, as a model (#1284). -/
def timelyOf : site.Timely → site.Posture → guard.Decision
  | .Read d, _ => d
  | .NotInTime .Deny, _ => .Deny
  | .NotInTime _, .Deny => .Deny
  | .NotInTime .Ask, _ => .Ask
  | .NotInTime _, .Ask => .Ask
  | .NotInTime .Pass, .Open => .Pass
  | .NotMatched, .Open => .Pass
  | .NotMatched, .Ask => .Ask
  | .NotMatched, .Deny => .Deny

theorem timely_spec (f : site.Timely) (p : site.Posture) :
    site.timely f p ⦃ d => d = timelyOf f p ⦄ := by
  unfold site.timely site.decide guard.combine
  cases f with
  | Read d => cases d <;> cases p <;> simp [timelyOf]
  | NotInTime a => cases a <;> cases p <;> simp [timelyOf]
  | NotMatched => cases p <;> simp [timelyOf]

/-- Facts read in time keep their decision under every posture. -/
theorem timely_read_decides (d : guard.Decision) (p : site.Posture) :
    site.timely (.Read d) p ⦃ r => r = d ⦄ :=
  WP.spec_mono (timely_spec (.Read d) p) (fun r h => by simpa [timelyOf] using h)

/-- Time alone never weakens a matched rule's action. -/
theorem timely_never_weakens (a : guard.Decision) (p : site.Posture) :
    (do
      let r ← site.timely (.NotInTime a) p
      guard.combine a r) ⦃ r => r = timelyOf (.NotInTime a) p ⦄ := by
  unfold site.timely site.decide guard.combine
  cases a <;> cases p <;> simp [timelyOf]

/-- Under a closed posture an event that was not decided as pass never
passes at the deadline. -/
theorem timely_closed_never_passes (f : site.Timely) (p : site.Posture)
    (hp : p ≠ .Open) (hf : f ≠ .Read .Pass) :
    site.timely f p ⦃ d => d ≠ .Pass ⦄ :=
  WP.spec_mono (timely_spec f p) (fun d hd => by
    subst hd
    cases f with
    | Read x => cases x <;> simp_all [timelyOf]
    | NotInTime a => cases a <;> cases p <;> simp_all [timelyOf]
    | NotMatched => cases p <;> simp_all [timelyOf])

end Writfold.Core.Site
