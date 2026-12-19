import Calculus.Mail
import Extracted.WritfoldCore.Native.Mail

/-!
# Where mail goes (#528)

`native::mail::{route, at_end}` implement `Calculus.Mail` for every count.
How the host assigns addresses and counts holders is tested.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def mailRoute : native.mail.Route → Calculus.Mail.Route
  | .Queue => .queue
  | .Unknown => .unknown
  | .Ambiguous => .ambiguous
  | .Ended => .ended

theorem route_implements (live ended : U32) :
    native.mail.route live ended ⦃ r =>
      mailRoute r = Calculus.Mail.route live.val ended.val ⦄ := by
  unfold native.mail.route Calculus.Mail.route
  split <;> rename_i h1
  · have : live.val = 1 := by simp [h1]
    simp [WP.spec_ok, mailRoute, this]
  · have h1' : live.val ≠ 1 := fun h => h1 (UScalar.eq_of_val_eq (by simpa using h))
    split <;> rename_i h2
    · have : 1 < live.val := by simpa using h2
      simp [WP.spec_ok, mailRoute, h1', this]
    · have h2' : ¬ 1 < live.val := by simpa using h2
      split <;> rename_i h3
      · have : 0 < ended.val := by simpa using h3
        simp [WP.spec_ok, mailRoute, h1', h2', this]
      · have h3' : ¬ 0 < ended.val := by simpa using h3
        simp [WP.spec_ok, mailRoute, h1', h2', h3']

theorem at_end_implements (waiting : U32) :
    native.mail.at_end waiting ⦃ s =>
      (s.bounced.val, s.kept.val) = Calculus.Mail.atEnd waiting.val ⦄ := by
  simp [native.mail.at_end, WP.spec_ok, Calculus.Mail.atEnd]

end Writfold.Core.Conform
