import Writfold.Conform.Words
import Writfold.Site
import Calculus.Site

/-!
# Links: the guard site is law S (#184)

`site::decide` is `Calculus.Site.decide` and `site::stricter` is
`Calculus.Posture.stricter`, through the words `basisOf` and `postureOf`,
each onto.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- How far a site got, as the calculus's basis. -/
def basisOf : site.Basis → Calculus.Basis
  | .NoRules => .noRules
  | .NoMatch => .noMatch
  | .Judged d => .judged (decisionOf d)
  | .Undecided => .undecided

theorem basisOf_onto (b : Calculus.Basis) : ∃ s, basisOf s = b := by
  cases b with
  | noRules => exact ⟨.NoRules, rfl⟩
  | noMatch => exact ⟨.NoMatch, rfl⟩
  | judged d =>
    obtain ⟨g, hg⟩ := decisionOf_onto d
    exact ⟨.Judged g, by simp [basisOf, hg]⟩
  | undecided => exact ⟨.Undecided, rfl⟩

/-- A posture, as the calculus's posture. -/
def postureOf : site.Posture → Calculus.Posture
  | .Open => .open
  | .Ask => .ask
  | .Deny => .deny

theorem postureOf_onto (p : Calculus.Posture) : ∃ s, postureOf s = p := by
  cases p
  · exact ⟨.Open, rfl⟩
  · exact ⟨.Ask, rfl⟩
  · exact ⟨.Deny, rfl⟩

/-- `site::decide` is the calculus's site decision. -/
theorem site_decide_implements (b : site.Basis) (p : site.Posture) :
    site.decide b p ⦃ d => decisionOf d = Calculus.Site.decide (basisOf b) (postureOf p) ⦄ :=
  WP.spec_mono (Core.Site.decide_spec b p) (fun d hd => by
    subst hd
    cases b <;> cases p <;> rfl)

/-- `site::stricter` is the calculus's stricter posture. -/
theorem site_stricter_implements (a b : site.Posture) :
    site.stricter a b ⦃ r => postureOf r = Calculus.Posture.stricter (postureOf a) (postureOf b) ⦄ :=
  WP.spec_mono (Core.Site.stricter_spec a b) (fun r hr => by
    subst hr
    cases a <;> cases b <;> rfl)

/-- What a guard hook knows at its deadline, as the calculus's `Timely` (#1284). -/
def timelyOf : site.Timely → Calculus.Timely
  | .Read d => .read (decisionOf d)
  | .NotInTime a => .notInTime (decisionOf a)
  | .NotMatched => .notMatched

theorem timelyOf_onto (f : Calculus.Timely) : ∃ s, timelyOf s = f := by
  cases f with
  | read d =>
    obtain ⟨g, hg⟩ := decisionOf_onto d
    exact ⟨.Read g, by simp [timelyOf, hg]⟩
  | notInTime a =>
    obtain ⟨g, hg⟩ := decisionOf_onto a
    exact ⟨.NotInTime g, by simp [timelyOf, hg]⟩
  | notMatched => exact ⟨.NotMatched, rfl⟩

/-- `site::timely` is the calculus's guard-deadline decision (#1284). -/
theorem site_timely_implements (f : site.Timely) (p : site.Posture) :
    site.timely f p ⦃ d => decisionOf d = Calculus.Site.timely (timelyOf f) (postureOf p) ⦄ :=
  WP.spec_mono (Core.Site.timely_spec f p) (fun d hd => by
    subst hd
    cases f with
    | Read x => cases x <;> cases p <;> rfl
    | NotInTime a => cases a <;> cases p <;> rfl
    | NotMatched => cases p <;> rfl)

end Writfold.Core.Conform
