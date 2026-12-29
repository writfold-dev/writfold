//! One immutable set of event bytes supplies both the fold and the raw
//! matching `until` objects. Never serialize the fold to recover witnesses.
use super::Query;
use crate::plan::fold::{self, Read, Snapshots};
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
    let run_dir = crate::runs::dir_of(root, &q.run);
    let mut log = Log::default();
    let mut invalid = Vec::new();
    (log.graph, log.snapshots) = fold::recorded(
        root,
        &run_dir,
        &q.run,
        Read::Comparison,
        &mut |path, text, splice| {
            if splice.parent == q.parent {
                let Some(until) = matching(text, &q.gate) else {
                    invalid.push((path.into(), "event-invalid".into()));
                    return;
                };
                log.siblings.push(Recorded {
                    path: path.into(),
                    ordinal: splice.ordinal,
                    template: splice.template.clone(),
                    until,
                });
            }
        },
    );
    log.siblings.sort_by_key(|r| r.ordinal);
    log.graph.invalid.extend(invalid);
    log
}
