//! Multi-parent kind graph, field meet, lifecycle check, built-in extension
//! narrowing, and abstract kind fit (#1814, #1763, #1756).
//!
//! Pure, IO-free kernels extracted with Charon/Aeneas and proved against
//! `proofs/Calculus/KindGraph.lean` in `proofs/Writfold/Conform/KindGraph.lean`.

use super::{Fit, Shape};
use crate::account::search;
use crate::guard::Fact;
use alloc::vec::Vec;

/// Saturating `usize` product without external `saturating_mul` axioms.
pub fn idx_mul(a: usize, b: usize) -> usize {
    if a == 0 {
        0
    } else if b > usize::MAX / a {
        usize::MAX
    } else {
        a * b
    }
}

/// Whether `src` has a read parent edge to `dst` in the `n × n` parent matrix.
pub fn parent_edge(n: usize, read: &[bool], edges: &[bool], src: usize, dst: usize) -> bool {
    if src >= n || dst >= n || src >= read.len() || !read[src] {
        return false;
    }
    let idx = idx_mul(src, n).saturating_add(dst);
    idx < edges.len() && edges[idx]
}

/// Whether any `src < n` in `reached` has a read parent edge to `dst`.
pub fn step_scan(n: usize, read: &[bool], edges: &[bool], reached: &[bool], dst: usize) -> bool {
    let mut src = 0;
    while src < n {
        if src < reached.len() && reached[src] && parent_edge(n, read, edges, src, dst) {
            return true;
        }
        src += 1;
    }
    false
}

/// Whether `dst` is reached after one relaxation step over the parent graph.
pub fn step_one(n: usize, read: &[bool], edges: &[bool], reached: &[bool], dst: usize) -> bool {
    if dst < reached.len() && reached[dst] {
        true
    } else {
        step_scan(n, read, edges, reached, dst)
    }
}

/// One relaxation round over `0..n` in the parent graph.
pub fn step_graph(n: usize, read: &[bool], edges: &[bool], reached: &[bool]) -> Vec<bool> {
    let mut next = Vec::new();
    let mut dst = 0;
    while dst < n {
        next.push(step_one(n, read, edges, reached, dst));
        dst += 1;
    }
    next
}

/// Fixed-point ancestor set reached from `init` in `n` rounds.
pub fn reach_from(n: usize, read: &[bool], edges: &[bool], init: Vec<bool>) -> Vec<bool> {
    let mut cur = init;
    let mut round = 0;
    while round < n {
        cur = step_graph(n, read, edges, &cur);
        round += 1;
    }
    cur
}

/// Singleton starting set `{kind}` over `0..n`.
pub fn singleton(n: usize, kind: usize) -> Vec<bool> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        out.push(i == kind);
        i += 1;
    }
    out
}

/// 1-hop parent frontier of `kind` over `0..n`.
pub fn parents_of(n: usize, read: &[bool], edges: &[bool], kind: usize) -> Vec<bool> {
    let mut out = Vec::new();
    let mut j = 0;
    while j < n {
        out.push(parent_edge(n, read, edges, kind, j));
        j += 1;
    }
    out
}

/// Whether every reached node `i < n` was read and `kinds_whole` holds.
pub fn graph_whole(n: usize, read: &[bool], reached: &[bool], kinds_whole: bool) -> bool {
    if !kinds_whole {
        return false;
    }
    let mut i = 0;
    while i < n {
        if i < reached.len() && reached[i] && (i >= read.len() || !read[i]) {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether any reached node `i < n` is marked in `listed`.
pub fn any_listed(n: usize, reached: &[bool], listed: &[bool]) -> bool {
    let mut i = 0;
    while i < n {
        if i < reached.len() && reached[i] && i < listed.len() && listed[i] {
            return true;
        }
        i += 1;
    }
    false
}

/// Three-valued `is_a` over a multi-parent graph (`Calculus.KindGraph.isAGraph`, #1814):
/// `Met` by any read path to a listed kind; `Unmet` only when `kinds_whole` holds,
/// every reached kind read, and no listed kind is reached; `Unknown` otherwise.
pub fn is_a_graph(
    n: usize,
    read: &[bool],
    edges: &[bool],
    listed: &[bool],
    kind: usize,
    kinds_whole: bool,
) -> Fact {
    if kind >= n {
        let hit = kind < listed.len() && listed[kind];
        return search(false, hit);
    }
    let init = singleton(n, kind);
    let reached = reach_from(n, read, edges, init);
    let found = any_listed(n, &reached, listed);
    let whole = graph_whole(n, read, &reached, kinds_whole);
    search(whole, found)
}

/// Whether kind `k` reaches itself in one or more parent steps (#1814).
pub fn kind_has_cycle(n: usize, read: &[bool], edges: &[bool], k: usize) -> bool {
    if k >= n {
        return false;
    }
    let init = parents_of(n, read, edges, k);
    let reached = reach_from(n, read, edges, init);
    k < reached.len() && reached[k]
}

/// Whether the kind graph is acyclic (`Calculus.KindGraph.kindsAcyclic`, #1814):
/// no kind `k < n` is its own ancestor.
pub fn kinds_acyclic(n: usize, read: &[bool], edges: &[bool]) -> bool {
    let mut k = 0;
    while k < n {
        if kind_has_cycle(n, read, edges, k) {
            return false;
        }
        k += 1;
    }
    true
}

/// Lower bound `sub` is at least as tight as `sup` (`None` means `-∞`).
pub fn lo_narrows(sub: Option<i64>, sup: Option<i64>) -> bool {
    match sup {
        None => true,
        Some(b) => match sub {
            None => false,
            Some(a) => b <= a,
        },
    }
}

/// Upper bound `sub` is at least as tight as `sup` (`None` means `+∞`).
pub fn hi_narrows(sub: Option<i64>, sup: Option<i64>) -> bool {
    match sup {
        None => true,
        Some(b) => match sub {
            None => false,
            Some(a) => a <= b,
        },
    }
}

/// Whether field shape `sub` narrows `sup` (`Calculus.KindGraph.shapeNarrows`, #1814, #1763).
/// For `OneOf` vs `OneOf`, `words_sub` states whether `sub`'s word list is a subset of `sup`'s.
pub fn shape_narrows(sub: &Shape, sup: &Shape, words_sub: bool) -> bool {
    match (sub, sup) {
        (Shape::Text, Shape::Text) => true,
        (Shape::Bool, Shape::Bool) => true,
        (Shape::OneOf, Shape::Text) => true,
        (Shape::OneOf, Shape::OneOf) => words_sub,
        (Shape::Int(lo1, hi1), Shape::Int(lo2, hi2)) => {
            lo_narrows(*lo1, *lo2) && hi_narrows(*hi1, *hi2)
        }
        _ => false,
    }
}

/// Whether declaration `cand` narrows every declaration `0..n` in the `n × n` matrix.
pub fn narrows_all(n: usize, matrix: &[bool], cand: usize) -> bool {
    let mut j = 0;
    while j < n {
        let idx = idx_mul(cand, n).saturating_add(j);
        if idx >= matrix.len() || !matrix[idx] {
            return false;
        }
        j += 1;
    }
    true
}

/// Field meet (`Calculus.KindGraph.fieldMeet`, #1814): returns `Some(i)` when declaration
/// `i < n` narrows every declaration reaching a kind, or `None` when none does (conflict).
pub fn field_meet(n: usize, matrix: &[bool]) -> Option<usize> {
    let mut i = 0;
    while i < n {
        if narrows_all(n, matrix, i) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Result of checking lifecycles across a kind and all its ancestors (#1814).
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum LifeCheck {
    None,
    One(u32),
    Conflict { first: u32, second: u32 },
}

/// At most one lifecycle across a kind and all its ancestors (`Calculus.KindGraph.oneLifecycle`, #1814).
/// Returns `Conflict(min, max)` when two distinct lifecycles appear, independent of scan order.
pub fn one_lifecycle(lives: &[Option<u32>]) -> LifeCheck {
    let mut has = false;
    let mut prev: u32 = 0;
    let mut i = 0;
    while i < lives.len() {
        let cur = lives[i];
        match cur {
            None => {}
            Some(id) => {
                if !has {
                    has = true;
                    prev = id;
                } else if prev != id {
                    if prev < id {
                        return LifeCheck::Conflict {
                            first: prev,
                            second: id,
                        };
                    } else {
                        return LifeCheck::Conflict {
                            first: id,
                            second: prev,
                        };
                    }
                }
            }
        }
        i += 1;
    }
    if has {
        LifeCheck::One(prev)
    } else {
        LifeCheck::None
    }
}

/// Whether a project's extension of a built-in kind is valid (`Calculus.KindGraph.extensionValid`, #1763):
/// keeps every built-in field, narrows every overridden built-in field, and keeps the built-in lifecycle.
pub fn extension_valid(keeps_base_fields: bool, all_narrow: bool, changes_lifecycle: bool) -> bool {
    keeps_base_fields && all_narrow && !changes_lifecycle
}

/// Abstract kind place (`Calculus.KindGraph.abstractFit`, #1756):
/// a record whose own kind is abstract is `Misfit` (a witness); a subkind fits when `whole`.
pub fn abstract_fit(is_abstract: bool, is_own_kind: bool, whole: bool) -> Fit {
    if is_abstract && is_own_kind {
        Fit::Misfit
    } else if !whole {
        Fit::Untyped
    } else {
        Fit::Fits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diamond_and_unread_graph_reach() {
        // 0: svc -> 1 (workload), 2 (audited); 1 -> 3 (asset); 2 -> 3 (asset)
        let n = 4;
        let read = [true, true, true, true];
        let mut edges = [false; 16];
        edges[1] = true; // 0 -> 1
        edges[2] = true; // 0 -> 2
        edges[4 + 3] = true; // 1 -> 3
        edges[8 + 3] = true; // 2 -> 3
        assert!(kinds_acyclic(n, &read, &edges));
        let listed_asset = [false, false, false, true];
        assert_eq!(
            is_a_graph(n, &read, &edges, &listed_asset, 0, true),
            Fact::Met
        );
        let listed_other = [false, false, false, false];
        assert_eq!(
            is_a_graph(n, &read, &edges, &listed_other, 0, true),
            Fact::Unmet
        );
        assert_eq!(
            is_a_graph(n, &read, &edges, &listed_other, 0, false),
            Fact::Unknown
        );
        // Unread parent still allows Met via read path, but withholds Unmet.
        let partial = [true, true, false, true];
        assert_eq!(
            is_a_graph(n, &partial, &edges, &listed_asset, 0, true),
            Fact::Met
        );
        assert_eq!(
            is_a_graph(n, &partial, &edges, &listed_other, 0, true),
            Fact::Unknown
        );
        // Cycle 3 -> 0 detected.
        edges[12] = true;
        assert!(!kinds_acyclic(n, &read, &edges));
    }

    #[test]
    fn shape_narrowing_field_meet_and_lifecycles() {
        let wide = Shape::Int(Some(0), Some(20));
        let a = Shape::Int(Some(0), Some(10));
        let b = Shape::Int(Some(5), Some(20));
        let meet = Shape::Int(Some(5), Some(10));
        assert!(shape_narrows(&a, &wide, false));
        assert!(shape_narrows(&meet, &a, false));
        assert!(shape_narrows(&meet, &b, false));
        assert!(!shape_narrows(&a, &b, false));
        assert!(shape_narrows(&Shape::OneOf, &Shape::Text, false));
        // Conflict between a and b alone (2x2 matrix: only diagonal true)
        assert_eq!(field_meet(2, &[true, false, false, true]), None);
        // Resolved when meet is added (index 2 narrows 0, 1, 2)
        let m3 = [true, false, false, false, true, false, true, true, true];
        assert_eq!(field_meet(3, &m3), Some(2));
        // Lifecycle checks are order-independent.
        assert_eq!(one_lifecycle(&[None, Some(3), Some(3)]), LifeCheck::One(3));
        assert_eq!(
            one_lifecycle(&[Some(7), Some(2)]),
            LifeCheck::Conflict {
                first: 2,
                second: 7
            }
        );
        assert_eq!(
            one_lifecycle(&[Some(2), Some(7)]),
            LifeCheck::Conflict {
                first: 2,
                second: 7
            }
        );
        assert!(extension_valid(true, true, false));
        assert!(!extension_valid(true, false, false));
        assert!(!extension_valid(true, true, true));
        assert_eq!(abstract_fit(true, true, false), Fit::Misfit);
        assert_eq!(abstract_fit(true, false, true), Fit::Fits);
        assert_eq!(abstract_fit(true, false, false), Fit::Untyped);
    }
}
