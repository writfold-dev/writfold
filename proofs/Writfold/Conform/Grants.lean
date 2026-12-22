import Calculus.Grants
import Extracted.WritfoldCore.Native.Grants
import Writfold.Conform.Words

/-!
# Grants and what a subagent inherits (#478)

`native::grants::{allows, meet, child}` implement `Calculus.Grants` for
every grant set and effect: the meet is fieldwise, and a child exists only
under a parent that may spawn. Which grants a session starts with and how
a call's effect is classified are the host's (tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def effectOf : native.grants.Effect → Calculus.Grants.Effect
  | .Read => .read
  | .Write => .write
  | .Shell => .shell
  | .Network => .network
  | .Kb => .kb
  | .Gate => .gate
  | .Plan => .plan
  | .Skill => .skill
  | .Spawn => .spawn
  | .Mail => .mail
  | .Deliver => .deliver
  | .Publish => .publish
  | .Commit => .commit
  | .Ask => .ask

theorem effectOf_onto (e : Calculus.Grants.Effect) : ∃ r, effectOf r = e := by
  cases e
  exacts [⟨.Read, rfl⟩, ⟨.Write, rfl⟩, ⟨.Shell, rfl⟩, ⟨.Network, rfl⟩, ⟨.Kb, rfl⟩,
    ⟨.Gate, rfl⟩, ⟨.Plan, rfl⟩,
    ⟨.Skill, rfl⟩, ⟨.Spawn, rfl⟩, ⟨.Mail, rfl⟩, ⟨.Deliver, rfl⟩, ⟨.Publish, rfl⟩, ⟨.Commit, rfl⟩, ⟨.Ask, rfl⟩]

/-- A grant record as the calculus's function from effects. -/
def grantsOf (g : native.grants.Grants) : Calculus.Grants.Grants
  | .read => g.read
  | .write => g.write
  | .shell => g.shell
  | .network => g.network
  | .kb => g.kb
  | .gate => g.gate
  | .plan => g.plan
  | .skill => g.skill
  | .spawn => g.spawn
  | .mail => g.mail
  | .deliver => g.deliver
  | .publish => g.publish
  | .commit => g.commit
  | .ask => g.ask

theorem allows_implements (g : native.grants.Grants) (e : native.grants.Effect) :
    native.grants.allows g e ⦃ b => b = grantsOf g (effectOf e) ⦄ := by
  cases e <;> simp [native.grants.allows, grantsOf, effectOf]

private theorem pick (b x : Bool) (p : native.grants.Grants) :
    (if b = true then ok (p, x) else ok (p, false) : Result (native.grants.Grants × Bool)) =
      ok (p, b && x) := by
  cases b <;> rfl

theorem meet_implements (asked parent : native.grants.Grants) :
    native.grants.meet asked parent ⦃ r =>
      grantsOf r = Calculus.Grants.meet (grantsOf asked) (grantsOf parent) ⦄ := by
  unfold native.grants.meet
  simp [pick]
  split <;>
  · simp only [WP.spec_ok]
    funext e
    cases e <;> simp_all [grantsOf, Calculus.Grants.meet]

theorem child_implements (parent asked : native.grants.Grants) :
    native.grants.child parent asked ⦃ r =>
      r.map grantsOf = Calculus.Grants.child (grantsOf parent) (grantsOf asked) ⦄ := by
  unfold native.grants.child Calculus.Grants.child
  split
  · rename_i h
    apply WP.spec_bind (meet_implements asked parent)
    intro g hg
    simp [WP.spec_ok, hg, grantsOf, h]
  · rename_i h
    simp [WP.spec_ok, grantsOf, h]

theorem lend_implements (parent asked : native.grants.Grants) :
    native.grants.lend parent asked ⦃ r =>
      r.map (fun p => (grantsOf p.1, grantsOf p.2)) =
        Calculus.Grants.lend (grantsOf parent) (grantsOf asked) ⦄ := by
  unfold native.grants.lend Calculus.Grants.lend
  by_cases hs : parent.spawn = true
  · have hs' : grantsOf parent .spawn = true := by simpa [grantsOf] using hs
    simp only [hs, hs', ite_true]
    apply WP.spec_bind (meet_implements asked parent)
    intro kid hk
    have hp : grantsOf kid .plan = kid.plan := by simp [grantsOf]
    have hm : grantsOf kid .plan = (grantsOf asked .plan && grantsOf parent .plan) := by
      rw [hk]; rfl
    by_cases hkp : kid.plan = true
    · have hkp' : Calculus.Grants.meet (grantsOf asked) (grantsOf parent) .plan = true := by
        rw [← hk]; simpa using hp.trans hkp
      simp only [hkp, ite_true, WP.spec_ok, hk, hkp', Option.map_some]
      congr 2
      funext e
      cases e <;> simp [grantsOf, hs]
    · have hkf : kid.plan = false := by simpa using hkp
      have hkp' : ¬Calculus.Grants.meet (grantsOf asked) (grantsOf parent) .plan = true := by
        rw [← hk]; simpa using hp.trans (by simpa using hkp)
      simp [hkf, WP.spec_ok, hk, hkp']
  · have hs' : ¬grantsOf parent .spawn = true := by simpa [grantsOf] using hs
    simp [hs, hs', WP.spec_ok]

theorem give_back_implements (kept kid : native.grants.Grants) :
    native.grants.give_back kept kid ⦃ r =>
      grantsOf r = Calculus.Grants.giveBack (grantsOf kept) (grantsOf kid) ⦄ := by
  unfold native.grants.give_back
  by_cases hk : kept.plan = true
  · simp only [hk, ite_true, WP.spec_ok]
    funext e
    cases e <;> simp [grantsOf, Calculus.Grants.giveBack, hk]
  · have hk' : kept.plan = false := by simpa using hk
    simp only [hk', Bool.false_eq_true, ite_false, WP.spec_ok]
    funext e
    cases e <;> simp [grantsOf, Calculus.Grants.giveBack, hk']

theorem within_implements (site : guard.Decision) (held : native.grants.Grants)
    (effect : native.grants.Effect) :
    native.grants.within site held effect ⦃ r =>
      decisionOf r = Calculus.Grants.within (decisionOf site) (grantsOf held)
        (effectOf effect) ⦄ := by
  unfold native.grants.within
  apply WP.spec_bind (allows_implements held effect)
  intro b hb
  cases b <;> simp [hb, Calculus.Grants.within, decisionOf, WP.spec_ok] <;> simp_all

def classOf : native.grants.Class → Calculus.Grants.Class
  | .Read => .read
  | .Write => .write
  | .Shell => .shell
  | .Kb => .kb
  | .Skill => .skill
  | .Spawn => .spawn
  | .Mail => .mail
  | .Deliver => .deliver
  | .Publish => .publish
  | .Commit => .commit
  | .Ask => .ask

def verbOf : native.grants.Verb → Calculus.Grants.Verb
  | .Read => .read
  | .Gate => .gate
  | .Plan => .plan

theorem effect_of_implements (c : native.grants.Class) (v : native.grants.Verb) :
    native.grants.effect_of c v ⦃ r =>
      effectOf r = Calculus.Grants.effectOf (classOf c) (verbOf v) ⦄ := by
  cases c <;> cases v <;>
    simp [native.grants.effect_of, effectOf, classOf, verbOf, Calculus.Grants.effectOf, WP.spec_ok]

theorem askable_child_implements (parent parentAskable asked : native.grants.Grants) :
    native.grants.askable_child parent parentAskable asked ⦃ r =>
      r.map grantsOf = Calculus.Grants.askableChild (grantsOf parent) (grantsOf parentAskable)
        (grantsOf asked) ⦄ := by
  unfold native.grants.askable_child Calculus.Grants.askableChild
  split
  · rename_i h
    apply WP.spec_bind (meet_implements asked parentAskable)
    intro g hg
    simp [WP.spec_ok, hg, grantsOf, h]
  · rename_i h
    simp [WP.spec_ok, grantsOf, h]

theorem request_within_implements (site : guard.Decision) (askable : native.grants.Grants)
    (effect : native.grants.Effect) :
    native.grants.request_within site askable effect ⦃ r =>
      decisionOf r = Calculus.Grants.requestWithin (decisionOf site) (grantsOf askable)
        (effectOf effect) ⦄ := by
  unfold native.grants.request_within Calculus.Grants.requestWithin
  exact within_implements site askable effect

end Writfold.Core.Conform
