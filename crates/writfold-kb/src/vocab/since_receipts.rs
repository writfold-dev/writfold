//! `vocab check --since` over a gated edge (#322, item 5): the receipts a
//! record lists in `writfold_change.receipts` are read, whoever wrote the
//! list. Each gate the edge's `[needs]` names must have a listed receipt
//! that exists, parses, passed, and is bound to the record in the bytes the
//! change started from (the bytes at REV): the same binding a `status --set`
//! judges ([`crate::gate::record`]), not a second rule. A hand-written list
//! of names that no receipt stands behind is therefore `off-table`. A list
//! is a pointer, never a pass: nothing here widens what a write allows.
//! Tested IO: the judgement is the gate kernel's.
use crate::gate::receipt::{self, Receipt, sha};
use crate::gate::record::{About, bound};
use crate::session::Session;
use crate::vocab::Lifecycle;
use serde_json::Value;
use writfold_core::gate::Outcome;

/// A listed receipt, read: the run and name its path gives, and its parse.
fn read(session: &Session<'_>, path: &str) -> Result<Receipt, String> {
    let parts: Vec<&str> = path.rsplit('/').take(3).collect();
    let contained = !path.starts_with('/') && !path.split('/').any(|p| p == "..");
    let (run, name) = match parts.as_slice() {
        [name, dir, run] if contained && *dir == receipt::DIR && name.ends_with(".json") => {
            (*run, *name)
        }
        _ => return Err(format!("{path} is not .../<run>/gates/<name>.json")),
    };
    let text = std::fs::read_to_string(session.ws.root.join(path))
        .map_err(|e| format!("{path} cannot be read ({e})"))?;
    receipt::parse(&text, run, name).map_err(|why| format!("{path} is invalid: {why}"))
}

/// Why the receipts `record` lists do not stand behind the edge, or `None`
/// when each gate the edge needs has one that passed for this record in
/// the bytes `before`. A gated edge taken by the `past` way with a note
/// and no receipts is not judged here.
pub(super) fn unbacked(
    session: &Session<'_>,
    l: &Lifecycle,
    (from, to): (&str, &str),
    (id, before, record): (&str, &[u8], &Value),
) -> Option<String> {
    let need = l
        .needs
        .iter()
        .find(|n| n.edge.0 == from && n.edge.1 == to)?;
    let listed: Vec<&str> = record
        .get("writfold_change")
        .and_then(|c| c.get("receipts"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if listed.is_empty() {
        return None;
    }
    let want = About {
        id: id.to_owned(),
        digest: sha(before),
    };
    let read: Vec<(&str, Result<Receipt, String>)> = listed
        .iter()
        .map(|path| (*path, read(session, path)))
        .collect();
    for gate in need.gates.iter().filter_map(|g| g.strip_prefix("gate:")) {
        let backed = read.iter().any(|(_, r)| {
            r.as_ref().is_ok_and(|r| {
                r.gate == gate
                    && r.outcome == Outcome::Pass
                    && bound(Some(&want), r.record.as_ref())
            })
        });
        if !backed {
            let faults: Vec<&str> = read
                .iter()
                .filter_map(|(_, r)| r.as_ref().err().map(String::as_str))
                .collect();
            let mut why = format!(
                "lifecycle {} needs gate {gate} for it, and no listed receipt passed for {id} in the bytes the change started from",
                l.name
            );
            if !faults.is_empty() {
                why.push_str(&format!(" ({})", faults.join("; ")));
            }
            return Some(why);
        }
    }
    None
}
