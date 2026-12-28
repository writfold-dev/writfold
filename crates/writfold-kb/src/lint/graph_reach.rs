//! Reachability over the definition graph: from the starting points, the
//! chain of names that leads to each definition reached, in the form
//! [`writfold_core::walk::chain`] accepts.
use super::graph::Graph;
use std::collections::VecDeque;

/// A definition reached: the starting point and the nodes after it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reached {
    pub start: usize,
    pub path: Vec<usize>,
}

/// The shortest chain from any of `starts` to each node of `0..n` over
/// `edges`; `None` for a node no chain leads to.
pub fn reach(n: usize, edges: &[(usize, usize)], starts: &[usize]) -> Vec<Option<Reached>> {
    let mut next: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in edges {
        if let Some(out) = next.get_mut(a) {
            out.push(b);
        }
    }
    let mut found: Vec<Option<Reached>> = vec![None; n];
    let mut queue = VecDeque::new();
    for &s in starts.iter().filter(|s| **s < n) {
        if found[s].is_none() {
            found[s] = Some(Reached {
                start: s,
                path: Vec::new(),
            });
            queue.push_back(s);
        }
    }
    while let Some(at) = queue.pop_front() {
        let Some(here) = found[at].clone() else {
            continue;
        };
        for &to in &next[at] {
            if to < n && found[to].is_none() {
                let mut path = here.path.clone();
                path.push(to);
                found[to] = Some(Reached {
                    start: here.start,
                    path,
                });
                queue.push_back(to);
            }
        }
    }
    found
}

impl Graph {
    /// What the starting points reach, a chain per definition.
    pub fn reached(&self) -> Vec<Option<Reached>> {
        reach(self.nodes.len(), &self.pairs(), &self.starts())
    }

    /// What `starts` reach, for a caller that adds its own (`called_by`).
    pub fn reached_from(&self, starts: &[usize]) -> Vec<Option<Reached>> {
        reach(self.nodes.len(), &self.pairs(), starts)
    }
}
