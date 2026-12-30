//! Pure decoder, encoder, and `PATH:LINE` parser for `writfold-provenance/1`
//! commit-seal provenance records (#1405, RFC `2026-12-30-why-path-line`).
//!
//! No IO, no clock, no database. Storage lives beside run records at
//! `runs/<YYYY-MM>/<run>/provenance/<commit>.json` (or legacy
//! `runs/<run>/provenance/<commit>.json`).
use serde_json::{Map, Value, json};

pub const SCHEMA: &str = "writfold-provenance/1";
/// Maximum hunks kept in one provenance record before truncation.
pub const MAX_HUNKS: usize = 512;
/// Maximum serialized byte size of one provenance record before truncation.
pub const MAX_BYTES: usize = 262_144;

/// Attribution class of a recorded hunk.
pub const ATTRIBUTED: &str = "attributed";
pub const UNATTRIBUTED: &str = "unattributed";

/// One session call that wrote to a hunk's path before the commit seal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CallRef {
    pub session: String,
    pub call: u64,
    pub agent: String,
}

/// One changed hunk recorded at commit seal time.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProvenanceHunk {
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub digest: String,
    /// `"attributed"` or `"unattributed"`.
    pub attribution: String,
    pub calls: Vec<CallRef>,
    pub note: Option<String>,
}

/// One commit-seal provenance record (or commit-stand-in hop record).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProvenanceRecord {
    pub commit: String,
    pub repo: Option<String>,
    pub run: Option<String>,
    pub step: Option<String>,
    pub session: Option<String>,
    /// Earlier commit SHA this commit stands in for after rewritten history.
    pub stands_for: Option<String>,
    pub truncated: bool,
    pub hunks: Vec<ProvenanceHunk>,
}

fn opt_str(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn req_str(map: &Map<String, Value>, key: &str) -> Result<String, String> {
    opt_str(map, key).ok_or_else(|| format!("provenance record missing {key}"))
}

fn parse_call(value: &Value) -> Result<CallRef, String> {
    let map = value
        .as_object()
        .ok_or_else(|| "provenance call entry is not an object".to_owned())?;
    let session = req_str(map, "session")?;
    let call = map
        .get("call")
        .and_then(Value::as_u64)
        .ok_or_else(|| "provenance call entry missing numeric call".to_owned())?;
    let agent = opt_str(map, "agent").unwrap_or_else(|| "main".to_owned());
    Ok(CallRef {
        session,
        call,
        agent,
    })
}

fn parse_hunk(value: &Value) -> Result<ProvenanceHunk, String> {
    let map = value
        .as_object()
        .ok_or_else(|| "provenance hunk is not an object".to_owned())?;
    let path = req_str(map, "path")?;
    let start_line = map
        .get("start_line")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| "provenance hunk missing start_line".to_owned())?;
    let end_line = map
        .get("end_line")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| "provenance hunk missing end_line".to_owned())?;
    let digest = opt_str(map, "digest").unwrap_or_default();
    let attribution = opt_str(map, "attribution").unwrap_or_else(|| UNATTRIBUTED.to_owned());
    let calls = match map.get("calls") {
        Some(Value::Array(items)) => items
            .iter()
            .map(parse_call)
            .collect::<Result<Vec<_>, _>>()?,
        None | Some(Value::Null) => Vec::new(),
        _ => return Err("provenance hunk calls is not an array".to_owned()),
    };
    let note = opt_str(map, "note");
    Ok(ProvenanceHunk {
        path,
        start_line,
        end_line,
        digest,
        attribution,
        calls,
        note,
    })
}

/// Decode one `writfold-provenance/1` JSON document.
pub fn parse(raw: &str) -> Result<ProvenanceRecord, String> {
    let value: Value =
        serde_json::from_str(raw).map_err(|e| format!("invalid provenance JSON: {e}"))?;
    let map = value
        .as_object()
        .ok_or_else(|| "provenance record is not a JSON object".to_owned())?;
    let schema = req_str(map, "schema")?;
    if schema != SCHEMA {
        return Err(format!(
            "unsupported provenance schema {schema:?} (expected {SCHEMA:?})"
        ));
    }
    let commit = req_str(map, "commit")?;
    let hunks = match map.get("hunks") {
        Some(Value::Array(items)) => items
            .iter()
            .map(parse_hunk)
            .collect::<Result<Vec<_>, _>>()?,
        None | Some(Value::Null) => Vec::new(),
        _ => return Err("provenance hunks is not an array".to_owned()),
    };
    Ok(ProvenanceRecord {
        commit,
        repo: opt_str(map, "repo"),
        run: opt_str(map, "run"),
        step: opt_str(map, "step"),
        session: opt_str(map, "session"),
        stands_for: opt_str(map, "stands_for"),
        truncated: map
            .get("truncated")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        hunks,
    })
}

/// Encode `calls` as a JSON array string for SQLite storage.
pub fn encode_calls(calls: &[CallRef]) -> String {
    let list: Vec<Value> = calls
        .iter()
        .map(|c| json!({ "session": c.session, "call": c.call, "agent": c.agent }))
        .collect();
    Value::Array(list).to_string()
}

/// Decode `calls` from its stored JSON array string.
pub fn decode_calls(raw: &str) -> Vec<CallRef> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| parse_call(item).ok())
        .collect()
}

fn hunk_value(h: &ProvenanceHunk) -> Value {
    let calls: Vec<Value> = h
        .calls
        .iter()
        .map(|c| json!({ "session": c.session, "call": c.call, "agent": c.agent }))
        .collect();
    json!({
        "path": h.path,
        "start_line": h.start_line,
        "end_line": h.end_line,
        "digest": h.digest,
        "attribution": h.attribution,
        "calls": calls,
        "note": h.note,
    })
}

fn render(rec: &ProvenanceRecord, hunks: &[Value], truncated: bool) -> String {
    let doc = json!({
        "schema": SCHEMA,
        "commit": rec.commit,
        "repo": rec.repo,
        "run": rec.run,
        "step": rec.step,
        "session": rec.session,
        "stands_for": rec.stands_for,
        "truncated": truncated,
        "hunks": hunks,
    });
    let mut out = serde_json::to_string_pretty(&doc).unwrap_or_else(|_| doc.to_string());
    out.push('\n');
    out
}

/// Encode a provenance record deterministically, enforcing [`MAX_HUNKS`] and
/// [`MAX_BYTES`] and setting `truncated = true` whenever capped.
pub fn encode(rec: &ProvenanceRecord) -> String {
    let mut truncated = rec.truncated || rec.hunks.len() > MAX_HUNKS;
    let mut hunks: Vec<Value> = rec.hunks.iter().take(MAX_HUNKS).map(hunk_value).collect();
    let mut out = render(rec, &hunks, truncated);
    while out.len() > MAX_BYTES && !hunks.is_empty() {
        truncated = true;
        let half = hunks.len().div_euclid(2);
        hunks.truncate(half);
        out = render(rec, &hunks, truncated);
    }
    out
}

const KB_PREFIXES: [&str; 10] = [
    "proposal/",
    "project:",
    "sig:",
    "inv:",
    "ev:",
    "dossier:",
    "runbook:",
    "correction:",
    "rel:",
    "doc:",
];

/// Parse `PATH:LINE` for `kb why PATH:LINE` (#1405). Returns `None` for
/// ordinary decision IDs/text, KB-prefixed IDs, zero lines, or inputs with
/// whitespace.
pub fn parse_path_line(input: &str) -> Option<(&str, u32)> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    if KB_PREFIXES.iter().any(|p| trimmed.starts_with(p)) {
        return None;
    }
    let (path, line_str) = trimmed.rsplit_once(':')?;
    if path.is_empty() || line_str.is_empty() || !line_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let line = line_str.parse::<u32>().ok()?;
    (line >= 1).then_some((path, line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_truncation_cap() {
        let rec = ProvenanceRecord {
            commit: "a".repeat(40),
            repo: Some("demo".into()),
            run: Some("run-20261230T000000Z-123456".into()),
            step: Some("s1".into()),
            session: Some("sess-1".into()),
            stands_for: None,
            truncated: false,
            hunks: vec![ProvenanceHunk {
                path: "src/main.rs".into(),
                start_line: 10,
                end_line: 14,
                digest: "sha256:abcd".into(),
                attribution: ATTRIBUTED.into(),
                calls: vec![CallRef {
                    session: "sess-1".into(),
                    call: 3,
                    agent: "main".into(),
                }],
                note: None,
            }],
        };
        let encoded = encode(&rec);
        let decoded = parse(&encoded).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(decoded, rec);

        // Exceeding MAX_HUNKS sets truncated = true and caps at MAX_HUNKS.
        let big = ProvenanceRecord {
            hunks: (0..MAX_HUNKS + 10)
                .map(|i| ProvenanceHunk {
                    path: format!("src/f{i}.rs"),
                    start_line: 1,
                    end_line: 1,
                    digest: "sha256:00".into(),
                    attribution: UNATTRIBUTED.into(),
                    calls: Vec::new(),
                    note: Some("person or unseen command".into()),
                })
                .collect(),
            ..rec
        };
        let big_dec = parse(&encode(&big)).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(big_dec.truncated);
        assert!(big_dec.hunks.len() <= MAX_HUNKS);
    }

    #[test]
    fn parse_path_line_distinguishes_code_lines_from_kb_ids() {
        assert_eq!(parse_path_line("src/lib.rs:42"), Some(("src/lib.rs", 42)));
        assert_eq!(parse_path_line("a/b/c.py:1"), Some(("a/b/c.py", 1)));
        assert_eq!(parse_path_line("src/lib.rs:0"), None);
        assert_eq!(parse_path_line("proposal/adr/001"), None);
        assert_eq!(parse_path_line("inv:2026/foo:12"), None);
        assert_eq!(parse_path_line("why did we pick rust"), None);
        assert_eq!(parse_path_line("DEC-001"), None);
    }
}
