//! The JSON form of one page of an answer ([`crate::emit`]): the
//! envelope, its rows, and `diagnostics` when the verb read definition
//! files.
use crate::emit::{Answer, Frame, Row};
use serde_json::{Value, json};
use writfold_sources::diag::Report;

/// The JSON envelope of one page: `rows` are the rows on it.
pub fn body(
    answer: &Answer,
    frame: &Frame,
    trailer: Value,
    rows: &[Row],
    notes: &[String],
) -> String {
    let rows: Vec<Value> = rows.iter().map(row_json).collect();
    let mut body = json!({"writfold_kb": 1, "verb": frame.verb, "rows": rows,
                      "notes": notes, "trailer": trailer});
    if let Some((key, document)) = &answer.document {
        body[*key] = document.clone();
    }
    if let Some(report) = &answer.report {
        body["diagnostics"] = self::json(report);
    }
    format!("{body}\n")
}

/// The `diagnostics` array of a JSON reply: one object per diagnostic;
/// `line`, `col` and `len` are null together for a file-level one.
pub fn json(report: &Report) -> serde_json::Value {
    let all = report.diagnostics.iter().map(|d| {
        serde_json::json!({"severity": d.severity.name(), "code": d.code, "file": d.file,
            "line": d.at.map(|a| a.line), "col": d.at.map(|a| a.col), "len": d.at.map(|a| a.len),
            "message": d.message, "label": d.label, "help": d.help, "notes": d.notes})
    });
    serde_json::Value::Array(all.collect())
}

fn row_json(row: &Row) -> Value {
    let more: Vec<Value> = row
        .more
        .iter()
        .map(|m| {
            let mut value = json!({"label": m.label, "text": m.text, "path": m.path, "line": m.line, "flags": m.flags});
            if let Some(status) = &m.status {
                value["status"] = json!(status);
            }
            for (key, extra) in &m.extra {
                value[*key] = extra.clone();
            }
            value
        })
        .collect();
    let mut value = json!({"kind": row.kind, "id": row.id, "status": row.status, "text": row.text,
           "path": row.path, "line": row.line, "flags": row.flags, "more": more,
           "section": row.section});
    if let Some(edge) = &row.edge {
        value["edge"] = json!({"from": edge.from, "rel": edge.rel, "to": edge.to,
                               "origin": edge.origin, "depth": edge.depth});
    }
    if let Some(title) = &row.title {
        value["title"] = json!(title);
    }
    if let Some(tier) = row.matched_on {
        value["matched_on"] = json!(tier);
    }
    for (key, extra) in &row.extra {
        value[*key] = extra.clone();
    }
    value
}
