//! Check a splice's own include map before expansion. The fold checks each
//! snapshot, but does not reject unused entries, duplicate names or cycles.
use crate::plan::event::Splice;
use crate::plan::fold::{MAX_DEPTH, depth};
use crate::plan::template::{self, Template};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Default)]
pub(super) struct Snapshots(BTreeMap<String, Template>);

impl Snapshots {
    pub(super) fn bytes(&self, digest: &str) -> Option<Vec<u8>> {
        Some(self.0.get(digest)?.bytes.clone())
    }

    fn load(&mut self, dir: &Path, name: &str, digest: &str) -> Option<()> {
        if let Some(t) = self.0.get(digest) {
            return (t.name == name).then_some(());
        }
        let hex = digest.strip_prefix("sha256:")?;
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let bytes = std::fs::read(dir.join(format!("{hex}.toml"))).ok()?;
        let t = template::parse(&bytes, Some(name)).ok()?;
        if t.digest != digest {
            return None;
        }
        self.0.insert(digest.to_owned(), t);
        Some(())
    }

    pub(super) fn check(&mut self, dir: &Path, s: &Splice) -> Option<()> {
        self.load(dir, &s.template, &s.digest)?;
        for i in &s.includes {
            self.load(dir, &i.name, &i.digest)?;
        }
        let reached = self.closure(s, &s.template)?;
        (reached.len().checked_sub(1)? == s.includes.len()).then_some(())
    }

    /// For a static first body, only the part reachable from the body
    /// belongs to the boundary, not the whole containing splice.
    pub(super) fn closure(&self, s: &Splice, body: &str) -> Option<Vec<(String, String)>> {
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
