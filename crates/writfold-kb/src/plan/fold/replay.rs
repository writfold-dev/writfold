//! Consume ordinary events by epoch. At a child the cumulative bytes and
//! its pin prefix reconstruct the exact parent; no later closes or locks
//! can participate in that decision.
use super::{Graph, Snapshot, Snapshots, Splice, tree};
use crate::plan::event::{self, Event};
use crate::plan::inventory::Inventory;
use crate::plan::revision::{self, Revision};
use crate::plan::{disorder, pin};
use std::collections::{BTreeMap, BTreeSet};
use writfold_core::reroute;

type Files = Vec<(String, String)>;

#[derive(Default)]
struct Epoch {
    raw: Files,
    events: Vec<(String, Event)>,
}

#[derive(Default)]
pub(super) struct History {
    epochs: BTreeMap<Option<String>, Epoch>,
    children: BTreeMap<Option<String>, Vec<(String, Revision)>>,
    remaining: usize,
    invalid: Files,
    routed: bool,
}

pub(super) fn blocked(dir: &str, why: String) -> Graph {
    Graph {
        invalid: vec![(dir.into(), format!("unresolved revision: {why}"))],
        obstruction: Some(why),
        ..Graph::default()
    }
}

/// Even a misfiled revision or an invalid /2 cannot be treated as a stray
/// genesis (`/1`, unrouted) event when the rest of the directory is /1.
fn route_marker(text: &str) -> bool {
    if text.contains(event::ROUTED) || text.contains("writfold-plan-revision/") {
        return true;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    value.get("route").is_some()
        || value
            .get("schema")
            .and_then(|s| s.as_str())
            .is_some_and(|s| s == event::ROUTED || s.starts_with("writfold-plan-revision/"))
}

impl History {
    pub(super) fn revised(&self) -> bool {
        self.routed
    }

    pub(super) fn parse(
        run: &str,
        dir: &str,
        files: Files,
        snapshot: Snapshot<'_>,
        snapshots: &mut Snapshots,
        observe: &mut dyn FnMut(&str, &str, &Splice),
    ) -> Self {
        let mut log = Self::default();
        let mut seen = BTreeSet::new();
        for (name, text) in files {
            let path = format!("{dir}/{name}");
            if !seen.insert(name.clone()) {
                log.invalid.push((path, "duplicate file name".into()));
                continue;
            }
            if name.starts_with("revise-") {
                log.routed = true;
                match revision::parse(&text, run, &name) {
                    Ok(rev) => {
                        log.children
                            .entry(rev.previous.clone())
                            .or_default()
                            .push((path, rev));
                        log.remaining += 1;
                    }
                    Err(why) => log.invalid.push((path, why)),
                }
                continue;
            }
            let decoded = event::parse_at(&text, run, &name);
            let (tip, event) = match decoded {
                Ok(pair) => pair,
                Err(why) => {
                    log.routed |= route_marker(&text);
                    log.invalid.push((path, why));
                    continue;
                }
            };
            log.routed |= tip.is_some();
            if let Event::Splice(s) = &event {
                observe(&path, &text, s);
                if let Err(why) = snapshots.check(snapshot, s) {
                    log.invalid.push((path, why));
                    continue;
                }
            }
            let epoch = log.epochs.entry(tip).or_default();
            epoch.raw.push((name, text));
            epoch.events.push((path, event));
        }
        log
    }

    fn next(&mut self, tip: &Option<String>) -> Result<Option<(String, Revision)>, String> {
        let mut children = self.children.remove(tip).unwrap_or_default();
        match reroute::next(self.remaining, children.len(), self.epochs.is_empty()) {
            Some(false) => Ok(None),
            Some(true) => {
                self.remaining -= 1;
                Ok(children.pop())
            }
            None => Err("forked or disconnected revision or event history".into()),
        }
    }

    pub(super) fn resolve(
        mut self,
        run: &str,
        snapshots: &Snapshots,
        policy: Option<&Inventory>,
        locked: Option<&[String]>,
        skip_policy: &writfold_core::author::Policy,
    ) -> Result<Graph, String> {
        let mut graph = Graph {
            invalid: std::mem::take(&mut self.invalid),
            ..Graph::default()
        };
        let mut raw = Vec::new();
        let mut closes = Vec::new();
        let mut order = Vec::new();
        let mut fixed = 0;
        loop {
            if let Some(epoch) = self.epochs.remove(&graph.tip) {
                raw.extend(epoch.raw);
                for (path, event) in epoch.events {
                    if let Event::Splice(s) = event {
                        let t = snapshots.get(&s.digest).ok_or("missing snapshot")?;
                        graph.splices.push((path, s, t.clone()));
                    } else {
                        closes.push((path, event));
                    }
                }
            }
            let child = self.next(&graph.tip)?;
            let pins = policy.map_or(&[][..], |p| p.pins.as_slice());
            let cut = child.as_ref().map_or(pins.len(), |(_, r)| r.policy);
            if cut < graph.policy_cut {
                return Err("policy cut moved backwards".into());
            }
            let prefix = pins.get(..cut).ok_or("missing policy pins")?;
            let locks =
                pin::required_in_force(prefix).map_or(&[][..], |(_, r)| r.unskippable.as_slice());
            let locks = if self.routed {
                locks
            } else {
                locked.unwrap_or(locks)
            };
            tree::build(&mut graph, snapshots, &order, &closes, locks, skip_policy);
            if self.routed {
                check_prefix(&graph, &order, fixed)?;
            }
            graph.policy_cut = cut;
            if let Some(p) = policy.filter(|_| graph.invalid.is_empty()) {
                graph.parent = p.parent(run, graph.tip.as_deref(), &raw, cut);
                graph.pinned = p.pinned(&graph, cut);
            }
            let Some((path, rev)) = child else {
                if self.routed {
                    check_tip(&graph, policy.ok_or("missing policy")?)?;
                    if let Some(alternate) = locked {
                        tree::build(
                            &mut graph,
                            snapshots,
                            &order,
                            &closes,
                            alternate,
                            skip_policy,
                        );
                    }
                }
                return Ok(graph);
            };
            order = revision::propose(&graph, &rev.parent, &rev.steps, true, true)
                .map_err(|why| format!("{path}: {why}"))?;
            fixed = graph.steps.iter().take_while(|s| s.closed()).count();
            let before = graph
                .steps
                .iter()
                .skip(fixed)
                .map(|s| s.path.clone())
                .collect();
            graph.tip = Some(rev.digest.clone());
            graph.revisions.push((path, rev, before));
        }
    }
}

fn check_prefix(graph: &Graph, order: &[String], fixed: usize) -> Result<(), String> {
    if let Some((path, why)) = graph.invalid.first() {
        return Err(format!("{path}: {why}"));
    }
    let paths = graph.steps.iter().take(fixed).map(|s| &s.path);
    if paths.ne(order.iter().take(fixed)) {
        return Err("a splice changed closed history".into());
    }
    Ok(())
}

/// The tail has no following proposal to check it. Only a final pin with
/// no published splice may be outstanding, and it cannot authorize revise.
fn check_tip(graph: &Graph, policy: &Inventory) -> Result<(), String> {
    super::evidence::validate(graph)?;
    if graph.parent.is_none() || !(graph.pinned || policy.pending(graph)) {
        return Err("incomplete policy history".into());
    }
    let mut paths = BTreeSet::new();
    let mut open = false;
    for step in &graph.steps {
        open |= !step.closed();
        if !paths.insert(&step.path)
            || (step.done.is_some() && step.skipped.is_some())
            || (open && step.closed())
        {
            return Err(format!(
                "ambiguous order or conflicting closes at {}",
                step.path
            ));
        }
    }
    let starts = graph
        .splices
        .iter()
        .filter(|(_, s, _)| !s.parent.is_empty())
        .map(|(_, s, _)| event::prefix(&s.parent, &s.template, s.ordinal))
        .collect();
    if super::unreached(graph, starts) != 0
        || super::bad_slots(graph) != 0
        || disorder::find(graph).count() != 0
    {
        return Err("ambiguous splice order".into());
    }
    // Validate the ordinal inventory before computing a retry's next slot.
    let reachable = graph.pinned || policy.retryable(graph);
    if !reroute::settled(!graph.pinned, reachable, false) {
        return Err("the destination of an interrupted splice is no longer reachable".into());
    }
    Ok(())
}
