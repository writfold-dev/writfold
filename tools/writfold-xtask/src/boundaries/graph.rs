//! The largest dependency cycle of a module graph.
use std::collections::{BTreeMap, BTreeSet};

type Edges<'a> = BTreeMap<&'a str, BTreeSet<&'a str>>;

/// The modules of the largest strongly connected component with more than
/// one member.
pub fn largest_cycle<'a>(edges: &Edges<'a>) -> Vec<&'a str> {
    let reach: BTreeMap<&str, BTreeSet<&str>> = edges
        .keys()
        .map(|&start| (start, reachable(edges, start)))
        .collect();
    let mut best: Vec<&str> = Vec::new();
    for (&module, ahead) in &reach {
        let cycle: Vec<&str> = ahead
            .iter()
            .copied()
            .filter(|other| reach.get(other).is_some_and(|back| back.contains(module)))
            .collect();
        if cycle.len() > 1 && cycle.len() > best.len() {
            best = cycle;
        }
    }
    best
}

fn reachable<'a>(edges: &Edges<'a>, start: &'a str) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::new();
    let mut next = vec![start];
    while let Some(module) = next.pop() {
        for &target in edges.get(module).into_iter().flatten() {
            if seen.insert(target) {
                next.push(target);
            }
        }
    }
    seen
}
