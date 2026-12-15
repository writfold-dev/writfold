//! Locate two specified loop starts in one complete historical fold. The
//! static body and all sibling slots count, even when no exit was recorded.
mod files;
mod snapshots;
#[cfg(test)]
mod tests;

use super::{Boundary, Query};
use crate::plan::fold::{Graph, Step};
use crate::plan::{ancestors, disorder, event};
use files::Log;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use writfold_core::exit_history::{History, history, slot};

/// Check every sibling list in expansion order, not just body splices.
fn bad_slots(graph: &Graph) -> usize {
    let mut positions = BTreeMap::new();
    graph
        .uses
        .iter()
        .filter(|u| {
            let position = positions.entry(&u.parent).or_insert(0_u64);
            *position = position.saturating_add(1);
            slot(u.ordinal, *position, false, 0, 0).is_none()
        })
        .count()
}

/// A repeat's predecessor prefix has a current step exactly when the
/// fold's first open step precedes that body. Exclude every body already
/// entered through that step, including those starting with a nested splice.
fn disordered_repeats(graph: &Graph) -> usize {
    let Some(open) = graph.current() else {
        return 0;
    };
    let bodies: BTreeSet<_> = graph
        .steps
        .iter()
        .filter_map(|step| {
            let (body, _) = step.repeat.as_ref()?;
            Some((&step.path, body))
        })
        .collect();
    let mut starts: BTreeSet<_> = graph
        .splices
        .iter()
        .filter(|(_, s, _)| bodies.contains(&(&s.parent, &s.template)))
        .map(|(_, s, _)| event::prefix(&s.parent, &s.template, s.ordinal))
        .collect();
    for step in graph.steps.iter().take(open.saturating_add(1)) {
        if starts.is_empty() {
            break;
        }
        for path in ancestors(&step.path) {
            starts.remove(path);
        }
    }
    starts.len()
}

/// A repeat reopens the first body snapshot. Its nested includes, by
/// contrast, are resolved afresh and belong to that boundary's context.
fn loop_facts(graph: &Graph, step: &Step, mut h: History) -> History {
    let Some((body, bounds)) = &step.repeat else {
        return h;
    };
    h.bodies = graph.rounds(step);
    h.maximum = bounds.max;
    let first = graph.uses.iter().find(|u| u.parent == step.path);
    let repeats = graph
        .splices
        .iter()
        .map(|(_, s, _)| s)
        .filter(|s| s.parent == step.path && &s.template == body);
    h.again = first.is_some_and(|u| &u.template == body && repeats.clone().all(|s| s.again));
    h.invalid = h.invalid.saturating_add(
        repeats
            .filter(|s| first.is_none_or(|u| u.digest != s.digest))
            .count(),
    );
    h
}

fn failure(graph: &Graph, q: &Query, loops: &[&Step]) -> Option<&'static str> {
    let h = History {
        invalid: graph.invalid.len(),
        disorder: disorder::find(graph)
            .count()
            .saturating_add(disordered_repeats(graph)),
        conflicting_closes: graph
            .steps
            .iter()
            .filter(|s| s.done.is_some() && s.skipped.is_some())
            .count(),
        bad_slots: bad_slots(graph),
        loops: loops.len(),
        gates: loops
            .iter()
            .flat_map(|s| &s.gates)
            .filter(|g| *g == &q.gate)
            .count(),
        ..History::default()
    };
    let [step] = loops else { return reason(&h) };
    reason(&loop_facts(graph, step, h)).or_else(|| {
        // An enclosing loop also supplies part of the requested path.
        let path = ancestors(&q.parent);
        graph
            .steps
            .iter()
            .filter(|s| s.repeat.is_some() && s.path != q.parent && path.contains(&s.path.as_str()))
            .find_map(|outer| reason(&loop_facts(graph, outer, h)))
    })
}

/// Source labels only: the decision to withhold both readings is `history`.
fn reason(h: &History) -> Option<&'static str> {
    if history(h) {
        return None;
    }
    Some(if h.invalid != 0 {
        "history-invalid"
    } else if h.conflicting_closes != 0 {
        "conflicting-closes"
    } else if h.bad_slots != 0 {
        "slot-invalid"
    } else if h.disorder != 0 {
        "plan-disorder"
    } else if h.loops != 1 {
        "loop-invalid"
    } else if h.gates != 1 {
        "gate-invalid"
    } else if !h.again {
        "repeat-invalid"
    } else {
        "loop-over-bound"
    })
}

/// Keep an exact locator even for an unreadable history, but never
/// compact a hole or guess an order within a collision.
fn locate(log: &Log, step: &Step, out: &mut Boundary) -> Option<()> {
    let (body, _) = step.repeat.as_ref()?;
    let first = log.graph.uses.iter().find(|u| u.parent == step.path)?;
    out.body.clone_from(body);
    let mut rank = 1_u64;
    if slot(first.ordinal, 1, &first.template == body, rank, out.round)? {
        out.splice = Some(step.splice.clone());
        out.reason = Some("round-initial");
        return Some(());
    }
    let siblings = log.siblings.chunk_by(|a, b| a.ordinal == b.ordinal);
    for (position, group) in (2_u64..).zip(siblings) {
        let [r] = group else { return None };
        let is_body = &r.template == body;
        if is_body {
            rank = rank.checked_add(1)?;
        }
        if slot(r.ordinal, position, is_body, rank, out.round)? {
            out.splice = Some(r.path.clone());
            out.until.clone_from(&r.until);
            return Some(());
        }
    }
    None
}

pub fn read(root: &Path, q: &Query) -> [Boundary; 2] {
    let log = files::read(root, q);
    let loops: Vec<_> = log
        .graph
        .steps
        .iter()
        .filter(|s| s.path == q.parent && s.repeat.is_some())
        .collect();
    let failure = failure(&log.graph, q, &loops);
    [q.round.saturating_sub(1), q.round].map(|round| {
        let mut out = Boundary {
            round,
            ..Boundary::default()
        };
        if let [step] = loops.as_slice() {
            if locate(&log, step, &mut out).is_none() {
                out.reason = Some("round-missing");
            } else if let Some((_, splice, _)) = log
                .graph
                .splices
                .iter()
                .find(|(p, _, _)| Some(p) == out.splice.as_ref())
                && let Some(closure) = log.snapshots.closure(splice, &out.body)
            {
                out.closure = closure;
            } else {
                out.reason = Some("snapshot-invalid");
            }
        }
        out.reason = failure.or(out.reason);
        out
    })
}
