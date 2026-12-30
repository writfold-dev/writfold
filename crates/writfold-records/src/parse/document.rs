//! Markdown records: front matter read with the `writfold-sources` codec.
use super::{cite, field_line, first_heading, list, reference, ticket, typed};
use crate::layout::{Kind, record_identity_valid, stem};
use crate::model::{Facts, Record};
use serde_json::{Map, Value};
use writfold_sources::frontmatter::parse_frontmatter;

/// How a list item becomes a reference token.
#[derive(Clone, Copy)]
enum Target {
    Raw,
    Prefixed(&'static str),
    Ticket,
}

/// Front-matter list fields that are references: field, relation, target.
fn links(kind: Kind) -> &'static [(&'static str, &'static str, Target)] {
    const PROJECT: Target = Target::Prefixed("project:");
    match kind {
        Kind::Proposal => &[
            ("references", "references", Target::Raw),
            ("landed", "landed", Target::Raw),
            ("target", "target", Target::Raw),
            ("project", "project", PROJECT),
            (
                "superseded_by",
                "superseded-by",
                Target::Prefixed("proposal/"),
            ),
        ],
        Kind::Ticket => &[
            ("assets", "concerns", Target::Raw),
            ("prs", "pr", Target::Raw),
            ("promoted_to", "promoted-to", PROJECT),
        ],
        Kind::Investigation => &[
            ("tickets", "ticket", Target::Ticket),
            ("alerts", "alert", Target::Raw),
            ("assets", "concerns", Target::Raw),
            ("signatures", "signature", Target::Prefixed("sig:")),
            ("spawned", "spawned", Target::Raw),
            ("follow_ups", "follow-up", Target::Raw),
            ("promoted_to", "promoted-to", PROJECT),
        ],
        Kind::Signature => &[
            ("assets", "concerns", Target::Raw),
            ("fix", "fix", Target::Raw),
        ],
        Kind::Runbook => &[
            ("assets", "concerns", Target::Raw),
            ("alerts", "alert", Target::Raw),
        ],
        Kind::Asset
        | Kind::Relationship
        | Kind::Dossier
        | Kind::Run
        | Kind::Checkpoint
        | Kind::Correction
        | Kind::Project
        | Kind::ProjectLog
        | Kind::Evidence
        | Kind::Provenance
        | Kind::Doc => &[],
    }
}

/// The record identity of a document and its aliases, or why it has none.
fn identity(
    path: &str,
    kind: Kind,
    get: &dyn Fn(&str) -> Option<String>,
) -> Result<(String, Vec<String>), String> {
    let parts: Vec<&str> = path.split('/').collect();
    let name = stem(path).to_owned();
    Ok(match kind {
        Kind::Proposal => {
            let id = get("id").ok_or("decision has no id")?;
            let full = format!("proposal/{id}");
            let expected = Kind::Proposal.path_id(path);
            if !record_identity_valid(expected.as_deref(), &full) {
                return Err(match expected {
                    Some(path_id) => {
                        format!("proposal id {full:?} disagrees with path id {path_id:?}")
                    }
                    None => format!("proposal path {path:?} has no record id"),
                });
            }
            (full, vec![id])
        }
        Kind::Ticket => {
            let raw = get("ticket").ok_or("ticket record has no ticket")?;
            let full = ticket(&raw).ok_or(format!("unrecognised ticket {raw:?}"))?;
            let expected = Kind::Ticket.path_id(path);
            if !record_identity_valid(expected.as_deref(), &full) {
                return Err(match expected {
                    Some(path_id) => {
                        format!("ticket {full:?} disagrees with path id {path_id:?}")
                    }
                    None => format!("ticket path {path:?} does not begin with a ticket id"),
                });
            }
            (full, Vec::new())
        }
        Kind::Investigation => {
            let expected = Kind::Investigation.path_id(path);
            let id = get("id").unwrap_or_else(|| {
                parts
                    .len()
                    .checked_sub(1)
                    .and_then(|end| parts.get(1..end))
                    .unwrap_or_default()
                    .join("/")
            });
            let full = format!("inv:{id}");
            if !record_identity_valid(expected.as_deref(), &full) {
                return Err(match expected {
                    Some(path_id) => {
                        format!("investigation id {full:?} disagrees with path id {path_id:?}")
                    }
                    None => format!("investigation path {path:?} has no record id"),
                });
            }
            (full, vec![id])
        }
        Kind::Signature => (format!("sig:{name}"), vec![name]),
        Kind::Runbook => {
            let area = parts.get(1).copied().ok_or("runbook path has no area")?;
            (format!("runbook:{area}/{name}"), Vec::new())
        }
        Kind::Dossier => (format!("dossier:{name}"), Vec::new()),
        Kind::Correction => (format!("correction:{name}"), Vec::new()),
        Kind::Project => {
            let proj = parts.first().copied().ok_or("project path is empty")?;
            (format!("project:{proj}"), vec![proj.to_owned()])
        }
        Kind::Evidence => {
            let proj = parts.first().copied().ok_or("evidence path is empty")?;
            (format!("ev:{proj}/{name}"), Vec::new())
        }
        Kind::Asset
        | Kind::Relationship
        | Kind::Run
        | Kind::Checkpoint
        | Kind::ProjectLog
        | Kind::Provenance
        | Kind::Doc => return Err(String::new()),
    })
}

/// The `aliases` front-matter list: each one-line, non-empty name once.
pub fn authored_aliases(value: Option<String>) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = Vec::new();
    for alias in value.map(|v| list(&v)).unwrap_or_default() {
        let alias = alias.trim().to_owned();
        if !alias.is_empty() && !out.iter().any(|(a, _)| *a == alias) {
            out.push((alias, "alias"));
        }
    }
    out
}

fn project_of(path: &str, kind: Kind, get: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    match kind {
        Kind::Project | Kind::Evidence => path.split('/').next().map(str::to_owned),
        Kind::Ticket | Kind::Investigation => get("promoted_to"),
        Kind::Asset
        | Kind::Relationship
        | Kind::Dossier
        | Kind::Proposal
        | Kind::Signature
        | Kind::Runbook
        | Kind::Run
        | Kind::Checkpoint
        | Kind::Correction
        | Kind::ProjectLog
        | Kind::Provenance
        | Kind::Doc => get("project"),
    }
}

pub fn parse(path: &str, kind: Kind, text: &str) -> Result<Facts, String> {
    let entries: Vec<(String, String)> = match parse_frontmatter(text) {
        Ok(block) => block
            .entries()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        Err(error) if kind.needs_identity() => return Err(error.message().to_owned()),
        Err(_) => Vec::new(),
    };
    let get = |key: &str| {
        entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim().to_owned())
            .filter(|v| !v.is_empty() && v != "null")
    };
    let mut facts = Facts::default();
    if !kind.needs_identity() {
        return Ok(facts);
    }
    // `aliases`, on every Markdown record (#41): what people call it, which
    // the `exact`, `normalized` and `prefix` tiers then answer.
    let authored = authored_aliases(get("aliases"));
    let (id, aliases) = identity(path, kind, &get)?;
    facts.aliases = aliases.into_iter().map(|alias| (alias, "id")).collect();
    facts
        .aliases
        .extend(authored.into_iter().filter(|(a, _)| *a != id));
    for (field, rel, target) in links(kind) {
        let line = field_line(text, field);
        for item in get(field).map(|v| list(&v)).unwrap_or_default() {
            if *field == "fix"
                && let Some(citation) = cite::locator(&item, line)
            {
                facts.citations.push(citation);
                continue;
            }
            let token = match target {
                Target::Raw => Some(item),
                Target::Prefixed(prefix) => Some(typed(prefix, &item)),
                Target::Ticket => ticket(&item).or(Some(item)),
            };
            facts
                .references
                .extend(token.map(|t| reference(&id, rel, t, line)));
        }
    }
    if kind == Kind::Dossier {
        facts
            .references
            .push(reference(&id, "dossier-of", stem(path).to_owned(), 1));
    }
    let status_key = if kind == Kind::Project {
        "phase"
    } else {
        "status"
    };
    let project = project_of(path, kind, &get);
    let mut extra = Map::new();
    for (key, value) in &entries {
        extra.insert(key.clone(), Value::String(value.clone()));
    }
    facts.record = Some(Record {
        id,
        kind: Some(kind),
        line: field_line(text, status_key),
        title: get("title").or_else(|| first_heading(text)),
        status: get(status_key),
        project,
        created: get("created"),
        updated: get("updated"),
        summary: get("summary").or_else(|| get("impact_summary")),
        extra: Value::Object(extra).to_string(),
    });
    Ok(facts)
}
