//! `status <id> --set STATE [--by WHO] [--superseded-by ID] [--commit
//! REPO@SHA] [--evidence REF] [--note TEXT]`: one front-matter change (and
//! `updated`), re-checked against the bytes read. Tickets and
//! investigations change `status`; decisions follow their lifecycle
//! ([`super::decide`]) and get a decision-log line; a run is opened or
//! closed in its Writfold sidecar, never in the manifest.
use super::json::{Json, object};
use super::record::TICKET_STATES;
use super::{Op, Plan, atomic::digest, one_line};
use crate::error::{KbError, Result};
use crate::index::query::{self, Rec, Resolved};
use crate::runs::{self, SIDECAR};
use crate::session::Session;
use crate::time;
use std::path::{Path, PathBuf};
use writfold_sources::documents::{MarkdownDocument, parse_document};

#[derive(Clone, Debug, Default)]
pub struct SetStatus {
    pub target: String,
    pub state: String,
    pub by: Option<String>,
    pub superseded_by: Option<String>,
    pub note: Option<String>,
    /// `--set applied`: `<repo>@<sha>` of the commit that landed it.
    pub commit: Option<String>,
    /// `--set verified`: a gate receipt of the run, or `gate:<id>`.
    pub evidence: Option<String>,
    /// `--set verified`: the run whose receipts count (else the current run).
    pub run: Option<String>,
    /// `--set verified`: the subject repository (else the working directory).
    pub repo: Option<PathBuf>,
    /// `--set closed --incomplete --note TEXT` (#245): the way past a run
    /// policy's `close_requires`, on the record.
    pub incomplete: bool,
}

const INVESTIGATION_STATES: [&str; 3] = ["open", "monitoring", "abandoned"];

fn refused(text: String) -> KbError {
    KbError::Refused(text)
}

pub fn plan(session: &Session<'_>, s: &SetStatus, cwd: &Path) -> Result<Plan> {
    let rec = match query::resolve(&session.conn, &s.target)? {
        Resolved::One(rec) => *rec,
        Resolved::Many(found) => {
            let ids: Vec<&str> = found.iter().map(|r| r.id.as_str()).collect();
            return Err(refused(format!(
                "{:?} names {}; pass one ID",
                s.target,
                ids.join(", ")
            )));
        }
        Resolved::None => return Err(refused(format!("no record {:?} in the KB", s.target))),
    };
    let state = one_line("--set", &s.state)?;
    if rec.kind != "decision" && (s.commit.is_some() || s.evidence.is_some()) {
        return Err(KbError::Usage(
            "--commit and --evidence go with a decision's --set applied or verified".into(),
        ));
    }
    let mut notes = Vec::new();
    let op = match rec.kind.as_str() {
        "run" => {
            let note = s
                .note
                .as_deref()
                .map(|n| one_line("--note", n))
                .transpose()?;
            if s.incomplete && state != "closed" {
                return Err(KbError::Usage("--incomplete goes with --set closed".into()));
            }
            let over = if state == "closed" {
                let over =
                    super::close::decide(session, &rec, (s.incomplete, note.as_deref()), cwd)?;
                notes = crate::plan::closing_notes(session, &rec, note.is_some(), cwd);
                over
            } else {
                None
            };
            run(session, &rec, &state, (note.as_deref(), over.as_deref()))?
        }
        "ticket" if TICKET_STATES.contains(&state.as_str()) => fields(session, &rec, &state, &[])?,
        "investigation" if INVESTIGATION_STATES.contains(&state.as_str()) => {
            fields(session, &rec, &state, &[])?
        }
        "investigation" if state == "concluded" => {
            let (_, doc) = document(session, &rec)?;
            super::conclude::check(&rec.id, &rec.path, &doc)?;
            fields(session, &rec, &state, &[])?
        }
        "decision" => {
            let (text, doc) = document(session, &rec)?;
            super::decide::op(session, (&rec, &text, &doc), &state, s, cwd)?
        }
        "ticket" | "investigation" => {
            return Err(KbError::Usage(format!(
                "{state:?} is not a {} state",
                rec.kind
            )));
        }
        other => {
            return Err(refused(format!(
                "status --set does not write {other} records in v1"
            )));
        }
    };
    Ok(Plan {
        ops: vec![op],
        show: Some(rec.id.clone()),
        notes,
        current: None,
        verb: "status-set",
        args: vec![rec.id, state],
    })
}

fn document(session: &Session<'_>, rec: &Rec) -> Result<(String, MarkdownDocument)> {
    let text = session
        .text(&rec.path)
        .ok_or_else(|| refused(format!("{} cannot be read", rec.path)))?;
    let doc = parse_document(text.clone())
        .map_err(|e| refused(format!("{} does not parse: {e}", rec.path)))?;
    Ok((text, doc))
}

/// `status`, `updated` and any `extra` fields, in place.
fn fields(session: &Session<'_>, rec: &Rec, state: &str, extra: &[(&str, &str)]) -> Result<Op> {
    let (text, doc) = document(session, rec)?;
    let date = time::date(session.now);
    let mut changes: Vec<(&str, Option<&str>)> =
        vec![("status", Some(state)), ("updated", Some(&date))];
    changes.extend(extra.iter().map(|(k, v)| (*k, Some(*v))));
    let edited = doc
        .update_fields(&changes)
        .map_err(|e| KbError::Usage(format!("cannot edit {}: {e}", rec.path)))?;
    Ok(Op::Replace {
        path: rec.path.clone(),
        expected: digest(text.as_bytes()),
        bytes: edited.as_bytes().to_vec(),
    })
}

/// Open or close a run in its sidecar; closing writes the note given
/// (`closed_note`).
fn run(
    session: &Session<'_>,
    rec: &Rec,
    to: &str,
    (note, over): (Option<&str>, Option<&[String]>),
) -> Result<Op> {
    if !matches!(to, "open" | "closed") {
        return Err(KbError::Usage("a run is open or closed".into()));
    }
    let path = format!("{}/{SIDECAR}", runs::dir(rec));
    let stamp = time::stamp(session.now);
    let Some((text, map)) = runs::sidecar(session, rec) else {
        let mut fields = vec![
            ("schema", Json::Text("writfold-run/1".into())),
            ("run_id", Json::Text(rec.id.clone())),
            ("state", Json::Text(to.into())),
        ];
        if to == "closed" {
            fields.push(("closed", Json::Text(stamp)));
            fields.extend(note.map(|n| ("closed_note", Json::Text(n.into()))));
            if let Some(over) = over {
                fields.push(("closed_incomplete", Json::Bool(true)));
                fields.push(("closed_over", Json::List(over.to_vec())));
            }
        }
        return Ok(Op::Create {
            path,
            bytes: object(&fields).into_bytes(),
        });
    };
    // Every key the sidecar holds is kept (`key` among them, #244), except
    // the close stamp and note, which the new state decides.
    const FIRST: [&str; 7] = [
        "schema", "run_id", "state", "repo", "branch", "worktree", "base",
    ];
    let mut fields: Vec<(String, Json)> = Vec::new();
    let rest = map.keys().filter(|k| !FIRST.contains(&k.as_str()));
    for key in FIRST.iter().copied().chain(rest.map(String::as_str)) {
        if matches!(
            key,
            "closed" | "closed_note" | "closed_incomplete" | "closed_over"
        ) {
            continue;
        }
        let kept = match (key, map.get(key)) {
            ("state", _) => Json::Text(to.into()),
            (_, None) => continue,
            (_, Some(value)) => carried(value).ok_or_else(|| {
                KbError::Refused(format!(
                    "{path}: cannot keep the field {key} (not a string, integer or list of strings)"
                ))
            })?,
        };
        fields.push((key.to_owned(), kept));
    }
    if to == "closed" {
        fields.push(("closed".into(), Json::Text(stamp)));
        fields.extend(note.map(|n| ("closed_note".to_owned(), Json::Text(n.into()))));
        if let Some(over) = over {
            fields.push(("closed_incomplete".into(), Json::Bool(true)));
            fields.push(("closed_over".into(), Json::List(over.to_vec())));
        }
    }
    let borrowed: Vec<(&str, Json)> = fields
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    Ok(Op::Replace {
        path,
        expected: digest(text.as_bytes()),
        bytes: object(&borrowed).into_bytes(),
    })
}

/// A sidecar value as the writer can write it again.
fn carried(value: &serde_json::Value) -> Option<Json> {
    match value {
        serde_json::Value::String(s) => Some(Json::Text(s.clone())),
        serde_json::Value::Bool(b) => Some(Json::Bool(*b)),
        serde_json::Value::Number(n) => n.as_i64().map(Json::Int),
        serde_json::Value::Array(items) => items
            .iter()
            .map(|i| i.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .map(Json::List),
        _ => None,
    }
}
