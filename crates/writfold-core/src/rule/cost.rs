//! Static upper bound on evaluation work for a rule AST (`Calculus.Rule.cost`, #1758).

use alloc::vec::Vec;

use super::{Node, sat_mul};

/// Read `xs[idx]`, returning `fallback` when out of bounds.
pub fn at_or(xs: &[usize], idx: usize, fallback: usize) -> usize {
    if idx < xs.len() { xs[idx] } else { fallback }
}

/// Static upper bound on evaluation work for one post-order `node`.
pub fn cost_node(dom_sizes: &[usize], costs: &[usize], node: Node) -> usize {
    match node {
        Node::Un { .. } | Node::Bin { .. } | Node::Same { .. } => 1,
        Node::Not { child } => 2usize.saturating_add(at_or(costs, child, 1)),
        Node::And { left, right } => 2usize
            .saturating_add(at_or(costs, left, 1))
            .saturating_add(at_or(costs, right, 1)),
        Node::Some { dom, body } => {
            let n = at_or(dom_sizes, dom, 0);
            let cb = at_or(costs, body, 1);
            2usize.saturating_add(sat_mul(n, cb))
        }
        Node::Reach { dom, body, .. } => {
            let n = at_or(dom_sizes, dom, 0);
            let cb = at_or(costs, body, 1);
            let edges = 1usize
                .saturating_add(n)
                .saturating_add(n)
                .saturating_add(sat_mul(n, n));
            2usize.saturating_add(sat_mul(edges, cb))
        }
    }
}

/// Static upper bound on evaluation work for `nodes[root]` (`Calculus.Rule.cost`).
pub fn cost(dom_sizes: &[usize], nodes: &[Node], root: usize) -> usize {
    if root >= nodes.len() {
        return 1;
    }
    let mut costs: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < nodes.len() {
        let c = cost_node(dom_sizes, &costs, nodes[i]);
        costs.push(c);
        i += 1;
    }
    costs[root]
}
