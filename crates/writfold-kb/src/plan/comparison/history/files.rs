//! One immutable set of event bytes supplies both the fold and the raw
//! matching `until` objects. Never serialize the fold to recover witnesses.
use super::Query;
use super::snapshots::Snapshots;
use crate::catalog::source::duplicate_key;
use crate::gate::discover;
use crate::plan::event::{self, Event};
use crate::plan::{fold, pin};
use serde_json::Value;
use std::path::Path;

pub(super) struct Recorded {
    pub path: String,
    pub ordinal: u64,
    pub template: String,
    pub until: Vec<Value>,
}

#[derive(Default)]
pub(super) struct Log {
    pub graph: fold::Graph,
    pub snapshots: Snapshots,
    pub siblings: Vec<Recorded>,
}

/// Only the run's recorded lock list affects expansion/closing. Use the
/// same pin order as fold::read, but never resolve a tie by file name.
fn locks(root: &Path, run_dir: &str, run: &str) -> Option<Vec<String>> {
    let dir = format!("{run_dir}/{}", pin::DIR);
    let (names, fault) = discover::evidence(&root.join(&dir), discover::list);
    if fault.is_some() {
        return None;
    }
    let mut pins = Vec::new();
    for name in names.iter().filter(|n| n.starts_with("pin-")) {
        let path = format!("{dir}/{name}");
        let text = std::fs::read_to_string(root.join(&path)).ok()?;
        if duplicate_key(&text).is_some() {
            return None;
        }
        let p = pin::parse(&text, run, &path).ok()?;
        if p.required.is_some() {
            pins.push(p);
        }
    }
    pins.sort_by_key(|p| p.seq);
    let Some((latest, required)) = pin::required_in_force(&pins) else {
        return Some(Vec::new());
    };
    (pins.iter().filter(|p| p.seq == latest.seq).count() == 1).then(|| required.unskippable.clone())
}

fn matching(text: &str, gate: &str) -> Option<Vec<Value>> {
    let raw: Value = serde_json::from_str(text).ok()?;
    let mut items = Vec::new();
    if let Some(Value::Array(until)) = raw.get("until") {
        items.extend(
            until
                .iter()
                .filter(|item| item.get("gate").and_then(Value::as_str) == Some(gate))
                .cloned(),
        );
    }
    Some(items)
}

pub(super) fn read(root: &Path, q: &Query) -> Log {
    let run_dir = format!("runs/{}", q.run);
    let dir = format!("{run_dir}/{}", event::DIR);
    let templates = root.join(&dir).join(event::TEMPLATES);
    let mut invalid = Vec::new();
    let locked = locks(root, &run_dir, &q.run).unwrap_or_else(|| {
        invalid.push((format!("{run_dir}/{}", pin::DIR), "policy-invalid".into()));
        Vec::new()
    });
    let mut log = Log::default();
    let mut files = fold::json_files(root, &dir, &mut invalid);
    files.retain(|(name, text)| {
        let path = format!("{dir}/{name}");
        if duplicate_key(text).is_some() {
            invalid.push((path, "event-duplicate-key".into()));
            return false;
        }
        let Ok(Event::Splice(splice)) = event::parse(text, &q.run, name) else {
            // The fold reports invalid events and applies the closes.
            return true;
        };
        let intact = log.snapshots.check(&templates, &splice).is_some();
        if !intact {
            invalid.push((path.clone(), "snapshot-invalid".into()));
        }
        // A broken snapshot invalidates the history, but the verified
        // event still occupies its slot and identifies its own source.
        if splice.parent == q.parent {
            let Some(until) = matching(text, &q.gate) else {
                invalid.push((path, "event-invalid".into()));
                return false;
            };
            log.siblings.push(Recorded {
                path,
                ordinal: splice.ordinal,
                template: splice.template,
                until,
            });
        }
        intact
    });
    // For one parent this is fold order, except that no tie is broken.
    log.siblings.sort_by_key(|r| r.ordinal);
    log.graph = fold::fold_locked(&q.run, &dir, files, &|d| log.snapshots.bytes(d), &locked);
    log.graph.invalid.extend(invalid);
    log
}
