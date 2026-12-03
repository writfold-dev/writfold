import Writfold.Adopt
import Writfold.Conform.Premise
import Writfold.Conform.AdmissionGuard
import Calculus.Adopted

/-!
# Premise adoption linked (#327)

`plan.adopt.read` is `Calculus.adopt`: the completion's own pin against the
present, and, when an adoption is in force, the pin of the adopted revision
in its place for the step's reading, marked as adopted. `plan.adopt.check`
is `Calculus.admit` over its seven facts: the run is open, the step is done,
of the newest round, its done event recorded the premise selected, the
record resolves now, the request names its present revision, and that
revision is not the one in force.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

open Admit

/-- A reading as the calculus's words. -/
def adoptedOf (x : plan.adopt.Reading) : Calculus.Adopted :=
  ⟨premiseTri x.original, premiseTri x.now, x.adopted⟩

/-- `plan::adopt::read` is `Calculus.adopt` over the recorded revision's
pin and, when an adoption is in force, the adopted revision's. -/
theorem adopt_read_implements (r : Slice U8) (a p : Option (Slice U8)) :
    plan.adopt.read r a p ⦃ x => adoptedOf x =
      Calculus.adopt (premiseTri (Core.Premise.revisionOf r.val (p.map (·.val))))
        (a.map fun v => premiseTri (Core.Premise.revisionOf v.val (p.map (·.val)))) ⦄ := by
  apply WP.spec_mono (Core.Adopt.read_spec r a p)
  intro x hx; subst hx
  cases a <;> simp [Core.Adopt.readOf, adoptedOf, Calculus.adopt]

/-- `plan::adopt::check` is `Calculus.admit` over its facts: an adoption is
written exactly when every one holds. -/
theorem adopt_check_implements (w : Bool) (n : plan.Node) (sup d : Bool) (f : Slice U8)
    (p : Option (Slice U8)) (a : Bool) :
    plan.adopt.check w n sup d f p a ⦃ r => r = .Ok () ↔ Calculus.admit .deny
      [ofBool w, ofBool n.done, ofBool !sup, ofBool d, ofBool p.isSome, ofBool a,
        ofBool (match p with | some x => decide (x.val ≠ f.val) | none => false)] = .pass ⦄ := by
  apply WP.spec_mono (Core.Adopt.check_spec w n sup d f p a)
  intro r hr
  rw [Calculus.admit_pass_iff]
  rcases r with _ | e
  · obtain ⟨hw, hd, hs, hdd, ha, x, hp, hne⟩ := hr
    subst hp
    simp [hw, hd, hs, hdd, ha, hne]
  · cases e
    case Same =>
      obtain ⟨hw, hd, hs, hdd, ha, x, hp, he⟩ := hr
      subst hp
      simp [hw, hd, hs, hdd, ha, he]
    all_goals simp_all
