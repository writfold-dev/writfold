//! Pending-claim lookup for `kb find` and `kb context` (#1780).
//!
//! Shows pending claims whose call names or links a queried record as rows
//! flagged `!proposed`, AFTER all records and never among them.
//!
//! File-open bound:
//! - When the queue is empty (no pending claims), opens 0 proposal files.
//! - With `n` pending claims, opens at most `n` call files (never opens
//!   `.by-*.json` act files during search).
use super::records::valid_suffix;
use super::{Proposal, Store, Stores, codec, valid_id};
use crate::emit::{Answer, More, Row};
use crate::session::Session;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

struct Lightweight {
    store: Store,
    file: PathBuf,
    proposal: Proposal,
}

/// Read pending proposals opening at most one file per pending ID and zero
/// files when the queue is empty.
fn pending_light(stores: &Stores) -> Vec<Lightweight> {
    let mut calls: BTreeMap<String, (Store, PathBuf)> = BTreeMap::new();
    let mut settled_files: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    scan_dir(
        &stores.state.join("proposals"),
        Store::Local,
        &mut calls,
        &mut settled_files,
    );
    scan_dir(
        &stores.tracked,
        Store::Tracked,
        &mut calls,
        &mut settled_files,
    );
    if calls.is_empty() {
        return Vec::new();
    }
    let policy = if settled_files.is_empty() {
        None
    } else {
        Some(crate::author::policy::kb_policy(&stores.kb_root))
    };
    let mut out = Vec::new();
    for (id, (store, file)) in calls {
        if let Some(files) = settled_files.get(&id)
            && let Some(policy) = &policy
            && is_settled(stores, &id, files, policy)
        {
            continue;
        }
        if let Ok(Some(proposal)) = super::read(&file, &id) {
            if proposal.kind == super::alias::KIND {
                continue;
            }
            out.push(Lightweight {
                store,
                file,
                proposal,
            });
        }
    }
    out
}

fn scan_dir(
    dir: &Path,
    store: Store,
    calls: &mut BTreeMap<String, (Store, PathBuf)>,
    settled: &mut BTreeMap<String, Vec<PathBuf>>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let file = entry.path();
        let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Some(stem) = name.strip_suffix(".json") else {
            continue;
        };
        if let Some((id, suf)) = stem.split_once(".settled-") {
            if valid_id(id) && valid_suffix(suf) {
                settled.entry(id.to_owned()).or_default().push(file);
            }
        } else if stem.contains(".by-") {
            // Do not open act files during search.
        } else if valid_id(stem) {
            calls
                .entry(stem.to_owned())
                .and_modify(|cur| {
                    if store == Store::Tracked {
                        *cur = (store, file.clone());
                    }
                })
                .or_insert((store, file));
        } else if let Some((id, rest)) = stem.split_once('-')
            && valid_id(id)
            && !rest.is_empty()
        {
            calls.entry(id.to_owned()).or_insert((store, file));
        }
    }
}

fn is_settled(
    stores: &Stores,
    id: &str,
    files: &[PathBuf],
    policy: &writfold_core::author::Policy,
) -> bool {
    let acts = load_acts(&stores.tracked, id);
    files.iter().any(|f| {
        crate::files::text(f)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| super::Settlement::from_json(&v))
            .is_some_and(|s| s.id == id && super::records::settlement_counts(policy, &acts, &s))
    })
}

fn load_acts(dir: &Path, id: &str) -> Vec<super::ActRecord> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let prefix = format!("{id}.by-");
    entries
        .flatten()
        .filter_map(|e| {
            let file = e.path();
            let name = file.file_name()?.to_str()?;
            if !name.starts_with(&prefix) || !name.ends_with(".json") {
                return None;
            }
            let text = crate::files::text(&file).ok()?;
            let val: serde_json::Value = serde_json::from_str(&text).ok()?;
            super::ActRecord::from_json(&val).filter(|a| a.id == id)
        })
        .collect()
}

/// Every record ID or reference named directly by a proposal's call arguments.
fn named_refs(p: &Proposal) -> Vec<String> {
    let mut out = Vec::new();
    for key in [
        "id",
        "from",
        "to",
        "target-source",
        "project",
        "assets",
        "tickets",
        "references",
    ] {
        match p.args.get(key) {
            Some(serde_json::Value::String(s)) => out.push(s.clone()),
            Some(serde_json::Value::Array(items)) => {
                out.extend(items.iter().filter_map(|v| v.as_str().map(str::to_owned)));
            }
            _ => {}
        }
    }
    out
}

fn names_id(refs: &[String], id: &str) -> bool {
    let bare = id.split_once(':').map_or(id, |(_, b)| b);
    refs.iter().any(|r| {
        let r_bare = r.split_once(':').map_or(r.as_str(), |(_, b)| b);
        r.eq_ignore_ascii_case(id) || r_bare.eq_ignore_ascii_case(bare)
    })
}

fn matches_query(p: &Proposal, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return false;
    }
    codec::values(&p.args)
        .iter()
        .any(|v| v.to_lowercase().contains(&q))
}

fn proposed_row(item: &Lightweight) -> Row {
    let p = &item.proposal;
    Row {
        kind: "proposal",
        id: p.id.clone(),
        status: Some("pending".into()),
        text: codec::summary(&p.kind, &p.args),
        path: Some(item.file.display().to_string()),
        flags: vec!["proposed".into(), item.store.label().into()],
        matched_on: Some("proposed"),
        more: vec![More {
            label: "accept",
            text: format!("writfold kb proposals accept {}", p.id),
            ..More::default()
        }],
        ..Row::default()
    }
}

/// Append pending claims whose call names/links any returned record (or matches
/// `query`) to a `kb find` answer, AFTER all records and never among them.
pub fn append_find(session: &Session<'_>, query: &str, answer: &mut Answer) {
    let Some(stores) = Stores::of(session.ws) else {
        return;
    };
    let pending = pending_light(&stores);
    if pending.is_empty() {
        return;
    }
    let record_ids: BTreeSet<String> = answer
        .rows
        .iter()
        .filter(|r| r.matched_on != Some("suggestion") && r.kind != "proposal")
        .map(|r| r.id.clone())
        .collect();
    for item in &pending {
        let refs = named_refs(&item.proposal);
        let hits_record = record_ids.iter().any(|id| names_id(&refs, id));
        if hits_record || matches_query(&item.proposal, query) {
            answer.rows.push(proposed_row(item));
        }
    }
}

/// Append pending claims whose call names or links the primary record of a
/// `kb context` answer, AFTER all records and never among them.
pub fn append_context(session: &Session<'_>, target: &str, answer: &mut Answer) {
    if answer.unknown.is_some() {
        return;
    }
    let Some(stores) = Stores::of(session.ws) else {
        return;
    };
    let pending = pending_light(&stores);
    if pending.is_empty() {
        return;
    }
    let primary_id = answer
        .rows
        .first()
        .map(|r| r.id.clone())
        .unwrap_or_else(|| target.to_owned());
    for item in &pending {
        let refs = named_refs(&item.proposal);
        if names_id(&refs, &primary_id) || names_id(&refs, target) {
            answer.rows.push(proposed_row(item));
        }
    }
}
