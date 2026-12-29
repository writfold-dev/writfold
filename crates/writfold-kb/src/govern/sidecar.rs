//! A run's state change (`status RUN --set open|closed`): decided along law
//! T's edge ([`writfold_core::runs::way`] and [`writfold_core::life::change`],
//! #270, by [`super::close`] and [`super::reopen`]), then written in the
//! Writfold sidecar, never in the manifest. A close writes `closed`,
//! `closed_note` and, on the record, `closed_incomplete` and `closed_over`;
//! a reopen keeps them and writes `reopened`, `reopened_note` and
//! `reopened_by` (#271). A change to the state the run has writes nothing.
use super::close::{self, Verdict};
use super::reopen;
use crate::error::{KbError, Result};
use crate::index::query::Rec;
use crate::runs::{self, SIDECAR};
use crate::session::Session;
use crate::time;
use crate::write::json::{Json, object};
use crate::write::status::SetStatus;
use crate::write::{Op, atomic::digest, one_line};
use std::path::Path;

/// What the sidecar is to say of the change.
pub enum To<'a> {
    Closed {
        note: Option<&'a str>,
        /// What a close on the record was owed.
        over: Option<&'a [String]>,
    },
    Open {
        note: &'a str,
        by: Option<&'a str>,
    },
}

/// The ops (none when the run already has the state) and notes of
/// `status RUN --set open|closed`.
pub fn plan(
    session: &Session<'_>,
    rec: &Rec,
    s: &SetStatus,
    cwd: &Path,
) -> Result<(Vec<Op>, Vec<String>)> {
    let state = one_line("--set", &s.state)?;
    if !matches!(state.as_str(), "open" | "closed") {
        return Err(KbError::Usage("a run is open or closed".into()));
    }
    let note = s
        .note
        .as_deref()
        .map(|n| one_line("--note", n))
        .transpose()?;
    if s.incomplete && state != "closed" {
        return Err(KbError::Usage("--incomplete goes with --set closed".into()));
    }
    if runs::unreadable(session, rec) {
        return Err(KbError::Refused(format!(
            "run {} has a {SIDECAR} that cannot be read, so its state is unknown; mend or remove it",
            rec.id
        )));
    }
    let way = writfold_core::runs::way(
        runs::classify(&runs::state(session, rec)),
        runs::classify(&state),
    );
    let already = || Ok((Vec::new(), vec![format!("already {state}")]));
    if state == "closed" {
        let note = note.as_deref();
        let (verdict, guard) = close::guarded(session, rec, way, (s.incomplete, note), cwd)?;
        return match verdict {
            Verdict::Already => already(),
            Verdict::Clean => closing(session, rec, (note, None), cwd, guard),
            Verdict::OnRecord(over) => closing(session, rec, (note, Some(&over)), cwd, None),
        };
    }
    if reopen::decide(session, rec, way, note.as_deref())? == Verdict::Already {
        return already();
    }
    let by = s.by.as_deref().map(|b| one_line("--by", b)).transpose()?;
    let to = To::Open {
        note: note.as_deref().unwrap_or_default(),
        by: by.as_deref(),
    };
    let mut ops = Vec::new();
    if let Some(key) = key_of(session, rec) {
        ops.push(crate::runs::key::free(&key));
    }
    ops.push(write(session, rec, &to)?);
    Ok((ops, Vec::new()))
}

fn closing(
    session: &Session<'_>,
    rec: &Rec,
    (note, over): (Option<&str>, Option<&[String]>),
    cwd: &Path,
    guard: Option<Op>,
) -> Result<(Vec<Op>, Vec<String>)> {
    let notes = crate::plan::closing_notes(session, rec, note.is_some(), cwd);
    let op = write(session, rec, &To::Closed { note, over })?;
    Ok((guard.into_iter().chain([op]).collect(), notes))
}

/// The run's key, when its sidecar carries one.
fn key_of(session: &Session<'_>, rec: &Rec) -> Option<String> {
    let (_, map) = runs::sidecar(session, rec)?;
    Some(map.get("key")?.as_str()?.to_owned())
}

/// The sidecar after the change: created when the run has none, else
/// every key it holds kept (`key` among them, #244; keys an older binary
/// does not know too), except those the new state decides.
fn write(session: &Session<'_>, rec: &Rec, to: &To<'_>) -> Result<Op> {
    let path = format!("{}/{SIDECAR}", runs::dir(rec));
    let stamp = time::stamp(session.now);
    let word = match to {
        To::Closed { .. } => "closed",
        To::Open { .. } => "open",
    };
    let decided: &[&str] = match to {
        To::Closed { .. } => &[
            "closed",
            "closed_note",
            "closed_incomplete",
            "closed_over",
            "closed_author",
        ],
        To::Open { .. } => &[
            "reopened",
            "reopened_note",
            "reopened_by",
            "reopened_author",
        ],
    };
    let mut fields: Vec<(String, Json)> = Vec::new();
    let found = runs::sidecar(session, rec);
    if let Some((_, map)) = &found {
        // Every key the sidecar holds is kept, the first few in their order.
        const FIRST: [&str; 7] = [
            "schema", "run_id", "state", "repo", "branch", "worktree", "base",
        ];
        let rest = map.keys().filter(|k| !FIRST.contains(&k.as_str()));
        for key in FIRST.iter().copied().chain(rest.map(String::as_str)) {
            let kept = match (key, map.get(key)) {
                _ if decided.contains(&key) => continue,
                ("state", _) => Json::Text(word.into()),
                (_, None) => continue,
                (_, Some(value)) => carried(value).ok_or_else(|| {
                    KbError::Refused(format!(
                        "{path}: cannot keep the field {key} (not a string, integer or list of strings)"
                    ))
                })?,
            };
            fields.push((key.to_owned(), kept));
        }
    } else {
        fields.push(("schema".into(), Json::Text("writfold-run/1".into())));
        fields.push(("run_id".into(), Json::Text(rec.id.clone())));
        fields.push(("state".into(), Json::Text(word.into())));
    }
    let author_line = crate::author::Stamp::for_workspace(session.ws).format_line();
    fields.extend(stamped(to, stamp, author_line));
    let borrowed: Vec<(&str, Json)> = fields
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    let bytes = object(&borrowed).into_bytes();
    Ok(match found {
        Some((text, _)) => Op::Replace {
            path,
            expected: digest(text.as_bytes()),
            bytes,
        },
        None => Op::Create { path, bytes },
    })
}

/// The keys a change writes anew.
fn stamped(to: &To<'_>, stamp: String, author_line: String) -> Vec<(String, Json)> {
    let text = |s: &str| Json::Text(s.to_owned());
    match to {
        To::Closed { note, over } => {
            let mut out = vec![
                ("closed".to_owned(), Json::Text(stamp)),
                ("closed_author".to_owned(), Json::Text(author_line)),
            ];
            out.extend(note.map(|n| ("closed_note".to_owned(), text(n))));
            if let Some(over) = over {
                out.push(("closed_incomplete".into(), Json::Bool(true)));
                out.push(("closed_over".into(), Json::List(over.to_vec())));
            }
            out
        }
        To::Open { note, by } => {
            let mut out = vec![
                ("reopened".to_owned(), Json::Text(stamp)),
                ("reopened_note".to_owned(), text(note)),
                ("reopened_author".to_owned(), Json::Text(author_line)),
            ];
            out.extend(by.map(|b| ("reopened_by".to_owned(), text(b))));
            out
        }
    }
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
