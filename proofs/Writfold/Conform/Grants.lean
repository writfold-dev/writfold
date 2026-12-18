import Calculus.Grants
import Extracted.WritfoldCore.Native.Grants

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
  | .Skill => .skill
  | .Spawn => .spawn
  | .Mail => .mail
  | .Deliver => .deliver
  | .Publish => .publish

theorem effectOf_onto (e : Calculus.Grants.Effect) : ∃ r, effectOf r = e := by
  cases e
  exacts [⟨.Read, rfl⟩, ⟨.Write, rfl⟩, ⟨.Shell, rfl⟩, ⟨.Network, rfl⟩, ⟨.Kb, rfl⟩,
    ⟨.Skill, rfl⟩, ⟨.Spawn, rfl⟩, ⟨.Mail, rfl⟩, ⟨.Deliver, rfl⟩, ⟨.Publish, rfl⟩]

/-- A grant record as the calculus's function from effects. -/
def grantsOf (g : native.grants.Grants) : Calculus.Grants.Grants
  | .read => g.read
  | .write => g.write
  | .shell => g.shell
  | .network => g.network
  | .kb => g.kb
  | .skill => g.skill
  | .spawn => g.spawn
  | .mail => g.mail
  | .deliver => g.deliver
  | .publish => g.publish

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

end Writfold.Core.Conform
