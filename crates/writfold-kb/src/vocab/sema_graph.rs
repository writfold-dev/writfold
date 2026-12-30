//! Multi-parent kind graph, cycle, and lifecycle checks (#1814), backed by the
//! proved kernels in [`writfold_core::vocab::graph`].
use super::Kind;
use super::names::Found;
use super::sema::{Ent, Input, whence};
use super::wf_render::Cx;
use crate::defs::Sink;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use writfold_core::vocab::graph::{LifeCheck, kind_has_cycle, kinds_acyclic, one_lifecycle};
use writfold_sources::diag::Severity;

/// All ancestors of `e` in the `is_a` graph, ordered by `(distance, qname)`
/// with diamonds deduplicated (`parents_any_order`, #1814).
pub(super) fn ancestors<'i, 'a>(e: &Ent<'a, Kind>, input: &'i Input<'a>) -> Vec<&'i Ent<'a, Kind>> {
    let mut dist: BTreeMap<&str, usize> = BTreeMap::new();
    let mut ents: BTreeMap<&str, &'i Ent<'a, Kind>> = BTreeMap::new();
    let mut queue: VecDeque<(&Ent<'a, Kind>, usize)> = VecDeque::new();
    queue.push_back((e, 0));
    while let Some((cur, d)) = queue.pop_front() {
        for parent_ref in &cur.decl.is_a {
            let Some(p) = input.kind(cur.ns(), &parent_ref.value) else {
                continue;
            };
            if p.qname == e.qname || dist.contains_key(p.qname.as_str()) {
                continue;
            }
            dist.insert(p.qname.as_str(), d + 1);
            ents.insert(p.qname.as_str(), p);
            queue.push_back((p, d + 1));
        }
    }
    let mut out: Vec<(&'i Ent<'a, Kind>, usize)> = ents
        .into_iter()
        .filter_map(|(name, ent)| Some((ent, *dist.get(name)?)))
        .collect();
    out.sort_by(|(a, da), (b, db)| da.cmp(db).then_with(|| a.qname.cmp(&b.qname)));
    out.into_iter().map(|(ent, _)| ent).collect()
}

/// Build the `n × n` parent matrix over `input.kinds`.
pub(super) fn graph_matrix(input: &Input<'_>) -> (usize, Vec<bool>, Vec<bool>) {
    let n = input.kinds.len();
    let read = vec![true; n];
    let mut edges = vec![false; n * n];
    for (i, e) in input.kinds.iter().enumerate() {
        for p in &e.decl.is_a {
            if let Some(target) = input.kind(e.ns(), &p.value)
                && let Some(j) = input.kinds.iter().position(|k| k.qname == target.qname)
            {
                edges[i * n + j] = true;
            }
        }
    }
    (n, read, edges)
}

/// Shortest cycle starting and ending at `e`, choosing parents in sorted
/// qname order so the reported path does not depend on parent order.
fn shortest_cycle(e: &Ent<'_, Kind>, input: &Input<'_>) -> Option<(Vec<String>, usize)> {
    let mut first_parents: Vec<(usize, &Ent<'_, Kind>)> = e
        .decl
        .is_a
        .iter()
        .enumerate()
        .filter_map(|(idx, p)| Some((idx, input.kind(e.ns(), &p.value)?)))
        .collect();
    first_parents.sort_by(|(_, a), (_, b)| a.qname.cmp(&b.qname));
    let mut queue: VecDeque<(&Ent<'_, Kind>, Vec<String>, usize)> = VecDeque::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for (span_idx, p) in first_parents {
        if p.qname == e.qname {
            return Some((vec![e.qname.clone()], span_idx));
        }
        if seen.insert(p.qname.as_str()) {
            queue.push_back((p, vec![e.qname.clone(), p.qname.clone()], span_idx));
        }
    }
    while let Some((cur, path, span_idx)) = queue.pop_front() {
        let mut nexts: Vec<&Ent<'_, Kind>> = cur
            .decl
            .is_a
            .iter()
            .filter_map(|p| input.kind(cur.ns(), &p.value))
            .collect();
        nexts.sort_by(|a, b| a.qname.cmp(&b.qname));
        for p in nexts {
            if p.qname == e.qname {
                return Some((path, span_idx));
            }
            if seen.insert(p.qname.as_str()) {
                let mut next_path = path.clone();
                next_path.push(p.qname.clone());
                queue.push_back((p, next_path, span_idx));
            }
        }
    }
    None
}

/// Report a cycle in the `is_a` graph via the proved kernel `kinds_acyclic`
/// (#1814): reported once, in the file of the loop's lexicographically first
/// kind, naming the whole loop.
pub(super) fn check_cycle(s: &mut Sink<'_>, e: &Ent<'_, Kind>, input: &Input<'_>) {
    let (n, read, edges) = graph_matrix(input);
    if kinds_acyclic(n, &read, &edges) {
        return;
    }
    let Some(idx) = input.kinds.iter().position(|k| k.qname == e.qname) else {
        return;
    };
    if !kind_has_cycle(n, &read, &edges, idx) {
        return;
    }
    let Some((path, span_idx)) = shortest_cycle(e, input) else {
        return;
    };
    if path.iter().any(|name| *name < e.qname) {
        return;
    }
    let mut shown = path.join(" -> ");
    shown.push_str(" -> ");
    shown.push_str(&e.qname);
    let span = e.decl.is_a.get(span_idx).map(|p| p.span);
    let why = format!("`is_a` makes a loop: {shown}");
    let d = s.push(Severity::Error, "ref.cycle", span, why);
    d.label = "closes a loop".into();
    d.help = Some("remove the `is_a` line of one kind in the loop".into());
}

/// Check lifecycle agreement across `e` and all its ancestors via the proved
/// kernel `one_lifecycle` (#1814).
pub(super) fn check_lifecycle(s: &mut Sink<'_>, e: &Ent<'_, Kind>, cx: &Cx<'_, '_, '_>) {
    let all_lives = cx.input.names.lifecycle_choices();
    let qualified = |ns: &str, name: &str| match cx.input.names.lifecycle(ns, name) {
        Found::One(i) => all_lives.get(i).map(|q| (*q).to_owned()),
        _ => None,
    };
    let above = ancestors(e, cx.input);
    let mut named: Vec<(&Ent<'_, Kind>, String)> = Vec::new();
    for ent in std::iter::once(e).chain(above.iter().copied()) {
        if let Some(l) = &ent.decl.lifecycle
            && let Some(q) = qualified(ent.ns(), l)
        {
            named.push((ent, q));
        }
    }
    let ids: Vec<&str> = named
        .iter()
        .map(|(_, q)| q.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let lives: Vec<Option<u32>> = named
        .iter()
        .map(|(_, q)| {
            ids.iter()
                .position(|x| *x == q.as_str())
                .and_then(|i| u32::try_from(i).ok())
        })
        .collect();
    let LifeCheck::Conflict { first, second } = one_lifecycle(&lives) else {
        return;
    };
    if report_own_lifecycle_conflict(s, e, &above, &qualified) {
        return;
    }
    report_parent_lifecycle_conflict(s, e, &named, &ids, (first, second));
}

fn report_own_lifecycle_conflict(
    s: &mut Sink<'_>,
    e: &Ent<'_, Kind>,
    above: &[&Ent<'_, Kind>],
    qualified: &impl Fn(&str, &str) -> Option<String>,
) -> bool {
    let (Some(mine), Some(at)) = (&e.decl.lifecycle, e.decl.lifecycle_at) else {
        return false;
    };
    let Some(mine_q) = qualified(e.ns(), mine) else {
        return false;
    };
    for parent in above {
        let Some(theirs) = &parent.decl.lifecycle else {
            continue;
        };
        let Some(theirs_q) = qualified(parent.ns(), theirs) else {
            continue;
        };
        if theirs_q == mine_q {
            continue;
        }
        let why = format!(
            "kind {:?} names lifecycle {mine_q:?}, and kind {:?} above it names {theirs_q:?}",
            e.qname, parent.qname
        );
        let d = s.push(Severity::Error, "value.conflict", Some(at), why);
        d.label = "a subkind takes its parent's lifecycle".into();
        d.help = Some(format!(
            "remove `lifecycle`, or write lifecycle = \"{theirs}\""
        ));
        return true;
    }
    false
}

fn report_parent_lifecycle_conflict(
    s: &mut Sink<'_>,
    e: &Ent<'_, Kind>,
    named: &[(&Ent<'_, Kind>, String)],
    ids: &[&str],
    (first, second): (u32, u32),
) {
    let (l1, l2) = (
        ids.get(first as usize).copied().unwrap_or(""),
        ids.get(second as usize).copied().unwrap_or(""),
    );
    let p1 = named
        .iter()
        .find(|(ent, q)| ent.qname != e.qname && q == l1);
    let p2 = named
        .iter()
        .find(|(ent, q)| ent.qname != e.qname && q == l2);
    if let (Some((a, _)), Some((b, _))) = (p1, p2) {
        let span = e.decl.is_a.first().map(|p| p.span);
        let why = format!(
            "kind {:?} inherits conflicting lifecycles: kind {:?} names {l1:?} and kind {:?} names {l2:?}",
            e.qname, a.qname, b.qname
        );
        let d = s.push(Severity::Error, "value.conflict", span, why);
        d.label = "conflicting lifecycles among parents".into();
        d.help = Some("use one lifecycle across all ancestors".into());
        if let Some(sp) = a.decl.lifecycle_at {
            d.notes.push(format!(
                "kind {:?} names {l1:?} at {}",
                a.qname,
                whence(a, sp)
            ));
        }
        if let Some(sp) = b.decl.lifecycle_at {
            d.notes.push(format!(
                "kind {:?} names {l2:?} at {}",
                b.qname,
                whence(b, sp)
            ));
        }
    }
}

/// Whether `input` has any graph-level or built-in-extension fault beyond the
/// single-parent `ontology::check` faults.
pub(super) fn has_extra_fault(input: &Input<'_>) -> bool {
    let (n, read, edges) = graph_matrix(input);
    if !kinds_acyclic(n, &read, &edges) || super::sema_builtin::has_builtin_fault(input) {
        return true;
    }
    for e in &input.kinds {
        let above = ancestors(e, input);
        if (e.decl.is_a.len() > 1 || above.iter().any(|p| p.decl.is_a.len() > 1))
            && (has_lifecycle_conflict(e, &above, input)
                || super::sema_meet::has_meet_conflict(e, &above, input))
        {
            return true;
        }
    }
    false
}

fn has_lifecycle_conflict(e: &Ent<'_, Kind>, above: &[&Ent<'_, Kind>], input: &Input<'_>) -> bool {
    let all_lives = input.names.lifecycle_choices();
    let mut named: Vec<String> = Vec::new();
    for ent in std::iter::once(e).chain(above.iter().copied()) {
        if let Some(l) = &ent.decl.lifecycle
            && let Found::One(i) = input.names.lifecycle(ent.ns(), l)
            && let Some(q) = all_lives.get(i)
        {
            named.push((*q).to_owned());
        }
    }
    let ids: Vec<&str> = named
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let lives: Vec<Option<u32>> = named
        .iter()
        .map(|q| {
            ids.iter()
                .position(|x| *x == q.as_str())
                .and_then(|i| u32::try_from(i).ok())
        })
        .collect();
    matches!(one_lifecycle(&lives), LifeCheck::Conflict { .. })
}
