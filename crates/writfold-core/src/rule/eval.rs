//! Iterative three-valued rule evaluator and witness finder (`Calculus.Rule.eval`,
//! `Calculus.Rule.witness`, #1758).

use super::reach::reach;
use super::{Node, View, and_t, bin_val, env_get, not_t, sat_mul, some_t, un_val};
use crate::guard::Fact;
use alloc::vec::Vec;

/// One step on the evaluator's explicit work stack.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    Eval { idx: usize, env: Vec<u32> },
    ApplyNot,
    ApplyAnd,
    ApplySome { whole: bool, count: usize },
    ApplyReach { whole: bool, count: usize },
}

/// Copy a `u32` slice into a fresh `Vec`.
pub fn copy_u32(xs: &[u32]) -> Vec<u32> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < xs.len() {
        out.push(xs[i]);
        i += 1;
    }
    out
}

/// Extend stack-ordered environment `env` with one new innermost binding `val`.
pub fn push_env1(env: &[u32], val: u32) -> Vec<u32> {
    let mut out = copy_u32(env);
    out.push(val);
    out
}

/// Extend stack-ordered environment `env` with `(first, second)` where `second`
/// is De Bruijn var `0` and `first` is De Bruijn var `1`.
pub fn push_env2(env: &[u32], first: u32, second: u32) -> Vec<u32> {
    let mut out = copy_u32(env);
    out.push(first);
    out.push(second);
    out
}

/// Copy an `Action` without invoking derived `Clone`.
pub fn copy_action(act: &Action) -> Action {
    match act {
        Action::Eval { idx, env } => Action::Eval {
            idx: *idx,
            env: copy_u32(env),
        },
        Action::ApplyNot => Action::ApplyNot,
        Action::ApplyAnd => Action::ApplyAnd,
        Action::ApplySome { whole, count } => Action::ApplySome {
            whole: *whole,
            count: *count,
        },
        Action::ApplyReach { whole, count } => Action::ApplyReach {
            whole: *whole,
            count: *count,
        },
    }
}

/// Keep the first `keep` actions of `work`.
pub fn take_actions(work: &[Action], keep: usize) -> Vec<Action> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < keep && i < work.len() {
        out.push(copy_action(&work[i]));
        i += 1;
    }
    out
}

/// Copy `vals[start..end]` into a fresh `Vec`.
pub fn slice_facts(vals: &[Fact], start: usize, end: usize) -> Vec<Fact> {
    let mut out = Vec::new();
    let mut i = start;
    while i < end && i < vals.len() {
        out.push(vals[i]);
        i += 1;
    }
    out
}

/// Push `Eval` tasks for `recs` in reverse order so `recs[0]` runs first.
pub fn push_some_tasks(
    mut work: Vec<Action>,
    body: usize,
    env: &[u32],
    recs: &[u32],
) -> Vec<Action> {
    let mut rem = recs.len();
    while rem > 0 {
        rem -= 1;
        work.push(Action::Eval {
            idx: body,
            env: push_env1(env, recs[rem]),
        });
    }
    work
}

/// Push `Eval` tasks for `(recs[row], recs[j])` in reverse `j` order.
pub fn push_reach_row(
    mut work: Vec<Action>,
    body: usize,
    env: &[u32],
    src_val: u32,
    recs: &[u32],
) -> Vec<Action> {
    let mut j = recs.len();
    while j > 0 {
        j -= 1;
        work.push(Action::Eval {
            idx: body,
            env: push_env2(env, src_val, recs[j]),
        });
    }
    work
}

/// Push `Eval` tasks for all `(recs[i], recs[j])` pairs in reverse order.
pub fn push_reach_between(
    mut work: Vec<Action>,
    body: usize,
    env: &[u32],
    recs: &[u32],
) -> Vec<Action> {
    let mut i = recs.len();
    while i > 0 {
        i -= 1;
        work = push_reach_row(work, body, env, recs[i], recs);
    }
    work
}

/// Push `Eval` tasks for `(recs[i], y)` in reverse order.
pub fn push_reach_to_y(
    mut work: Vec<Action>,
    body: usize,
    env: &[u32],
    recs: &[u32],
    y: u32,
) -> Vec<Action> {
    let mut i = recs.len();
    while i > 0 {
        i -= 1;
        work.push(Action::Eval {
            idx: body,
            env: push_env2(env, recs[i], y),
        });
    }
    work
}

/// Push `Eval` tasks for `(x, recs[j])` in reverse order.
pub fn push_reach_from_x(
    mut work: Vec<Action>,
    body: usize,
    env: &[u32],
    x: u32,
    recs: &[u32],
) -> Vec<Action> {
    let mut j = recs.len();
    while j > 0 {
        j -= 1;
        work.push(Action::Eval {
            idx: body,
            env: push_env2(env, x, recs[j]),
        });
    }
    work
}

/// One `Action::Eval` step of the rule evaluator.
pub fn eval_visit(
    view: &View,
    nodes: &[Node],
    idx: usize,
    cur: Vec<u32>,
    mut work: Vec<Action>,
    mut vals: Vec<Fact>,
) -> (Vec<Action>, Vec<Fact>) {
    if idx >= nodes.len() {
        vals.push(Fact::Unknown);
        return (work, vals);
    }
    let node = nodes[idx];
    match node {
        Node::Un { pred, var } => {
            let a = env_get(&cur, var);
            vals.push(un_val(&view.un, pred, a, view.default_un));
        }
        Node::Bin { rel, left, right } => {
            let a = env_get(&cur, left);
            let b = env_get(&cur, right);
            vals.push(bin_val(&view.bin, rel, a, b, view.default_bin));
        }
        Node::Same { left, right } => {
            let a = env_get(&cur, left);
            let b = env_get(&cur, right);
            vals.push(if a == b { Fact::Met } else { Fact::Unmet });
        }
        Node::Not { child } => {
            work.push(Action::ApplyNot);
            work.push(Action::Eval {
                idx: child,
                env: cur,
            });
        }
        Node::And { left, right } => {
            work.push(Action::ApplyAnd);
            work.push(Action::Eval {
                idx: right,
                env: copy_u32(&cur),
            });
            work.push(Action::Eval {
                idx: left,
                env: cur,
            });
        }
        Node::Some { dom, body } => {
            let (whole, recs): (bool, &[u32]) = if dom < view.domains.len() {
                (view.domains[dom].whole, &view.domains[dom].recs)
            } else {
                (false, &[])
            };
            work.push(Action::ApplySome {
                whole,
                count: recs.len(),
            });
            work = push_some_tasks(work, body, &cur, recs);
        }
        Node::Reach {
            dom,
            body,
            src,
            dst,
        } => {
            let x = env_get(&cur, src);
            let y = env_get(&cur, dst);
            let (whole, recs): (bool, &[u32]) = if dom < view.domains.len() {
                (view.domains[dom].whole, &view.domains[dom].recs)
            } else {
                (false, &[])
            };
            work.push(Action::ApplyReach {
                whole,
                count: recs.len(),
            });
            work = push_reach_between(work, body, &cur, recs);
            work = push_reach_to_y(work, body, &cur, recs, y);
            work = push_reach_from_x(work, body, &cur, x, recs);
            work.push(Action::Eval {
                idx: body,
                env: push_env2(&cur, x, y),
            });
        }
    }
    (work, vals)
}

/// One `Apply*` reduction step of the rule evaluator.
pub fn eval_apply(top: Action, mut vals: Vec<Fact>) -> Vec<Fact> {
    match top {
        Action::Eval { .. } => vals,
        Action::ApplyNot => {
            if !vals.is_empty() {
                let a = vals[vals.len() - 1];
                vals = slice_facts(&vals, 0, vals.len() - 1);
                vals.push(not_t(a));
            } else {
                vals.push(Fact::Unknown);
            }
            vals
        }
        Action::ApplyAnd => {
            if vals.len() >= 2 {
                let a = vals[vals.len() - 2];
                let b = vals[vals.len() - 1];
                vals = slice_facts(&vals, 0, vals.len() - 2);
                vals.push(and_t(a, b));
            } else {
                vals.push(Fact::Unknown);
            }
            vals
        }
        Action::ApplySome { whole, count } => {
            if vals.len() >= count {
                let start = vals.len() - count;
                let items = slice_facts(&vals, start, vals.len());
                let res = some_t(whole, &items);
                vals = slice_facts(&vals, 0, start);
                vals.push(res);
            } else {
                vals.push(Fact::Unknown);
            }
            vals
        }
        Action::ApplyReach { whole, count } => {
            let need = 1usize
                .saturating_add(count)
                .saturating_add(count)
                .saturating_add(sat_mul(count, count));
            if vals.len() >= need {
                let start = vals.len() - need;
                let direct = vals[start];
                let from_x = slice_facts(&vals, start + 1, start + 1 + count);
                let to_y = slice_facts(&vals, start + 1 + count, start + 1 + count + count);
                let between = slice_facts(&vals, start + 1 + count + count, vals.len());
                let res = reach(whole, count, direct, &from_x, &to_y, &between);
                vals = slice_facts(&vals, 0, start);
                vals.push(res);
            } else {
                vals.push(Fact::Unknown);
            }
            vals
        }
    }
}

/// Evaluate post-order formula `nodes[root]` over `view` in stack-ordered `env`.
#[expect(
    clippy::vec_init_then_push,
    reason = "Charon/Aeneas extracts Vec::new + push cleanly without slice::into_vec"
)]
pub fn eval(view: &View, nodes: &[Node], root: usize, env: &[u32]) -> Fact {
    if root >= nodes.len() {
        return Fact::Unknown;
    }
    let mut work: Vec<Action> = Vec::new();
    work.push(Action::Eval {
        idx: root,
        env: copy_u32(env),
    });
    let mut vals: Vec<Fact> = Vec::new();
    while !work.is_empty() {
        let top = copy_action(&work[work.len() - 1]);
        work = take_actions(&work, work.len() - 1);
        match top {
            Action::Eval { idx, env: cur } => {
                let (w1, v1) = eval_visit(view, nodes, idx, cur, work, vals);
                work = w1;
                vals = v1;
            }
            other => {
                vals = eval_apply(other, vals);
            }
        }
    }
    if vals.is_empty() {
        Fact::Unknown
    } else {
        vals[vals.len() - 1]
    }
}

/// Find the first record in domain `dom` where `nodes[body]` evaluates to `Unmet`
/// (`Calculus.Rule.witness`).
pub fn witness(view: &View, nodes: &[Node], dom: usize, body: usize, env: &[u32]) -> Option<u32> {
    if dom >= view.domains.len() {
        return None;
    }
    let recs = &view.domains[dom].recs;
    let mut i = 0;
    while i < recs.len() {
        let a = recs[i];
        let next = push_env1(env, a);
        if matches!(eval(view, nodes, body, &next), Fact::Unmet) {
            return Some(a);
        }
        i += 1;
    }
    None
}
