//! Asset, relationship and run-manifest JSON, and other JSON documents.
use super::{cite, reference, typed};
use crate::layout::{
    Kind, canonical_link_filename, parse_link_filename, record_identity_valid, stem,
};
use crate::model::{Facts, Record, Reference};
use serde_json::{Map, Value};

fn object(text: &str) -> Result<Map<String, Value>, String> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err("JSON is not an object".into()),
        Err(error) => Err(format!("invalid JSON: {error}")),
    }
}

fn text(map: &Map<String, Value>, key: &str) -> Option<String> {
    match map.get(key)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn strings(map: &Map<String, Value>, key: &str) -> Vec<String> {
    match map.get(key) {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| match item {
                Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
                _ => None,
            })
            .collect(),
        Some(Value::String(s)) if !s.trim().is_empty() => vec![s.trim().to_owned()],
        _ => Vec::new(),
    }
}

/// The 1-based line of the first `"key"` in the raw text, or 1.
pub fn line_of(raw: &str, key: &str) -> u32 {
    let needle = format!("\"{key}\"");
    raw.lines()
        .position(|line| line.contains(&needle))
        .and_then(|index| index.checked_add(1))
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(1)
}

pub fn parse(path: &str, kind: Kind, raw: &str) -> Result<Facts, String> {
    let map = object(raw)?;
    match kind {
        Kind::Asset => asset(path, raw, map),
        Kind::Relationship => relationship(path, raw, map),
        Kind::Run
        | Kind::Dossier
        | Kind::Proposal
        | Kind::Ticket
        | Kind::Investigation
        | Kind::Signature
        | Kind::Runbook
        | Kind::Checkpoint
        | Kind::Correction
        | Kind::Project
        | Kind::ProjectLog
        | Kind::Evidence
        | Kind::Provenance
        | Kind::Doc => run(path, raw, map),
    }
}

/// Any other JSON file: scanned as a document; it need not be an object.
pub fn document(path: &str, raw: &str) -> Result<Facts, String> {
    let value =
        serde_json::from_str::<Value>(raw).map_err(|error| format!("invalid JSON: {error}"))?;
    let mut facts = Facts::default();
    if let Value::Object(map) = value
        && is_artifacts(path, &map)
    {
        facts.citations = artifact_citations(raw, &map);
    }
    Ok(facts)
}

/// A run's artifacts file (`runs/<run>/artifacts/<name>.json`, schema
/// `writfold-artifacts/1`): its `tokens` are citations like any other
/// (#328), so `stale` judges them and the read verbs show their verdicts.
fn is_artifacts(path: &str, map: &Map<String, Value>) -> bool {
    let under_artifacts = crate::layout::split_run_path(path).is_some_and(|rp| {
        rp.rest
            .strip_prefix("artifacts/")
            .is_some_and(|name| !name.is_empty() && !name.contains('/'))
    });
    under_artifacts && text(map, "schema").as_deref() == Some("writfold-artifacts/1")
}

/// Each token of `tokens`, at the line of its list item (the writer puts
/// one item per line; a file on one line gives line 1 for each).
fn artifact_citations(raw: &str, map: &Map<String, Value>) -> Vec<crate::model::Citation> {
    let start = line_of(raw, "tokens");
    let lines: Vec<u32> = raw
        .lines()
        .enumerate()
        .skip(usize::try_from(start).unwrap_or(usize::MAX))
        .filter(|(_, line)| line.trim_start().starts_with('"'))
        .filter_map(|(index, _)| index.checked_add(1).and_then(|n| u32::try_from(n).ok()))
        .collect();
    strings(map, "tokens")
        .iter()
        .enumerate()
        .flat_map(|(index, token)| {
            let line = lines.get(index).copied().unwrap_or(start);
            cite::tokens(token).into_iter().map(move |mut c| {
                c.line = line;
                c
            })
        })
        .collect()
}

fn asset(path: &str, raw: &str, map: Map<String, Value>) -> Result<Facts, String> {
    let id = text(&map, "id").ok_or("asset has no id")?;
    let expected = Kind::Asset.path_id(path);
    if !record_identity_valid(expected.as_deref(), &id) {
        return Err(match expected {
            Some(path_id) => format!(
                "asset id {id:?} disagrees with path id {path_id:?} (expected inventory/assets/{id}.json)"
            ),
            None => format!("asset path {path:?} has no record id"),
        });
    }
    let mut facts = Facts::default();
    let line = line_of(raw, "lifecycle");
    for project in strings(&map, "projects") {
        let token = typed("project:", &project);
        facts
            .references
            .push(reference(&id, "project", token, line_of(raw, "projects")));
    }
    for alias in strings(&map, "aliases") {
        facts.aliases.push((alias, "alias"));
    }
    if let Some(locator) = text(&map, "locator") {
        facts.aliases.push((locator, "locator"));
    }
    facts.record = Some(Record {
        kind: Some(Kind::Asset),
        line,
        title: text(&map, "name"),
        status: text(&map, "lifecycle"),
        project: strings(&map, "projects").into_iter().next(),
        created: text(&map, "created"),
        updated: text(&map, "verified_at"),
        summary: text(&map, "notes"),
        extra: Value::Object(map).to_string(),
        id,
    });
    Ok(facts)
}

fn relationship(path: &str, raw: &str, map: Map<String, Value>) -> Result<Facts, String> {
    let (Some(rel), Some(from), Some(to)) =
        (text(&map, "type"), text(&map, "from"), text(&map, "to"))
    else {
        return Err("relationship needs type, from and to".into());
    };
    let filename = path.rsplit('/').next().unwrap_or(path);
    let expected = canonical_link_filename(&rel, &from, &to)
        .ok_or_else(|| "relationship needs non-empty type, from and to".to_owned())?;
    let parsed = parse_link_filename(filename);
    let agrees = parsed.as_ref().is_some_and(|(k, s, d)| {
        writfold_core::records::agrees(k.as_bytes(), rel.as_bytes())
            && writfold_core::records::agrees(s.as_bytes(), from.as_bytes())
            && writfold_core::records::agrees(d.as_bytes(), to.as_bytes())
    });
    if !writfold_core::records::valid_record(parsed.is_some(), agrees, true) {
        return Err(format!(
            "relationship filename {filename:?} disagrees with content triple ({rel}, {from}, {to}); expected {expected}"
        ));
    }
    let id = format!("rel:{}", stem(path));
    let status = text(&map, "status").unwrap_or_else(|| "explicit".into());
    let mut facts = Facts::default();
    let evidence_line = line_of(raw, "evidence");
    for item in strings(&map, "evidence") {
        if let Some(citation) = cite::locator(&item, evidence_line) {
            facts.citations.push(citation);
        }
    }
    facts.references.push(Reference {
        line: line_of(raw, "to"),
        src: from.clone(),
        rel: rel.clone(),
        token: to.clone(),
        origin: "authored",
        status: status.clone(),
        cite: None,
    });
    facts.record = Some(Record {
        id,
        kind: Some(Kind::Relationship),
        line: line_of(raw, "type"),
        title: Some(format!("{from} {rel} {to}")),
        status: Some(status),
        extra: Value::Object(map).to_string(),
        ..Record::default()
    });
    Ok(facts)
}

fn run(path: &str, raw: &str, map: Map<String, Value>) -> Result<Facts, String> {
    let directory = crate::layout::split_run_path(path).map_or("", |rp| rp.id);
    let id = text(&map, "run_id").unwrap_or_else(|| directory.to_owned());
    let mut facts = Facts::default();
    let project = text(&map, "project");
    if let Some(project) = &project {
        let token = typed("project:", project);
        facts
            .references
            .push(reference(&id, "project", token, line_of(raw, "project")));
    }
    facts.record = Some(Record {
        kind: Some(Kind::Run),
        line: line_of(raw, "state"),
        title: text(&map, "task"),
        status: text(&map, "state"),
        project,
        created: text(&map, "created"),
        extra: Value::Object(map).to_string(),
        id,
        ..Record::default()
    });
    Ok(facts)
}
