//! Check the complete include map once per splice. Expansion and historical
//! comparisons share the same snapshot bytes, including nested loop bodies.
use super::{MAX_DEPTH, Snapshot, Splice, depth};
use crate::plan::template::{self, Template};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(in crate::plan) struct Snapshots(BTreeMap<String, Template>);

impl Snapshots {
    pub(super) fn get(&self, digest: &str) -> Option<&Template> {
        self.0.get(digest)
    }

    fn load(&mut self, snapshot: Snapshot<'_>, name: &str, digest: &str) -> Result<(), String> {
        let missing = || format!("the template snapshot of {name} is missing or altered");
        if let Some(t) = self.get(digest) {
            return (t.name == name).then_some(()).ok_or_else(missing);
        }
        let hex = digest.strip_prefix("sha256:").ok_or_else(missing)?;
        if hex.len() != 64 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(missing());
        }
        let bytes = snapshot(digest).ok_or_else(missing)?;
        if template::digest(&bytes) != digest {
            return Err(missing());
        }
        let t =
            template::parse(&bytes, Some(name)).map_err(|why| format!("its snapshot: {why}"))?;
        self.0.insert(digest.to_owned(), t);
        Ok(())
    }

    pub(super) fn check(&mut self, snapshot: Snapshot<'_>, s: &Splice) -> Result<(), String> {
        self.load(snapshot, &s.template, &s.digest)?;
        for i in &s.includes {
            self.load(snapshot, &i.name, &i.digest)?;
        }
        let reached = self
            .closure(s, &s.template)
            .ok_or("invalid snapshot closure")?;
        if reached.len().checked_sub(1) != Some(s.includes.len()) {
            return Err("unused templates in snapshot closure".into());
        }
        Ok(())
    }

    /// For a static first body, only the part reachable from the body
    /// belongs to the boundary, not the whole containing splice.
    pub(in crate::plan) fn closure(&self, s: &Splice, body: &str) -> Option<Vec<(String, String)>> {
        let mut map = BTreeMap::from([(s.template.as_str(), self.0.get(&s.digest)?)]);
        for i in &s.includes {
            if map
                .insert(i.name.as_str(), self.0.get(&i.digest)?)
                .is_some()
            {
                return None;
            }
        }
        let mut reached = BTreeMap::new();
        visit(
            &map,
            map.get(body)?,
            depth(&s.parent),
            &mut BTreeSet::new(),
            &mut reached,
        )?;
        Some(reached.into_iter().collect())
    }
}

fn visit<'a>(
    map: &BTreeMap<&str, &'a Template>,
    t: &'a Template,
    level: usize,
    stack: &mut BTreeSet<&'a str>,
    reached: &mut BTreeMap<String, String>,
) -> Option<()> {
    if level >= MAX_DEPTH || !stack.insert(&t.name) {
        return None;
    }
    reached.insert(t.name.clone(), t.digest.clone());
    for name in t.steps.iter().filter_map(|step| step.include.as_ref()) {
        visit(
            map,
            map.get(name.as_str())?,
            level.checked_add(1)?,
            stack,
            reached,
        )?;
    }
    stack.remove(t.name.as_str());
    Some(())
}
