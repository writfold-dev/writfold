//! Budgets for children (#525, `proofs/Calculus/Budget.lean`). A child gets
//! a budget and can never spend more than its parent had left: model
//! requests (fuel) are reserved out of the parent's at the spawn and
//! returned once at the child's end, spawn depth shrinks by one at every
//! spawn, and live children are bounded.
//!
//! Laws (each a theorem in `Calculus.Budget`, linked by `*_implements`):
//! - `budget_narrow`: a child's fuel is at most what was asked and at most
//!   what its parent had left; its depth is one less than its parent's.
//! - `reserve_conserved`: the parent's fuel plus its reservations never
//!   exceed what it held before a spawn.
//! - `refund_once`: a child's unspent fuel returns exactly once, at its end.
//! - `spent_never_requests`: with no fuel left, `spend` refuses.
//! - `depth_bounded`, `fanout_bounded`: a spawn at depth zero, or with the
//!   live-children limit reached, is refused.
//! - `granted_can_work`: a granted child can make at least one request.
//! - `parent_keeps_one`: a spawn leaves its parent at least one request.
//! - `shares_fit`, `parent_keeps_a_share`, `order_does_not_matter`: the
//!   spawns of one response share what the parent has ([`share`]).

/// Model requests a child gets when nothing else is asked (owner, 18 December 2026).
pub const DEFAULT_FUEL: u64 = 20;
/// How deep spawns may nest below the root.
pub const DEFAULT_DEPTH: u8 = 2;
/// How many children one agent may have live at once.
pub const DEFAULT_LIVE: u8 = 8;

/// One agent's budget.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Budget {
    /// Model requests left.
    pub fuel: u64,
    /// What was reserved for it at its spawn (its fuel never exceeds it).
    pub granted: u64,
    /// Fuel reserved out of `fuel` for its live children.
    pub reserved: u64,
    /// How many more levels of children it may have.
    pub depth: u8,
    /// Its live children.
    pub live: u8,
    /// Its reservation is still held by its parent.
    pub open: bool,
}

/// A spawn's answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    Granted,
    /// The parent is at depth zero.
    NoDepth,
    /// The parent already has the most live children.
    Full,
    /// Reserving would overflow the parent's account.
    Overflow,
    /// The child would be given no request at all.
    NoRequests,
}

/// A root's budget.
pub fn root(fuel: u64, depth: u8) -> Budget {
    Budget {
        fuel,
        granted: fuel,
        reserved: 0,
        depth,
        live: 0,
        open: false,
    }
}

/// The budget of no agent, given to a refused spawn.
fn none() -> Budget {
    root(0, 0)
}

/// What each spawn of one response may be granted, of the `fuel` the parent
/// held when the response arrived and the `together` spawns it asked for.
/// The parent keeps one request, and a spawn that named no number counts it
/// as one more sharer.
pub fn share(fuel: u64, together: u64, named: bool) -> u64 {
    let spare = if fuel == 0 { 0 } else { fuel - 1 };
    if named {
        let sharers = if together == 0 { 1 } else { together };
        spare / sharers
    } else if together == u64::MAX {
        0
    } else {
        spare / (together + 1)
    }
}

/// Reserve a child's budget out of the parent's: at most `asked`, at most
/// its `cap` ([`share`]), and never the parent's last request. Returns the
/// parent, the child and the verdict; a refusal changes nothing.
pub fn child(parent: Budget, asked: u64, cap: u64, max_live: u8) -> (Budget, Budget, Verdict) {
    if parent.depth == 0 {
        return (parent, none(), Verdict::NoDepth);
    }
    if parent.live >= max_live {
        return (parent, none(), Verdict::Full);
    }
    let spare = if parent.fuel == 0 { 0 } else { parent.fuel - 1 };
    let allowed = if cap < spare { cap } else { spare };
    let grant = if asked < allowed { asked } else { allowed };
    if grant == 0 {
        return (parent, none(), Verdict::NoRequests);
    }
    if grant > u64::MAX - parent.reserved {
        return (parent, none(), Verdict::Overflow);
    }
    let held = Budget {
        fuel: parent.fuel - grant,
        reserved: parent.reserved + grant,
        live: parent.live + 1,
        ..parent
    };
    let kid = Budget {
        fuel: grant,
        granted: grant,
        reserved: 0,
        depth: parent.depth - 1,
        live: 0,
        open: true,
    };
    (held, kid, Verdict::Granted)
}

/// One model request: refused with no fuel left.
pub fn spend(budget: Budget) -> (Budget, bool) {
    if budget.fuel == 0 {
        (budget, false)
    } else {
        let next = Budget {
            fuel: budget.fuel - 1,
            ..budget
        };
        (next, true)
    }
}

/// A child ends: its unspent fuel returns to its parent and its reservation
/// is released, once. Returns the parent, the child and whether it did.
pub fn refund(parent: Budget, kid: Budget) -> (Budget, Budget, bool) {
    if !kid.open || parent.live == 0 || kid.granted > parent.reserved || kid.fuel > kid.granted {
        return (parent, kid, false);
    }
    if kid.fuel > u64::MAX - parent.fuel {
        return (parent, kid, false);
    }
    let back = Budget {
        fuel: parent.fuel + kid.fuel,
        reserved: parent.reserved - kid.granted,
        live: parent.live - 1,
        ..parent
    };
    let closed = Budget {
        fuel: 0,
        open: false,
        ..kid
    };
    (back, closed, true)
}

/// Grant `add` more model requests to a budget without disturbing any live
/// child reservations (`fuel_conserved`, #1839).
pub fn grant(budget: Budget, add: u64) -> (Budget, bool) {
    if add > u64::MAX - budget.fuel || add > u64::MAX - budget.granted {
        return (budget, false);
    }
    let next = Budget {
        fuel: budget.fuel + add,
        granted: budget.granted + add,
        ..budget
    };
    (next, true)
}

/// Hand a live child turn `kid` from its current owner `from` up one level
/// to `from`'s own owner `to` (#1840): `kid`'s reservation moves from `from`
/// to `to` so when `kid` ends its unspent fuel returns to `to` and fuel is
/// conserved across the tree.
pub fn hand_over(from: Budget, to: Budget, kid: Budget, max_live: u8) -> (Budget, Budget, bool) {
    if !kid.open
        || !from.open
        || from.live == 0
        || to.live >= max_live
        || kid.granted > from.reserved
        || kid.granted > from.granted
        || from.fuel > from.granted - kid.granted
    {
        return (from, to, false);
    }
    let from_next = Budget {
        granted: from.granted - kid.granted,
        reserved: from.reserved - kid.granted,
        live: from.live - 1,
        ..from
    };
    let to_next = Budget {
        live: to.live + 1,
        ..to
    };
    (from_next, to_next, true)
}

#[cfg(test)]
mod tests;
