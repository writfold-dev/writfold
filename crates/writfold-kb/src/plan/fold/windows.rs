//! Recorded step windows; independent of display metadata.
use super::{Baseline, Graph, Step};
use std::collections::BTreeSet;

/// Collect the union of `saw` paths across all closing records (`dones` and
/// `skips`) of `step`, or `None` when none carry `saw`.
fn closing_saw(step: &Step) -> Option<Vec<String>> {
    let mut set = BTreeSet::new();
    let mut any = false;
    for (_, d) in &step.dones {
        if !d.saw.is_empty() {
            any = true;
            set.extend(d.saw.iter().cloned());
        }
    }
    for (_, s) in &step.skips {
        if !s.saw.is_empty() {
            any = true;
            set.extend(s.saw.iter().cloned());
        }
    }
    if any {
        if let Some(prev) = &step.saw.prev_saw {
            set.extend(prev.iter().cloned());
        }
        Some(set.into_iter().collect())
    } else {
        step.saw.prev_saw.clone()
    }
}

/// Collect every KB digest recorded by `step`'s closing records (or its
/// beginning baseline when still open).
fn closing_kb(step: &Step) -> Vec<String> {
    let mut kbs: Vec<String> = step
        .dones
        .iter()
        .map(|(_, d)| d.records.kb.clone())
        .chain(step.skips.iter().map(|(_, s)| s.records.kb.clone()))
        .collect();
    if kbs.is_empty() {
        kbs.push(step.begin.kb.clone());
    }
    kbs.sort();
    kbs.dedup();
    kbs
}

/// Each step's window begins at its splice when it is the first step of
/// that splice, else where the step before it ended (or began, when that
/// one is still open). A root splice after the first is the exception: it
/// was made with the plan (the required steps) or, for a required end
/// template added later, while the step before it was still open, so its
/// first step also begins where the step before it ended. (A splice under
/// a step is made while that step is current, after every step before it
/// closed, so its own baseline is the later one.)
pub(super) fn windows(graph: &mut Graph) {
    let mut previous: Option<Baseline> = None;
    let mut prev_saw: Option<Vec<String>> = None;
    let mut prev_kb: Option<Vec<String>> = None;
    let mut first_of: Vec<String> = Vec::new();
    let mut root_seen = false;
    let mut previous_path: Option<&str> = None;
    for step in &mut graph.steps {
        let first = !first_of.contains(&step.splice);
        let later_root = first && step.root && root_seen;
        root_seen |= step.root;
        if first {
            first_of.push(step.splice.clone());
        }
        // On a revised route the first root step can already have a
        // completed child. Its splice baseline predates that child. The
        // same is true of a first step returning from a nested splice.
        let inherit = if graph.tip.is_some() {
            let returning = previous_path.is_some_and(|p| {
                p.strip_prefix(&step.path)
                    .is_some_and(|rest| rest.starts_with('/'))
            });
            writfold_core::reroute::inherit(first, step.root, returning)
        } else {
            !first || later_root
        };
        previous_path = Some(&step.path);
        if inherit {
            if let Some(begin) = previous.take() {
                step.begin = begin;
            }
            if prev_saw.is_some() {
                step.saw.prev_saw = prev_saw.clone();
            }
            if let Some(kbs) = &prev_kb {
                step.saw.prev_kb = kbs.clone();
            }
        }
        previous = Some(step.end().cloned().unwrap_or_else(|| step.begin.clone()));
        prev_saw = closing_saw(step);
        prev_kb = Some(closing_kb(step));
    }
}
