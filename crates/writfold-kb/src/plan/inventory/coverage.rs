//! Match each splice to the policy recorded with it, then check every
//! adoption against the work introduced so far, not against future uses.
use super::Inventory;
use crate::plan::fold::{Graph, Step};
use crate::plan::{agent_pins, pin};
use std::collections::{BTreeMap, BTreeSet};

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

fn overrides(pin: &pin::Pin, steps: &BTreeMap<&str, &Step>) -> bool {
    pin.steps.iter().all(|(path, gate, digest)| {
        let Some(step) = steps.get(path.as_str()) else {
            return false;
        };
        step.gates.contains(gate)
            && step.done.as_ref().is_some_and(|(_, done)| {
                done.met
                    .iter()
                    .any(|m| &m.gate == gate && &m.definition == digest)
            })
    })
}

/// Agent entries are supplied by a delivery mode, not named in a snapshot.
/// Its historical binding cannot be recovered from today's mode file.
fn matches(pin: &pin::Pin, expected: &BTreeSet<&str>, modes: &BTreeSet<&str>) -> bool {
    let named: BTreeSet<_> = pin
        .gates
        .iter()
        .map(|(g, _)| g.as_str())
        .filter(|g| !agent_pins::is_agent_word(g))
        .collect();
    named == *expected && pin.gates.len().saturating_sub(named.len()) <= modes.len()
}

impl Inventory {
    /// `graph` contains just the ordinary events through this cut. Use all
    /// steps, even closed steps, superseded loop rounds and delivery words.
    pub fn pinned(&self, graph: &Graph, cut: usize) -> bool {
        let Some(pins) = self.pins.get(..cut) else {
            return false;
        };
        if pin::required_in_force(pins).is_none() {
            return false;
        }
        let mut splices = BTreeMap::new();
        for (path, _, _) in &graph.splices {
            if splices.insert(basename(path), Vec::new()).is_some() {
                return false;
            }
        }
        for step in &graph.steps {
            let Some(group) = splices.get_mut(basename(&step.splice)) else {
                return false;
            };
            group.push(step);
        }
        let mut steps = BTreeMap::new();
        let mut named = BTreeSet::new();
        let mut modes = BTreeSet::new();
        let mut covered = BTreeSet::new();
        for pin in pins {
            if pin.kind == "repin" {
                if !matches(pin, &named, &modes) || !overrides(pin, &steps) {
                    return false;
                }
                continue;
            }
            let mut introduced = BTreeSet::new();
            let mut deliveries = BTreeSet::new();
            for name in &pin.covers {
                let Some(group) = splices.get(name.as_str()) else {
                    return false;
                };
                let fresh = covered.insert(name.as_str());
                if !fresh && !(pin.kind == "set" && pin.seq > 1) {
                    return false;
                }
                if !fresh {
                    continue;
                }
                for step in group {
                    if steps.insert(step.path.as_str(), *step).is_some() {
                        return false;
                    }
                    for gate in &step.gates {
                        if let Some(mode) = crate::deliver::step::mode_of(gate) {
                            deliveries.insert(mode);
                        }
                        if named.insert(gate.as_str()) {
                            introduced.insert(gate.as_str());
                        }
                    }
                }
            }
            if !matches(pin, &introduced, &deliveries) {
                return false;
            }
            modes.extend(deliveries);
        }
        covered.len() == splices.len()
    }

    /// Whether the unmatched use can still land in its recorded slot.
    pub fn retryable(&self, graph: &Graph) -> bool {
        self.pins
            .last()
            .is_some_and(|pin| super::shape::retry(graph, pin))
    }

    /// The writer publishes the pin before any splice. Permit an ordinary
    /// retry only if that one final pin is all that remains unmatched.
    pub fn pending(&self, graph: &Graph) -> bool {
        let Some((last, prior)) = self.pins.split_last() else {
            return false;
        };
        !last.covers.is_empty()
            && last.covers.iter().all(|name| {
                !graph
                    .splices
                    .iter()
                    .any(|(path, _, _)| basename(path) == name)
            })
            && if prior.is_empty() {
                !graph.planned()
            } else {
                self.pinned(graph, prior.len())
            }
    }
}
