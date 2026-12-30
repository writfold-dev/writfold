//! Rules over records (law Q, #1758, docs/rfcs/2026-12-26-rules-over-records.md).
//!
//! Pure three-valued relational logic with transitive closure over a finite KB
//! `View`: `eval`, `reach`, `reach_back`, `plan`, `witness`, `lone_t`, `cost`.
//! Extracted with Charon/Aeneas and linked to `proofs/Calculus/Rule.lean`.

use crate::guard::Fact;
use alloc::vec::Vec;

pub mod acyclic;
pub mod cost;
pub mod eval;
pub mod plan;
pub mod reach;
pub mod var;
pub mod view;

/// One domain of records as listed by the reader.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Domain {
    pub whole: bool,
    pub recs: Vec<u32>,
}

/// One unary atom entry `(pred, item) -> val`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnEntry {
    pub pred: u32,
    pub item: u32,
    pub val: Fact,
}

/// One binary atom entry `(rel, src, dst) -> val`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BinEntry {
    pub rel: u32,
    pub src: u32,
    pub dst: u32,
    pub val: Fact,
}

/// A finite KB view as read from files.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct View {
    pub domains: Vec<Domain>,
    pub un: Vec<UnEntry>,
    pub bin: Vec<BinEntry>,
    pub default_un: Fact,
    pub default_bin: Fact,
}

/// One node of a post-order formula arena (`child < idx`).
///
/// Variables are De Bruijn indices (`0` is the innermost bound variable).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Node {
    Un {
        pred: u32,
        var: usize,
    },
    Bin {
        rel: u32,
        left: usize,
        right: usize,
    },
    Same {
        left: usize,
        right: usize,
    },
    Not {
        child: usize,
    },
    And {
        left: usize,
        right: usize,
    },
    Some {
        dom: usize,
        body: usize,
    },
    Reach {
        dom: usize,
        body: usize,
        src: usize,
        dst: usize,
    },
}

/// Saturating `usize` multiplication without external `saturating_mul` axioms.
pub fn sat_mul(a: usize, b: usize) -> usize {
    if a == 0 {
        0
    } else if b > usize::MAX / a {
        usize::MAX
    } else {
        a * b
    }
}

/// Three-valued negation (`Calculus.Tri.not`).
pub fn not_t(a: Fact) -> Fact {
    match a {
        Fact::Met => Fact::Unmet,
        Fact::Unmet => Fact::Met,
        Fact::Unknown => Fact::Unknown,
    }
}

/// Three-valued conjunction (`Calculus.Tri.and`).
pub fn and_t(a: Fact, b: Fact) -> Fact {
    match (a, b) {
        (Fact::Unmet, _) | (_, Fact::Unmet) => Fact::Unmet,
        (Fact::Met, Fact::Met) => Fact::Met,
        _ => Fact::Unknown,
    }
}

/// Three-valued existential quantification (`Calculus.Rule.someT`).
pub fn some_t(whole: bool, vals: &[Fact]) -> Fact {
    let mut all_unmet = true;
    let mut i = 0;
    while i < vals.len() {
        match vals[i] {
            Fact::Met => return Fact::Met,
            Fact::Unmet => {}
            Fact::Unknown => all_unmet = false,
        }
        i += 1;
    }
    if whole && all_unmet {
        Fact::Unmet
    } else {
        Fact::Unknown
    }
}

/// Three-valued "at most one" (`Calculus.Rule.loneT`).
pub fn lone_t(whole: bool, vals: &[Fact]) -> Fact {
    let mut mets: usize = 0;
    let mut unks: usize = 0;
    let mut i = 0;
    while i < vals.len() {
        match vals[i] {
            Fact::Met => {
                mets = mets.saturating_add(1);
                if mets >= 2 {
                    return Fact::Unmet;
                }
            }
            Fact::Unmet => {}
            Fact::Unknown => {
                unks = unks.saturating_add(1);
            }
        }
        i += 1;
    }
    if whole && unks == 0 {
        Fact::Met
    } else {
        Fact::Unknown
    }
}

/// Lookup a unary atom in `entries`, returning `fallback` when absent.
pub fn un_val(entries: &[UnEntry], pred: u32, item: u32, fallback: Fact) -> Fact {
    let mut i = 0;
    while i < entries.len() {
        let e = entries[i];
        if e.pred == pred && e.item == item {
            return e.val;
        }
        i += 1;
    }
    fallback
}

/// Lookup a binary atom in `entries`, returning `fallback` when absent.
pub fn bin_val(entries: &[BinEntry], rel: u32, src: u32, dst: u32, fallback: Fact) -> Fact {
    let mut i = 0;
    while i < entries.len() {
        let e = entries[i];
        if e.rel == rel && e.src == src && e.dst == dst {
            return e.val;
        }
        i += 1;
    }
    fallback
}

/// Read De Bruijn variable `var` from a stack-ordered environment
/// (`env[env.len() - 1]` is variable `0`).
pub fn env_get(env: &[u32], var: usize) -> u32 {
    if var < env.len() {
        env[env.len() - 1 - var]
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn combinators_match_three_valued_logic() {
        assert_eq!(some_t(true, &[]), Fact::Unmet);
        assert_eq!(some_t(false, &[]), Fact::Unknown);
        assert_eq!(some_t(false, &[Fact::Unknown, Fact::Met]), Fact::Met);
        assert_eq!(some_t(true, &[Fact::Unmet, Fact::Unknown]), Fact::Unknown);

        assert_eq!(lone_t(true, &[]), Fact::Met);
        assert_eq!(lone_t(true, &[Fact::Met, Fact::Unmet]), Fact::Met);
        assert_eq!(lone_t(false, &[Fact::Met, Fact::Met]), Fact::Unmet);
        assert_eq!(lone_t(true, &[Fact::Met, Fact::Unknown]), Fact::Unknown);
    }

    #[test]
    fn eval_reach_plan_witness_and_cost_work_together() {
        // Domain 0: [10, 20, 30], whole = true
        // Edge rel=1: 10 -> 20 -> 30, unary pred=2: retired(30) = Met
        let view = View {
            domains: vec![Domain {
                whole: true,
                recs: vec![10, 20, 30],
            }],
            un: vec![
                UnEntry {
                    pred: 2,
                    item: 10,
                    val: Fact::Unmet,
                },
                UnEntry {
                    pred: 2,
                    item: 20,
                    val: Fact::Unmet,
                },
                UnEntry {
                    pred: 2,
                    item: 30,
                    val: Fact::Met,
                },
            ],
            bin: vec![
                BinEntry {
                    rel: 1,
                    src: 10,
                    dst: 20,
                    val: Fact::Met,
                },
                BinEntry {
                    rel: 1,
                    src: 20,
                    dst: 30,
                    val: Fact::Met,
                },
            ],
            default_un: Fact::Unmet,
            default_bin: Fact::Unmet,
        };
        // Does 10 reach 30?
        let nodes = vec![
            Node::Bin {
                rel: 1,
                left: 1,
                right: 0,
            },
            Node::Reach {
                dom: 0,
                body: 0,
                src: 1,
                dst: 0,
            },
        ];
        // Stack order: env = [10, 30] => var 0 = 30, var 1 = 10
        assert_eq!(eval::eval(&view, &nodes, 1, &[10, 30]), Fact::Met);
        assert_eq!(eval::eval(&view, &nodes, 1, &[30, 10]), Fact::Unmet);

        // Witness for `all x in dom 0: !retired(x)` => 30 breaks it
        let w_nodes = vec![Node::Un { pred: 2, var: 0 }, Node::Not { child: 0 }];
        assert_eq!(eval::witness(&view, &w_nodes, 0, 1, &[]), Some(30));

        // Hoisting plan: some x in dom 0: (un(2, 1) && un(2, 0))
        let p_nodes = vec![
            Node::Un { pred: 2, var: 1 },
            Node::Un { pred: 2, var: 0 },
            Node::And { left: 0, right: 1 },
            Node::Some { dom: 0, body: 2 },
        ];
        let (planned, proot) = plan::plan(&p_nodes, 3);
        assert_eq!(
            eval::eval(&view, &p_nodes, 3, &[10]),
            eval::eval(&view, &planned, proot, &[10])
        );
        assert!(cost::cost(&[3], &planned, proot) <= cost::cost(&[3], &p_nodes, 3));
    }
}
