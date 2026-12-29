//! Formula planning (conjunct hoisting, `Calculus.Rule.F.plan`, #1758).

use super::Node;
use super::var::uses_var;
use alloc::vec::Vec;

/// Copy a `Node` slice into a fresh `Vec`.
pub fn copy_nodes(xs: &[Node]) -> Vec<Node> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < xs.len() {
        out.push(xs[i]);
        i += 1;
    }
    out
}

/// Shift index `x` down by 1 when `x > cut`.
pub fn shift_idx(x: usize, cut: usize) -> usize {
    if x > cut { x - 1 } else { x }
}

/// One step of the iterative formula rewriter (`shift_down` and `plan`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RewriteTask {
    Visit { idx: usize, cut: usize },
    EmitNot,
    EmitAnd,
    EmitSome { dom: usize, hoist: bool },
    EmitReach { dom: usize, src: usize, dst: usize },
}

/// Keep the first `keep` items of `tasks`.
pub fn take_rewrite_tasks(tasks: &[RewriteTask], keep: usize) -> Vec<RewriteTask> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < keep && i < tasks.len() {
        out.push(tasks[i]);
        i += 1;
    }
    out
}

/// Keep the first `keep` items of `xs`.
pub fn take_usize(xs: &[usize], keep: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < keep && i < xs.len() {
        out.push(xs[i]);
        i += 1;
    }
    out
}

/// One `RewriteTask::Visit` step of `shift_down_into`.
pub fn shift_visit(
    nodes: &[Node],
    idx: usize,
    c: usize,
    mut out: Vec<Node>,
    mut work: Vec<RewriteTask>,
    mut refs: Vec<usize>,
) -> (Vec<Node>, Vec<RewriteTask>, Vec<usize>) {
    if idx >= nodes.len() {
        let pos = out.len();
        out.push(Node::Same { left: 0, right: 0 });
        refs.push(pos);
        return (out, work, refs);
    }
    let node = nodes[idx];
    match node {
        Node::Un { pred, var } => {
            let pos = out.len();
            out.push(Node::Un {
                pred,
                var: shift_idx(var, c),
            });
            refs.push(pos);
        }
        Node::Bin { rel, left, right } => {
            let pos = out.len();
            out.push(Node::Bin {
                rel,
                left: shift_idx(left, c),
                right: shift_idx(right, c),
            });
            refs.push(pos);
        }
        Node::Same { left, right } => {
            let pos = out.len();
            out.push(Node::Same {
                left: shift_idx(left, c),
                right: shift_idx(right, c),
            });
            refs.push(pos);
        }
        Node::Not { child } => {
            work.push(RewriteTask::EmitNot);
            work.push(RewriteTask::Visit { idx: child, cut: c });
        }
        Node::And { left, right } => {
            work.push(RewriteTask::EmitAnd);
            work.push(RewriteTask::Visit { idx: right, cut: c });
            work.push(RewriteTask::Visit { idx: left, cut: c });
        }
        Node::Some { dom, body } => {
            work.push(RewriteTask::EmitSome { dom, hoist: false });
            work.push(RewriteTask::Visit {
                idx: body,
                cut: c.saturating_add(1),
            });
        }
        Node::Reach {
            dom,
            body,
            src,
            dst,
        } => {
            work.push(RewriteTask::EmitReach {
                dom,
                src: shift_idx(src, c),
                dst: shift_idx(dst, c),
            });
            work.push(RewriteTask::Visit {
                idx: body,
                cut: c.saturating_add(2),
            });
        }
    }
    (out, work, refs)
}

/// Shift free De Bruijn variables strictly above `cut` down by 1 in `nodes[root]`
/// (`Calculus.Rule.F.shiftDown`), appending emitted nodes to `out`.
#[expect(
    clippy::vec_init_then_push,
    reason = "Charon/Aeneas extracts Vec::new + push cleanly without slice::into_vec"
)]
pub fn shift_down_into(
    nodes: &[Node],
    root: usize,
    cut: usize,
    mut out: Vec<Node>,
) -> (Vec<Node>, usize) {
    if root >= nodes.len() {
        let pos = out.len();
        out.push(Node::Same { left: 0, right: 0 });
        return (out, pos);
    }
    let mut work = Vec::new();
    work.push(RewriteTask::Visit { idx: root, cut });
    let mut refs: Vec<usize> = Vec::new();
    while !work.is_empty() {
        let top = work[work.len() - 1];
        work = take_rewrite_tasks(&work, work.len() - 1);
        match top {
            RewriteTask::Visit { idx, cut: c } => {
                let (o1, w1, r1) = shift_visit(nodes, idx, c, out, work, refs);
                out = o1;
                work = w1;
                refs = r1;
            }
            RewriteTask::EmitNot => {
                let child = if refs.is_empty() {
                    0
                } else {
                    refs[refs.len() - 1]
                };
                refs = take_usize(&refs, refs.len().saturating_sub(1));
                let pos = out.len();
                out.push(Node::Not { child });
                refs.push(pos);
            }
            RewriteTask::EmitAnd => {
                let (left, right) = if refs.len() >= 2 {
                    (refs[refs.len() - 2], refs[refs.len() - 1])
                } else {
                    (0, 0)
                };
                refs = take_usize(&refs, refs.len().saturating_sub(2));
                let pos = out.len();
                out.push(Node::And { left, right });
                refs.push(pos);
            }
            RewriteTask::EmitSome { dom, .. } => {
                let body = if refs.is_empty() {
                    0
                } else {
                    refs[refs.len() - 1]
                };
                refs = take_usize(&refs, refs.len().saturating_sub(1));
                let pos = out.len();
                out.push(Node::Some { dom, body });
                refs.push(pos);
            }
            RewriteTask::EmitReach { dom, src, dst } => {
                let body = if refs.is_empty() {
                    0
                } else {
                    refs[refs.len() - 1]
                };
                refs = take_usize(&refs, refs.len().saturating_sub(1));
                let pos = out.len();
                out.push(Node::Reach {
                    dom,
                    body,
                    src,
                    dst,
                });
                refs.push(pos);
            }
        }
    }
    let res = if refs.is_empty() {
        0
    } else {
        refs[refs.len() - 1]
    };
    (out, res)
}

/// One `RewriteTask::Visit` step of `plan`.
pub fn plan_visit(
    nodes: &[Node],
    idx: usize,
    mut out: Vec<Node>,
    mut work: Vec<RewriteTask>,
    mut refs: Vec<usize>,
) -> (Vec<Node>, Vec<RewriteTask>, Vec<usize>) {
    if idx >= nodes.len() {
        let pos = out.len();
        out.push(Node::Same { left: 0, right: 0 });
        refs.push(pos);
        return (out, work, refs);
    }
    let node = nodes[idx];
    match node {
        Node::Un { pred, var } => {
            let pos = out.len();
            out.push(Node::Un { pred, var });
            refs.push(pos);
        }
        Node::Bin { rel, left, right } => {
            let pos = out.len();
            out.push(Node::Bin { rel, left, right });
            refs.push(pos);
        }
        Node::Same { left, right } => {
            let pos = out.len();
            out.push(Node::Same { left, right });
            refs.push(pos);
        }
        Node::Not { child } => {
            work.push(RewriteTask::EmitNot);
            work.push(RewriteTask::Visit { idx: child, cut: 0 });
        }
        Node::And { left, right } => {
            work.push(RewriteTask::EmitAnd);
            work.push(RewriteTask::Visit { idx: right, cut: 0 });
            work.push(RewriteTask::Visit { idx: left, cut: 0 });
        }
        Node::Some { dom, body } => {
            work.push(RewriteTask::EmitSome { dom, hoist: true });
            work.push(RewriteTask::Visit { idx: body, cut: 0 });
        }
        Node::Reach {
            dom,
            body,
            src,
            dst,
        } => {
            work.push(RewriteTask::EmitReach { dom, src, dst });
            work.push(RewriteTask::Visit { idx: body, cut: 0 });
        }
    }
    (out, work, refs)
}

/// Emit `Some { dom, body }`, hoisting an invariant left conjunct when possible.
pub fn emit_some_hoist(dom: usize, body: usize, mut out: Vec<Node>) -> (Vec<Node>, usize) {
    let hoisted = if body < out.len() {
        let body_node = out[body];
        match body_node {
            Node::And { left, right } => {
                if !uses_var(&out, left, 0) {
                    let snap = copy_nodes(&out);
                    let (out1, shifted) = shift_down_into(&snap, left, 0, out);
                    out = out1;
                    let some_pos = out.len();
                    out.push(Node::Some { dom, body: right });
                    let and_pos = out.len();
                    out.push(Node::And {
                        left: shifted,
                        right: some_pos,
                    });
                    Some(and_pos)
                } else {
                    None
                }
            }
            _ => None,
        }
    } else {
        None
    };
    match hoisted {
        Some(pos) => (out, pos),
        None => {
            let pos = out.len();
            out.push(Node::Some { dom, body });
            (out, pos)
        }
    }
}

/// Plan a post-order formula by hoisting outer conjuncts out of `Some`
/// (`Calculus.Rule.F.plan`).
#[expect(
    clippy::vec_init_then_push,
    reason = "Charon/Aeneas extracts Vec::new + push cleanly without slice::into_vec"
)]
pub fn plan(nodes: &[Node], root: usize) -> (Vec<Node>, usize) {
    let mut out = Vec::new();
    if root >= nodes.len() {
        out.push(Node::Same { left: 0, right: 0 });
        return (out, 0);
    }
    let mut work = Vec::new();
    work.push(RewriteTask::Visit { idx: root, cut: 0 });
    let mut refs: Vec<usize> = Vec::new();
    while !work.is_empty() {
        let top = work[work.len() - 1];
        work = take_rewrite_tasks(&work, work.len() - 1);
        match top {
            RewriteTask::Visit { idx, .. } => {
                let (o1, w1, r1) = plan_visit(nodes, idx, out, work, refs);
                out = o1;
                work = w1;
                refs = r1;
            }
            RewriteTask::EmitNot => {
                let child = if refs.is_empty() {
                    0
                } else {
                    refs[refs.len() - 1]
                };
                refs = take_usize(&refs, refs.len().saturating_sub(1));
                let pos = out.len();
                out.push(Node::Not { child });
                refs.push(pos);
            }
            RewriteTask::EmitAnd => {
                let (left, right) = if refs.len() >= 2 {
                    (refs[refs.len() - 2], refs[refs.len() - 1])
                } else {
                    (0, 0)
                };
                refs = take_usize(&refs, refs.len().saturating_sub(2));
                let pos = out.len();
                out.push(Node::And { left, right });
                refs.push(pos);
            }
            RewriteTask::EmitSome { dom, .. } => {
                let body = if refs.is_empty() {
                    0
                } else {
                    refs[refs.len() - 1]
                };
                refs = take_usize(&refs, refs.len().saturating_sub(1));
                let (o1, pos) = emit_some_hoist(dom, body, out);
                out = o1;
                refs.push(pos);
            }
            RewriteTask::EmitReach { dom, src, dst } => {
                let body = if refs.is_empty() {
                    0
                } else {
                    refs[refs.len() - 1]
                };
                refs = take_usize(&refs, refs.len().saturating_sub(1));
                let pos = out.len();
                out.push(Node::Reach {
                    dom,
                    body,
                    src,
                    dst,
                });
                refs.push(pos);
            }
        }
    }
    let res = if refs.is_empty() {
        0
    } else {
        refs[refs.len() - 1]
    };
    (out, res)
}
