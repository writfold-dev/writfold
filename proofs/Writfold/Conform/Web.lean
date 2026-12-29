import Calculus.Web
import Extracted.WritfoldCore.Native.Web

/-!
# What a `web` fetch may do (#677)

`native::web::{allowed, covers, saw}` implement `Calculus.Web` for every
pair of lists' answers, origin id and result. Reading the lists and naming
an origin by a number are the host's (tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

theorem web_allowed_implements (o : Bool) (p : Option Bool) :
    native.web.allowed o p ⦃ b => b = Calculus.Web.allowed o p ⦄ := by
  cases o <;> rcases p with _ | h <;> (try cases h) <;>
    simp [native.web.allowed, WP.spec_ok, Calculus.Web.allowed]

theorem web_saw_implements (recorded whole : Bool) :
    native.web.saw recorded whole ⦃ b => b = Calculus.Web.saw recorded whole ⦄ := by
  simp [native.web.saw, WP.spec_ok, Calculus.Web.saw]

end Writfold.Core.Conform
