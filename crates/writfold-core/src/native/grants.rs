//! Lending `Act::Plan` to a child and narrowing what a child may ask the
//! operator for (#478, #552, #1353, `proofs/Calculus/Grants.lean`).
//! All other permissions live in [`super::authority::attenuate`]; the plan
//! writer is a single resource that is lent on spawn and returned once when
//! the child ends.
//!
//! Laws (each a theorem in `Calculus.Grants`, linked by `lend_implements`,
//! `give_back_implements`, `askable_meet_implements`, `can_raise_implements`):
//! - `one_plan_writer`: after a spawn, at most one of parent and child holds
//!   the plan writer.
//! - `lend_needs_spawn`: only a parent that may spawn lends.
//! - `plan_needs_ask_and_parent`: a child holds the plan writer only if its
//!   spawn asked for it and its parent held it.
//! - `lend_then_give_back`: spawning and then ending returns to the parent
//!   exactly what it held.
//! - `askable_narrow`: a child's `askable` set is the meet of what its spawn
//!   asked and its parent's, at any depth.
//! - `request_within_askable`: a permission request is raised only for an
//!   effect its agent may ask for; otherwise the call is denied with no box.
//! - `ask_needs_ask`: an `ask` call by an agent without the `ask` effect is
//!   denied.

/// Whether a parent that may spawn lends `Act::Plan` to a child that asks
/// for it. Returns `(parent_keeps_plan, child_gets_plan)`, or `None` when
/// the parent may not spawn.
pub fn lend(parent_spawn: bool, parent_plan: bool, asks_plan: bool) -> Option<(bool, bool)> {
    if parent_spawn {
        let kid = asks_plan && parent_plan;
        let kept = if kid { false } else { parent_plan };
        Some((kept, kid))
    } else {
        None
    }
}

/// What the parent holds of `Act::Plan` once the child ends: the plan
/// writer returns if the child held it.
pub fn give_back(kept_plan: bool, kid_plan: bool) -> bool {
    kept_plan || kid_plan
}

/// Whether a child may ask the operator for one effect (#552): the meet of
/// what its spawn asked and what its parent may ask, only when its parent
/// may spawn.
pub fn askable_meet(parent_spawn: bool, parent_askable: bool, spawn_asks: bool) -> bool {
    if parent_spawn {
        parent_askable && spawn_asks
    } else {
        false
    }
}

/// Whether an agent may raise a request to the operator (#552): the effect
/// must be in its `askable` set (`request_within_askable`), and an `ask`
/// tool call also requires holding the `ask` effect (`ask_needs_ask`).
pub fn can_raise(in_askable: bool, is_ask_call: bool, holds_ask: bool) -> bool {
    if is_ask_call {
        in_askable && holds_ask
    } else {
        in_askable
    }
}

#[cfg(test)]
mod tests;
