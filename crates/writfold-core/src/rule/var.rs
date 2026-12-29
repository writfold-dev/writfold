//! Free-variable check for rule ASTs (`Calculus.Rule.F.usesVar`, #1758).

use alloc::vec::Vec;

use super::Node;

/// One task on the variable-occurrence scanner stack.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VarTask {
    pub idx: usize,
    pub var: usize,
}

/// Keep the first `keep` items of `tasks`.
pub fn take_var_tasks(tasks: &[VarTask], keep: usize) -> Vec<VarTask> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < keep && i < tasks.len() {
        out.push(tasks[i]);
        i += 1;
    }
    out
}

/// Whether De Bruijn variable `target` occurs free in `nodes[root]`
/// (`Calculus.Rule.F.usesVar`).
#[expect(
    clippy::vec_init_then_push,
    reason = "Charon/Aeneas extracts Vec::new + push cleanly without slice::into_vec"
)]
pub fn uses_var(nodes: &[Node], root: usize, target: usize) -> bool {
    if root >= nodes.len() {
        return false;
    }
    let mut stack = Vec::new();
    stack.push(VarTask {
        idx: root,
        var: target,
    });
    while !stack.is_empty() {
        let top = stack[stack.len() - 1];
        stack = take_var_tasks(&stack, stack.len() - 1);
        if top.idx < nodes.len() {
            let node = nodes[top.idx];
            match node {
                Node::Un { var, .. } => {
                    if var == top.var {
                        return true;
                    }
                }
                Node::Bin { left, right, .. } | Node::Same { left, right } => {
                    if left == top.var || right == top.var {
                        return true;
                    }
                }
                Node::Not { child } => {
                    stack.push(VarTask {
                        idx: child,
                        var: top.var,
                    });
                }
                Node::And { left, right } => {
                    stack.push(VarTask {
                        idx: right,
                        var: top.var,
                    });
                    stack.push(VarTask {
                        idx: left,
                        var: top.var,
                    });
                }
                Node::Some { body, .. } => {
                    stack.push(VarTask {
                        idx: body,
                        var: top.var.saturating_add(1),
                    });
                }
                Node::Reach { body, src, dst, .. } => {
                    if src == top.var || dst == top.var {
                        return true;
                    }
                    stack.push(VarTask {
                        idx: body,
                        var: top.var.saturating_add(2),
                    });
                }
            }
        }
    }
    false
}
