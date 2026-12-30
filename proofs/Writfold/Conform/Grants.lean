import Calculus.Grants
import Extracted.WritfoldCore.Native.Grants

/-!
# Lending `Act::Plan` to a child (#478, #1353)

`native::grants::{lend, give_back}` implement `Calculus.Grants` for every
boolean combination of parent spawn, parent plan and asked plan.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

theorem lend_implements (parent_spawn parent_plan asks_plan : Bool) :
    native.grants.lend parent_spawn parent_plan asks_plan ⦃ r =>
      r = Calculus.Grants.lend parent_spawn parent_plan asks_plan ⦄ := by
  cases parent_spawn <;> cases parent_plan <;> cases asks_plan <;>
    simp [native.grants.lend, Calculus.Grants.lend, WP.spec_ok, Std.bind_ok]

theorem give_back_implements (kept_plan kid_plan : Bool) :
    native.grants.give_back kept_plan kid_plan ⦃ r =>
      r = Calculus.Grants.giveBack kept_plan kid_plan ⦄ := by
  cases kept_plan <;> cases kid_plan <;>
    simp [native.grants.give_back, Calculus.Grants.giveBack, WP.spec_ok]

theorem askable_meet_implements (parent_spawn parent_askable spawn_asks : Bool) :
    native.grants.askable_meet parent_spawn parent_askable spawn_asks ⦃ r =>
      r = Calculus.Grants.askableMeet parent_spawn parent_askable spawn_asks ⦄ := by
  cases parent_spawn <;> cases parent_askable <;> cases spawn_asks <;>
    simp [native.grants.askable_meet, Calculus.Grants.askableMeet, WP.spec_ok]

theorem can_raise_implements (in_askable is_ask_call holds_ask : Bool) :
    native.grants.can_raise in_askable is_ask_call holds_ask ⦃ r =>
      r = Calculus.Grants.canRaise in_askable is_ask_call holds_ask ⦄ := by
  cases in_askable <;> cases is_ask_call <;> cases holds_ask <;>
    simp [native.grants.can_raise, Calculus.Grants.canRaise, WP.spec_ok]

end Writfold.Core.Conform
