//! The lifecycles of the normal form ([`super::normal`]): states in the
//! order the file lists them, and one entry per change, sorted, with its
//! way (`clean`: taken on the record; `past`: taken only after the fact;
//! `either`: listed in both) and the words it needs. Tested IO.
use super::Lifecycle;
use super::load::Parsed;
use super::normal::def;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) fn lifecycle(file: &Parsed<Lifecycle>) -> Option<Value> {
    let l = file.value.as_ref().ok()?;
    let states: Vec<Value> = (l.states.iter())
        .map(|s| json!({"state": s, "final": l.finals.contains(s)}))
        .collect();
    let mut ways: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    for (a, b) in &l.edges {
        ways.insert((a, b), "clean");
    }
    for (a, b) in &l.past {
        let listed = ways.contains_key(&(a.as_str(), b.as_str()));
        ways.insert((a, b), if listed { "either" } else { "past" });
    }
    let edges: Vec<Value> = ways
        .into_iter()
        .map(|((from, to), way)| {
            let gates = l.needs.iter().find(|n| n.edge.0 == from && n.edge.1 == to);
            let needs = gates.map_or_else(Vec::new, |n| n.gates.clone());
            json!({"from": from, "to": to, "way": way, "needs": needs})
        })
        .collect();
    let mut entry = json!({"name": file.qname(), "states": states, "edges": edges});
    entry["def"] = json!(def(&entry));
    Some(entry)
}
