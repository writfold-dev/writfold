//! Pin fields as emitted by pin_write and repin. No mode, agent or required
//! file is reopened: those could all have changed after this cut.
use crate::deliver::{step, word};
use crate::plan::pin::{Pin, RequiredPin};
use crate::plan::{agent_pins, template};
use crate::write::is_slug;
use std::collections::BTreeSet;

use crate::plan::revision::token as hash;

fn definition(gate: &str, value: &str) -> bool {
    if let Some(mode) = step::posted_of(gate) {
        return word::is_mode(mode) && value == gate;
    }
    if let Some(mode) = step::mode_of(gate) {
        let mut parts = value.split(' ');
        let own = parts.next().unwrap_or_default();
        return word::is_mode(mode)
            && (value == "undefined"
                || (hash(own) || own.strip_prefix("builtin:") == Some(mode)) && parts.all(hash));
    }
    is_slug(gate.strip_prefix(agent_pins::PREFIX).unwrap_or(gate))
        && (hash(value) || value == "undefined")
}

fn template_name(name: &str) -> bool {
    is_slug(name) && name != template::RESERVED
}

fn required(r: &RequiredPin) -> bool {
    let file = format!("{}/{}.toml", template::DIR, template::RESERVED);
    if r.digest == "absent" {
        return r.source == file && r.unskippable.is_empty();
    }
    // Subject names can also come from an undeclared checkout's directory.
    let source = r.source == file
        || r.source
            .rsplit_once(':')
            .is_some_and(|(repo, path)| !repo.is_empty() && path == file);
    let mut seen = BTreeSet::new();
    source
        && hash(&r.digest)
        && r.unskippable
            .iter()
            .all(|name| template_name(name) && seen.insert(name))
}

fn instance(part: &str) -> Option<(&str, u64)> {
    let (name, number) = part.split_once('.')?;
    let ordinal = number.parse::<u64>().ok()?;
    (template_name(name) && ordinal > 0 && number == ordinal.to_string()).then_some((name, ordinal))
}

/// Check even a pending pin's basenames, before its splice files exist.
fn cover(name: &str) -> Option<&str> {
    let path = name.strip_prefix("splice-")?.strip_suffix(".json")?;
    let mut parts = path.split('~');
    instance(parts.next()?)?;
    while let Some(step) = parts.next() {
        if !is_slug(step) {
            return None;
        }
        instance(parts.next()?)?;
    }
    Some(path)
}

/// The interrupted `use` must still be the next splice at the same
/// destination. Required end templates attach to the root, not a step.
pub(super) fn retry(graph: &crate::plan::fold::Graph, pin: &Pin) -> bool {
    let [name] = pin.covers.as_slice() else {
        return false;
    };
    let Some(path) = cover(name) else {
        return false;
    };
    let (parent, slot) = match path.rsplit_once('~') {
        None => ("", path),
        Some((encoded, slot)) => {
            let Some(step) = graph.current().and_then(|i| graph.steps.get(i)) else {
                return false;
            };
            if crate::plan::event::encode(&step.path) != encoded {
                return false;
            }
            (step.path.as_str(), slot)
        }
    };
    instance(slot).is_some_and(|(_, ordinal)| ordinal == graph.next_ordinal(parent))
}

fn roots(pin: &Pin) -> bool {
    let mut names = BTreeSet::new();
    for (number, covered) in (1..).zip(&pin.covers) {
        let Some((name, ordinal)) = cover(covered).and_then(instance) else {
            return false;
        };
        if number != ordinal || !names.insert(name) {
            return false;
        }
    }
    !names.is_empty()
        && pin.required.as_ref().is_some_and(|r| {
            (r.digest != "absent" || names.len() == 1)
                && r.unskippable.iter().all(|n| names.contains(n.as_str()))
        })
}

fn healing_roots(pin: &Pin) -> bool {
    let mut names = BTreeSet::new();
    for covered in &pin.covers {
        let Some((name, _)) = cover(covered).and_then(instance) else {
            return false;
        };
        if !names.insert(name) {
            return false;
        }
    }
    !names.is_empty() && pin.required.is_none()
}

fn attribution(value: Option<&str>) -> bool {
    value.is_some_and(|v| crate::gate::statement::check_text("repin", v).is_ok_and(|s| s == v))
}

pub(super) fn valid(pin: &Pin) -> bool {
    let mut gates = BTreeSet::new();
    if crate::time::parse(&pin.recorded)
        .map(crate::time::stamp)
        .as_ref()
        != Some(&pin.recorded)
        || !pin.required.as_ref().is_none_or(required)
        || !pin
            .gates
            .iter()
            .all(|(g, d)| gates.insert(g) && definition(g, d))
    {
        return false;
    }
    if pin.kind == "repin" {
        let mut names = BTreeSet::new();
        return pin.seq > 1
            && pin.covers.is_empty()
            && pin.required.is_some()
            && attribution(pin.reason.as_deref())
            && attribution(pin.by.as_deref())
            && pin.steps.iter().all(|(path, gate, value)| {
                !path.is_empty()
                    && names.insert((path, gate))
                    && is_slug(gate)
                    && hash(value)
                    && pin.gates.iter().any(|(g, d)| g == gate && d != value)
            });
    }
    pin.steps.is_empty()
        && pin.by.is_none()
        && pin.reason.is_none()
        && match (pin.kind.as_str(), pin.covers.as_slice()) {
            ("set", _) => (pin.seq == 1 && roots(pin)) || (pin.seq > 1 && healing_roots(pin)),
            ("use", [name]) => pin.seq > 1 && pin.required.is_none() && cover(name).is_some(),
            _ => false,
        }
}
