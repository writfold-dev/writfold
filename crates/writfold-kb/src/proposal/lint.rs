//! `kb lint` checks for tracked proposal files in `.writfold/proposals/` (#1780).
//!
//! Refuses any claim file with:
//! - an invalid filename or malformed JSON
//! - an unknown schema, unknown field (e.g. prompt, host, env, cwd), or mismatched ID/digest
//! - a path outside the KB (absolute path, `~/`, `file://`, Windows drive, or `..` traversal)
use super::records::{ACT_SCHEMA, ActRecord, SETTLED_SCHEMA, Settlement, valid_suffix};
use super::{SCHEMA, TRACKED_DIR, codec, digest, valid_id};
use crate::defs::Sink;
use serde_json::{Map, Value};
use std::path::Path;
use writfold_sources::diag::Report;

/// Check every non-dot file under `<kb>/.writfold/proposals/`.
pub fn check(kb: &Path) -> Report {
    let dir = kb.join(TRACKED_DIR);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Report::default();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    let mut report = Report::default();
    for name in names {
        let shown = format!("{TRACKED_DIR}/{name}");
        let path = dir.join(&name);
        let text = match crate::files::text(&path) {
            Ok(t) => t,
            Err(e) => {
                let mut sink = Sink::new(&shown, "");
                sink.error("proposal.read", None, format!("cannot read: {e}"));
                report.extend(sink.report());
                continue;
            }
        };
        report.extend(check_file(&name, &shown, &text));
    }
    report
}

fn check_file(name: &str, shown: &str, text: &str) -> Report {
    let mut sink = Sink::new(shown, text);
    let Some(stem) = name.strip_suffix(".json") else {
        sink.error(
            "proposal.name",
            None,
            "file in .writfold/proposals/ must end in .json".into(),
        );
        return sink.report();
    };
    let val: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            sink.error("proposal.json", None, format!("invalid JSON: {e}"));
            return sink.report();
        }
    };
    let Some(obj) = val.as_object() else {
        sink.error(
            "proposal.form",
            None,
            "proposal file must be a JSON object".into(),
        );
        return sink.report();
    };
    if let Some((id, suf)) = stem.split_once(".by-") {
        if !valid_id(id) || !valid_suffix(suf) {
            sink.error("proposal.name", None, "invalid act filename".into());
        } else {
            check_act(obj, id, &mut sink);
        }
    } else if let Some((id, suf)) = stem.split_once(".settled-") {
        if !valid_id(id) || !valid_suffix(suf) {
            sink.error("proposal.name", None, "invalid settlement filename".into());
        } else {
            check_settled(obj, id, &mut sink);
        }
    } else if valid_id(stem) {
        check_call(obj, stem, false, &mut sink);
    } else if let Some((id, rest)) = stem.split_once('-')
        && valid_id(id)
        && !rest.is_empty()
    {
        check_call(obj, id, true, &mut sink);
    } else {
        sink.error(
            "proposal.name",
            None,
            "unexpected filename in .writfold/proposals/".into(),
        );
    }
    sink.report()
}

fn check_keys(obj: &Map<String, Value>, allowed: &[&str], sink: &mut Sink<'_>) {
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            sink.error(
                "proposal.field",
                None,
                format!("field {key:?} is not of the proposal form"),
            );
        }
    }
}

fn check_call(obj: &Map<String, Value>, id: &str, legacy: bool, sink: &mut Sink<'_>) {
    let allowed: &[&str] = if legacy {
        &["schema", "id", "kind", "args", "session", "run", "created"]
    } else {
        &["schema", "id", "kind", "args"]
    };
    check_keys(obj, allowed, sink);
    if obj.get("schema").and_then(Value::as_str) != Some(SCHEMA) {
        sink.error(
            "proposal.schema",
            None,
            format!("schema must be {SCHEMA:?}"),
        );
    }
    if obj.get("id").and_then(Value::as_str) != Some(id) {
        sink.error("proposal.id", None, "id does not match filename".into());
    }
    let Some(kind) = obj.get("kind").and_then(Value::as_str) else {
        sink.error("proposal.kind", None, "missing kind".into());
        return;
    };
    let Some(arg_keys) = codec::allowed_keys(kind) else {
        sink.error(
            "proposal.kind",
            None,
            format!("kind {kind:?} is not a tracked proposal kind"),
        );
        return;
    };
    let Some(args) = obj.get("args").and_then(Value::as_object) else {
        sink.error("proposal.args", None, "args must be a JSON object".into());
        return;
    };
    check_keys(args, arg_keys, sink);
    if digest(kind, args) != id {
        sink.error(
            "proposal.digest",
            None,
            "id does not match call digest".into(),
        );
    }
    if kind == super::flow::KIND {
        let flow = args.get("flow").and_then(Value::as_str).unwrap_or_default();
        let path = args.get("path").and_then(Value::as_str).unwrap_or_default();
        let content = args
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if path != format!("{}/{flow}.toml", super::flow::FLOW_DIR) {
            sink.error(
                "proposal.call",
                None,
                format!("flow proposal path {path:?} does not match flow {flow:?}"),
            );
        } else if let Err(e) = super::flow::validate_flow_toml(flow, content, path) {
            sink.error("proposal.call", None, format!("invalid flow proposal: {e}"));
        }
    } else if let Err(e) = codec::decode(kind, args) {
        sink.error("proposal.call", None, format!("invalid call: {e}"));
    }
    for (key, val) in args {
        check_arg_value(key, val, sink);
    }
}

fn check_arg_value(key: &str, val: &Value, sink: &mut Sink<'_>) {
    match val {
        Value::String(s) => check_no_external_path(key, s, sink),
        Value::Array(items) => {
            for item in items {
                match item.as_str() {
                    Some(s) => check_no_external_path(key, s, sink),
                    None => {
                        sink.error(
                            "proposal.arg",
                            None,
                            format!("arg {key:?} array must hold strings only"),
                        );
                    }
                }
            }
        }
        _ => {
            sink.error(
                "proposal.arg",
                None,
                format!("arg {key:?} must be a string or string list"),
            );
        }
    }
}

fn check_act(obj: &Map<String, Value>, id: &str, sink: &mut Sink<'_>) {
    check_keys(
        obj,
        &["schema", "id", "author", "session", "run", "created"],
        sink,
    );
    if obj.get("schema").and_then(Value::as_str) != Some(ACT_SCHEMA) {
        sink.error(
            "proposal.schema",
            None,
            format!("schema must be {ACT_SCHEMA:?}"),
        );
    }
    match ActRecord::from_json(&Value::Object(obj.clone())) {
        Some(act) if act.id == id => {
            if let Some(s) = &act.session
                && !crate::draft::valid_session(s)
            {
                sink.error("proposal.session", None, "invalid session ID".into());
            }
        }
        _ => {
            sink.error("proposal.form", None, "invalid proposal act record".into());
        }
    }
}

fn check_settled(obj: &Map<String, Value>, id: &str, sink: &mut Sink<'_>) {
    check_keys(
        obj,
        &[
            "schema",
            "id",
            "outcome",
            "record_path",
            "author",
            "session",
            "created",
        ],
        sink,
    );
    if obj.get("schema").and_then(Value::as_str) != Some(SETTLED_SCHEMA) {
        sink.error(
            "proposal.schema",
            None,
            format!("schema must be {SETTLED_SCHEMA:?}"),
        );
    }
    match Settlement::from_json(&Value::Object(obj.clone())) {
        Some(s) if s.id == id => {
            if let Some(path) = &s.record_path
                && is_external_path_token(path)
            {
                sink.error(
                    "proposal.path",
                    None,
                    format!("record_path {path:?} lies outside the KB"),
                );
            }
        }
        _ => {
            sink.error(
                "proposal.form",
                None,
                "invalid proposal settlement record".into(),
            );
        }
    }
}

fn check_no_external_path(key: &str, text: &str, sink: &mut Sink<'_>) {
    for token in text.split_whitespace() {
        let trimmed = token
            .trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '"' | '\'' | ',' | ';'));
        if is_external_path_token(trimmed) {
            sink.error(
                "proposal.path",
                None,
                format!("arg {key:?} holds a path outside the KB ({trimmed:?})"),
            );
        }
    }
}

/// True when `token` looks like an absolute path, home path, `file://` URL,
/// Windows drive path, or parent-directory traversal (`..`).
fn is_external_path_token(token: &str) -> bool {
    if token.is_empty() || token.starts_with("http://") || token.starts_with("https://") {
        return false;
    }
    if token.starts_with('/')
        || token.starts_with("~/")
        || token.starts_with("file://")
        || token.starts_with('\\')
    {
        return true;
    }
    let bytes = token.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    token.split(['/', '\\']).any(|seg| seg == "..")
}
