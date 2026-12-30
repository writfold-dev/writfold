//! The kinds as a multi-parent graph (#283, #1814): each kind file's `is_a`
//! list read into an `n × n` adjacency matrix so
//! [`writfold_core::vocab::graph::is_a_graph`],
//! [`writfold_core::vocab::graph::kinds_acyclic`], and
//! [`writfold_core::vocab::graph::one_lifecycle`] decide reachability,
//! acyclicity, and inherited lifecycle. Ancestors are ordered by
//! `(distance, qname)` (`parents_any_order`), independent of parent order.
//! Tested IO: the decisions are the kernel's.
use super::Vocabulary;
use super::names::Found;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use writfold_core::guard::Fact;
use writfold_core::vocab::Up;
use writfold_core::vocab::graph::{LifeCheck, is_a_graph, kind_has_cycle, one_lifecycle};

/// Cached `n × n` kind parent graph for [`writfold_core::vocab::graph`].
#[derive(Clone, Debug)]
pub struct KindGraph {
    pub n: usize,
    pub read: Vec<bool>,
    pub edges: Vec<bool>,
}

/// What [`Vocabulary::lifecycle_of`] found.
pub enum Taken<'a> {
    /// The lifecycle's name and the namespace of the kind that wrote it.
    Named(&'a str, &'a str),
    /// No kind of a whole ancestor graph names one.
    Nowhere,
    /// The ancestor graph is cut or conflicting, so no single lifecycle is told.
    Untold,
}

impl Vocabulary {
    /// One [`Up`] per kind file (first parent, kept for single-chain callers).
    pub fn up(&self) -> &[Up] {
        self.up.get_or_init(|| {
            let step = |f: &super::Parsed<super::Kind>| {
                let Ok(kind) = &f.value else {
                    return Up::Unread;
                };
                let Some(parent) = kind.is_a.first() else {
                    return Up::Root;
                };
                match self.kinds.find(&f.ns, &parent.value) {
                    Found::One(at) => Up::Parent(at),
                    _ => Up::Unread,
                }
            };
            self.kinds.files.iter().map(step).collect()
        })
    }

    /// The multi-parent `is_a` graph (`n`, `read`, `edges`) over `kinds.files`.
    pub(super) fn graph(&self) -> &KindGraph {
        self.graph.get_or_init(|| {
            let n = self.kinds.files.len();
            let mut read = vec![false; n];
            let mut edges = vec![false; n * n];
            for (i, f) in self.kinds.files.iter().enumerate() {
                let Ok(kind) = &f.value else {
                    continue;
                };
                let mut all_resolved = true;
                for parent in &kind.is_a {
                    match self.kinds.find(&f.ns, &parent.value) {
                        Found::One(at) => edges[i * n + at] = true,
                        _ => all_resolved = false,
                    }
                }
                read[i] = all_resolved;
            }
            KindGraph { n, read, edges }
        })
    }

    /// Three-valued `is_a` over the multi-parent kind graph via the proved
    /// kernel [`writfold_core::vocab::graph::is_a_graph`] (`is_is_reach`, #1814).
    pub fn is_a_graph(&self, listed: &[bool], at: usize) -> Fact {
        let g = self.graph();
        is_a_graph(g.n, &g.read, &g.edges, listed, at, self.kinds.whole())
    }

    /// Whether kind `at` or any reached ancestor is part of an `is_a` cycle.
    pub fn has_cycle_at(&self, at: usize) -> bool {
        let g = self.graph();
        let (chain, _) = self.chain(at);
        chain
            .into_iter()
            .any(|i| kind_has_cycle(g.n, &g.read, &g.edges, i))
    }

    /// Kind `at` and all kinds above it, ordered by `(distance, qname)`
    /// (`parents_any_order`), each once, and whether every reached ancestor
    /// read whole without a cycle.
    pub fn chain(&self, at: usize) -> (Vec<usize>, bool) {
        let g = self.graph();
        let mut dist: BTreeMap<usize, usize> = BTreeMap::new();
        let mut queue: VecDeque<usize> = VecDeque::new();
        if at < g.n {
            dist.insert(at, 0);
            queue.push_back(at);
        }
        while let Some(u) = queue.pop_front() {
            let d = dist.get(&u).copied().unwrap_or(0);
            for v in 0..g.n {
                if g.edges[u * g.n + v] && !dist.contains_key(&v) {
                    dist.insert(v, d + 1);
                    queue.push_back(v);
                }
            }
        }
        let mut out: Vec<usize> = dist.keys().copied().collect();
        out.sort_by(|a, b| {
            let da = dist.get(a).copied().unwrap_or(0);
            let db = dist.get(b).copied().unwrap_or(0);
            let qa = self.kinds.files.get(*a).map(super::Parsed::qname);
            let qb = self.kinds.files.get(*b).map(super::Parsed::qname);
            da.cmp(&db).then_with(|| qa.cmp(&qb))
        });
        let nothing = vec![false; g.n];
        let local_read = matches!(
            is_a_graph(g.n, &g.read, &g.edges, &nothing, at, true),
            Fact::Unmet
        );
        let acyclic = !out
            .iter()
            .any(|&i| kind_has_cycle(g.n, &g.read, &g.edges, i));
        (out, local_read && acyclic)
    }

    /// The lifecycle kind `at` takes across its ancestor graph, decided by
    /// the proved kernel [`writfold_core::vocab::graph::one_lifecycle`] (#1814).
    pub fn lifecycle_of(&self, at: usize) -> Taken<'_> {
        let (chain, whole) = self.chain(at);
        let mut entries: Vec<(&str, &str, String)> = Vec::new();
        for i in chain {
            let Some(file) = self.kinds.files.get(i) else {
                continue;
            };
            let Ok(kind) = &file.value else { continue };
            let Some(name) = kind.lifecycle.as_deref() else {
                continue;
            };
            let q = match self.lifecycles.find(&file.ns, name) {
                Found::One(idx) => self
                    .lifecycles
                    .files
                    .get(idx)
                    .map_or_else(|| name.to_owned(), super::Parsed::qname),
                _ => name.to_owned(),
            };
            entries.push((name, file.ns.as_str(), q));
        }
        let ids: Vec<&str> = entries
            .iter()
            .map(|(_, _, q)| q.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let lives: Vec<Option<u32>> = entries
            .iter()
            .map(|(_, _, q)| {
                ids.iter()
                    .position(|x| *x == q.as_str())
                    .and_then(|idx| u32::try_from(idx).ok())
            })
            .collect();
        match one_lifecycle(&lives) {
            LifeCheck::One(id) => {
                let target = ids.get(id as usize).copied().unwrap_or("").to_owned();
                entries
                    .into_iter()
                    .find(|(_, _, q)| *q == target)
                    .map_or(Taken::Untold, |(name, ns, _)| Taken::Named(name, ns))
            }
            LifeCheck::Conflict { .. } => Taken::Untold,
            LifeCheck::None => match whole {
                true => Taken::Nowhere,
                false => Taken::Untold,
            },
        }
    }
}
