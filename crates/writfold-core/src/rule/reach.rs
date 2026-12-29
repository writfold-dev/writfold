//! Computable forward and backward reachability kernels (`Calculus.Rule.reachFuel`,
//! `Calculus.Rule.reachBackFuel`, #1758).

use super::sat_mul;
use crate::guard::Fact;
use alloc::vec::Vec;

/// Whether edge fact `val` counts under `must` (`true`: only `Met`; `false`: not `Unmet`).
pub fn edge_ok(val: Fact, must: bool) -> bool {
    if must {
        matches!(val, Fact::Met)
    } else {
        !matches!(val, Fact::Unmet)
    }
}

/// Initialize the 1-hop forward frontier from `x` into `N`.
pub fn init_fwd(n: usize, from_x: &[Fact], must: bool) -> Vec<bool> {
    let mut out = Vec::new();
    let mut j = 0;
    while j < n {
        let ok = if j < from_x.len() {
            edge_ok(from_x[j], must)
        } else {
            false
        };
        out.push(ok);
        j += 1;
    }
    out
}

/// Whether any `src < n` in `reached` has an edge to `dst`.
pub fn step_fwd_scan(n: usize, between: &[Fact], reached: &[bool], dst: usize, must: bool) -> bool {
    let mut src = 0;
    while src < n {
        if src < reached.len() && reached[src] {
            let idx = sat_mul(src, n).saturating_add(dst);
            if idx < between.len() && edge_ok(between[idx], must) {
                return true;
            }
        }
        src += 1;
    }
    false
}

/// Whether node `dst` is reached in one more forward step from `reached`.
pub fn step_fwd_one(n: usize, between: &[Fact], reached: &[bool], dst: usize, must: bool) -> bool {
    if dst < reached.len() && reached[dst] {
        true
    } else {
        step_fwd_scan(n, between, reached, dst, must)
    }
}

/// One forward relaxation round over `N`.
pub fn step_fwd(n: usize, between: &[Fact], reached: &[bool], must: bool) -> Vec<bool> {
    let mut next = Vec::new();
    let mut dst = 0;
    while dst < n {
        next.push(step_fwd_one(n, between, reached, dst, must));
        dst += 1;
    }
    next
}

/// Whether any node in `reached` has an edge to `y`.
pub fn any_to_y(n: usize, reached: &[bool], to_y: &[Fact], must: bool) -> bool {
    let mut i = 0;
    while i < n {
        if i < reached.len() && reached[i] && i < to_y.len() && edge_ok(to_y[i], must) {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether `x` reaches `y` through `N` in at most `n` inner relaxation rounds.
pub fn has_path(
    n: usize,
    direct: Fact,
    from_x: &[Fact],
    to_y: &[Fact],
    between: &[Fact],
    must: bool,
) -> bool {
    if edge_ok(direct, must) {
        return true;
    }
    let mut reached = init_fwd(n, from_x, must);
    let mut round = 0;
    while round < n {
        reached = step_fwd(n, between, &reached, must);
        round += 1;
    }
    any_to_y(n, &reached, to_y, must)
}

/// Three-valued forward reachability (`Calculus.Rule.reachFuel` / `reachT`).
pub fn reach(
    whole: bool,
    n: usize,
    direct: Fact,
    from_x: &[Fact],
    to_y: &[Fact],
    between: &[Fact],
) -> Fact {
    if has_path(n, direct, from_x, to_y, between, true) {
        Fact::Met
    } else if whole && !has_path(n, direct, from_x, to_y, between, false) {
        Fact::Unmet
    } else {
        Fact::Unknown
    }
}

/// Whether any target `0..m` has an edge from row `base` in `table`.
pub fn any_target_row(m: usize, table: &[Fact], base: usize, must: bool) -> bool {
    let mut t = 0;
    while t < m {
        let idx = base.saturating_add(t);
        if idx < table.len() && edge_ok(table[idx], must) {
            return true;
        }
        t += 1;
    }
    false
}

/// Initialize the 1-hop backward frontier of nodes in `N` reaching any target.
pub fn init_bwd(n: usize, m: usize, to_targets: &[Fact], must: bool) -> Vec<bool> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let base = sat_mul(i, m);
        out.push(any_target_row(m, to_targets, base, must));
        i += 1;
    }
    out
}

/// Whether `src` has an edge to any `dst < n` in `can_reach`.
pub fn step_bwd_scan(
    n: usize,
    between: &[Fact],
    can_reach: &[bool],
    src: usize,
    must: bool,
) -> bool {
    let mut dst = 0;
    while dst < n {
        if dst < can_reach.len() && can_reach[dst] {
            let idx = sat_mul(src, n).saturating_add(dst);
            if idx < between.len() && edge_ok(between[idx], must) {
                return true;
            }
        }
        dst += 1;
    }
    false
}

/// Whether node `src` can reach the target set in one more backward step.
pub fn step_bwd_one(
    n: usize,
    between: &[Fact],
    can_reach: &[bool],
    src: usize,
    must: bool,
) -> bool {
    if src < can_reach.len() && can_reach[src] {
        true
    } else {
        step_bwd_scan(n, between, can_reach, src, must)
    }
}

/// One backward relaxation round over `N`.
pub fn step_bwd(n: usize, between: &[Fact], can_reach: &[bool], must: bool) -> Vec<bool> {
    let mut next = Vec::new();
    let mut src = 0;
    while src < n {
        next.push(step_bwd_one(n, between, can_reach, src, must));
        src += 1;
    }
    next
}

/// Whether `x` has an edge to any node in `can_reach`.
pub fn any_from_x(n: usize, from_x: &[Fact], can_reach: &[bool], must: bool) -> bool {
    let mut i = 0;
    while i < n {
        if i < can_reach.len() && can_reach[i] && i < from_x.len() && edge_ok(from_x[i], must) {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether `x` reaches any of `m` targets through `N`.
pub fn has_path_back(
    n: usize,
    m: usize,
    direct_targets: &[Fact],
    from_x: &[Fact],
    to_targets: &[Fact],
    between: &[Fact],
    must: bool,
) -> bool {
    if any_target_row(m, direct_targets, 0, must) {
        return true;
    }
    let mut can_reach = init_bwd(n, m, to_targets, must);
    let mut round = 0;
    while round < n {
        can_reach = step_bwd(n, between, &can_reach, must);
        round += 1;
    }
    any_from_x(n, from_x, &can_reach, must)
}

/// Three-valued backward reachability from `m` targets (`Calculus.Rule.reachBackFuel`).
pub fn reach_back(
    whole: bool,
    n: usize,
    m: usize,
    direct_targets: &[Fact],
    from_x: &[Fact],
    to_targets: &[Fact],
    between: &[Fact],
) -> Fact {
    if m == 0 {
        Fact::Unmet
    } else if has_path_back(n, m, direct_targets, from_x, to_targets, between, true) {
        Fact::Met
    } else if whole && !has_path_back(n, m, direct_targets, from_x, to_targets, between, false) {
        Fact::Unmet
    } else {
        Fact::Unknown
    }
}
