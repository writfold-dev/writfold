//! Lending `Act::Plan` to a child (#478, #1353, `proofs/Calculus/Grants.lean`).
//! All other permissions live in [`super::authority::attenuate`]; the plan
//! writer is a single resource that is lent on spawn and returned once when
//! the child ends.
//!
//! Laws (each a theorem in `Calculus.Grants`, linked by `lend_implements`
//! and `give_back_implements`):
//! - `one_plan_writer`: after a spawn, at most one of parent and child holds
//!   the plan writer.
//! - `lend_needs_spawn`: only a parent that may spawn lends.
//! - `plan_needs_ask_and_parent`: a child holds the plan writer only if its
//!   spawn asked for it and its parent held it.
//! - `lend_then_give_back`: spawning and then ending returns to the parent
//!   exactly what it held.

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

#[cfg(test)]
mod tests;
