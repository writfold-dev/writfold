//! Relation acyclicity checks and write-site cycle refusal (#1755, #1815).
//!
//! All decisions come from the proved kernels in `writfold_core::rule::acyclic`:
//! `cell_fact`, `self_reach`, `acyclic`, and `acyclic_write_admits`.
use super::live::Closes;
use super::places::{Owner, Place, owner};
use super::places_rel::Table;
use super::snapshot::Snapshot;
use super::{Decl, Relation, Vocabulary};
use crate::session::Session;
use std::collections::{BTreeMap, VecDeque};
use writfold_core::guard::Fact;
use writfold_core::rule::acyclic::{acyclic, acyclic_write_admits, cell_fact, self_reach};
use writfold_core::vocab::Fit;

/// Result of judging one `acyclic` relation on a KB snapshot.
pub struct AcyclicVerdict {
    pub relation: String,
    pub fit: Fit,
    pub cycle: Vec<String>,
    pub why: String,
    pub at: Decl,
}

/// Build the `n × n` `Fact` adjacency matrix for relation `ty` over `snap`.
fn build_matrix(snap: &Snapshot, ty: &str, closes: &Closes) -> (Vec<String>, Vec<Fact>, bool) {
    let nodes = snap.all_nodes().to_vec();
    let n = nodes.len();
    let mut idx = BTreeMap::new();
    for (i, id) in nodes.iter().enumerate() {
        idx.insert(id.as_str(), i);
    }
    let whole = snap.links_whole() && closes.told();
    let mut matrix = vec![if whole { Fact::Unmet } else { Fact::Unknown }; n * n];
    for (u_id, i) in &idx {
        let facts = snap.facts(u_id, ty, None, closes);
        for (v_id, _) in &facts.ends {
            if let Some(&j) = idx.get(v_id.as_str()) {
                matrix[i * n + j] = Fact::Met;
            }
        }
        // Any unread canonical relationship file matching `u_id` clouds the affected cell(s).
        for (v_id, j) in &idx {
            if matrix[i * n + j] == Fact::Unmet && snap.has_unread_link(true, ty, u_id, Some(v_id))
            {
                matrix[i * n + j] = Fact::Unknown;
            }
        }
    }
    (nodes, matrix, whole)
}

/// Find a shortest certain cycle starting and ending at `start` for witness output.
fn find_cycle(nodes: &[String], n: usize, matrix: &[Fact], start: usize) -> Vec<String> {
    let mut prev: Vec<Option<usize>> = vec![None; n];
    let mut queue = VecDeque::new();
    for (j, slot) in prev.iter_mut().enumerate().take(n) {
        if cell_fact(n, matrix, start, j) == Fact::Met {
            if j == start {
                return vec![nodes[start].clone(), nodes[start].clone()];
            }
            *slot = Some(start);
            queue.push_back(j);
        }
    }
    while let Some(u) = queue.pop_front() {
        for v in 0..n {
            if cell_fact(n, matrix, u, v) != Fact::Met {
                continue;
            }
            if v == start {
                let mut path = vec![nodes[start].clone()];
                let mut cur = u;
                let mut rev = Vec::new();
                while cur != start {
                    rev.push(nodes[cur].clone());
                    let Some(p) = prev[cur] else { break };
                    cur = p;
                }
                rev.reverse();
                path.extend(rev);
                path.push(nodes[start].clone());
                return path;
            }
            if prev[v].is_none() {
                prev[v] = Some(u);
                queue.push_back(v);
            }
        }
    }
    vec![nodes[start].clone()]
}

/// Judge every `acyclic` relation declared in `v` against `snap`.
pub fn check_all(v: &Vocabulary, snap: &Snapshot) -> Vec<AcyclicVerdict> {
    let mut out = Vec::new();
    for file in &v.relations.files {
        let Ok(rel) = &file.value else { continue };
        if rel.acyclic.is_none() {
            continue;
        }
        let ty = file.qname();
        let closes = Closes::of(&Table::of(v, &file.ns, rel.lifecycle.as_deref()));
        let (nodes, matrix, whole) = build_matrix(snap, &ty, &closes);
        let n = nodes.len();
        let verdict = acyclic(whole, n, &matrix);
        let (fit, cycle, why) = match verdict {
            Fact::Met => (Fit::Fits, Vec::new(), format!("{ty} is acyclic")),
            Fact::Unmet => {
                let start = (0..n)
                    .find(|&x| self_reach(whole, n, &matrix, x) == Fact::Met)
                    .unwrap_or(0);
                let path = find_cycle(&nodes, n, &matrix, start);
                let why = format!("{ty} is acyclic, and has cycle {}", path.join(" -> "));
                (Fit::Misfit, path, why)
            }
            Fact::Unknown => (
                Fit::Untyped,
                Vec::new(),
                format!("whether {ty} is acyclic cannot be told: a record file did not read"),
            ),
        };
        out.push(AcyclicVerdict {
            relation: ty,
            fit,
            cycle,
            why,
            at: rel.at.clone(),
        });
    }
    out
}

/// Convert an `AcyclicVerdict` into a vocabulary `Place` when it fails or is unknown.
pub fn place_of(v: &AcyclicVerdict) -> Place {
    Place {
        name: "acyclic",
        word: v.relation.clone(),
        fit: v.fit,
        why: v.why.clone(),
        at: v.at.clone(),
    }
}

/// Why writing a live link `from -> to` of relation `ty` breaks `acyclic`, or `None`.
/// Refuses ONLY on a certain cycle witness (`Fact::Met`) or `from == to`; never on doubt.
pub fn refusal(
    session: &Session<'_>,
    ty: &str,
    (from, to): (&str, &str),
    status: &str,
) -> Option<String> {
    let v = session.vocabulary()?;
    let Owner::Read(hit) = owner(&v.relations, "", ty) else {
        return None;
    };
    hit.acyclic?;
    let closes = Closes::of(&Table::of(v, hit.ns, hit.lifecycle.as_deref()));
    if closes.live(status) != Fact::Met {
        return None;
    }
    if from == to && !acyclic_write_admits(true, Fact::Unmet) {
        return Some(format!(
            "{ty} is acyclic; linking {from} to itself makes a cycle ({})",
            super::admit::shown(&hit.at)
        ));
    }
    let snap = session.snapshot();
    let (nodes, matrix, whole) = build_matrix(snap, ty, &closes);
    let n = nodes.len();
    let from_i = nodes.iter().position(|id| id == from);
    let to_i = nodes.iter().position(|id| id == to);
    let reaches = match (from_i, to_i) {
        (Some(fi), Some(ti)) => {
            let direct = cell_fact(n, &matrix, ti, fi);
            let from_row: Vec<Fact> = (0..n).map(|j| cell_fact(n, &matrix, ti, j)).collect();
            let to_col: Vec<Fact> = (0..n).map(|i| cell_fact(n, &matrix, i, fi)).collect();
            writfold_core::rule::reach::reach(whole, n, direct, &from_row, &to_col, &matrix)
        }
        _ => Fact::Unmet,
    };
    if !acyclic_write_admits(false, reaches) {
        return Some(format!(
            "{ty} is acyclic; {to} already reaches {from}, so linking {from} -> {to} makes a cycle ({})",
            super::admit::shown(&hit.at)
        ));
    }
    None
}

/// Whether `rel` declares `acyclic`.
pub fn is_acyclic(rel: &Relation) -> bool {
    rel.acyclic.is_some()
}
