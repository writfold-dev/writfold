//! What `kb lint` prints: the rendering (drawn by the application on
//! stdout) and the trailer, or the JSON envelope with one row per file.
use super::File;
use crate::emit::Output;
use serde_json::json;
use writfold_sources::diag::Report;

/// What the lint read beyond the definition files, and what it could not judge.
#[derive(Default)]
pub struct Read {
    pub texts: usize,
    pub refs: usize,
    pub note: Option<String>,
    /// What stands of the KB's commits, a note each (#1724).
    pub standing: Vec<String>,
}

pub fn output(
    all: &[File],
    report: Report,
    json: bool,
    (deny, label, read): (bool, &str, Read),
) -> Output {
    let invalid: Vec<&str> = all
        .iter()
        .filter(|f| {
            report
                .diagnostics
                .iter()
                .any(|d| d.file == f.shown && d.is_error())
        })
        .map(|f| f.shown.as_str())
        .collect();
    let (errors, warnings) = (report.errors(), report.warnings());
    let exit = match writfold_core::diag::blocks(errors, warnings, deny) {
        true => 2,
        false => 0,
    };
    let counts = (all.len(), all.len() - invalid.len(), invalid.len());
    let texts = (read.texts, read.refs);
    let mut tail = match texts.0 {
        0 => String::new(),
        n => format!(" texts={n} references={}", texts.1),
    };
    if let Some(note) = &read.note {
        tail.push_str(&format!(" note=\"{note}\""));
    }
    let trailer = format!(
        "# coverage=complete files={} clean={} invalid={} errors={errors} warnings={warnings}{tail}",
        counts.0, counts.1, counts.2
    );
    if !json {
        let notes: String = (read.standing.iter())
            .map(|line| format!("# note: {line}\n"))
            .collect();
        return Output {
            text: format!("{notes}{trailer}\n"),
            exit,
            report: None,
            shown: Some(report),
            drawn: None,
        };
    }
    let rows: Vec<serde_json::Value> = all
        .iter()
        .map(|f| {
            let status = if invalid.contains(&f.shown.as_str()) {
                "invalid"
            } else {
                "clean"
            };
            json!({"kind": label, "id": f.shown, "status": status, "text": "", "path": f.shown,
                   "line": null, "flags": [], "more": [], "section": null})
        })
        .collect();
    let mut trailer = json!({"coverage": "complete", "files": counts.0, "clean": counts.1,
        "invalid": counts.2, "errors": errors, "warnings": warnings});
    if texts.0 > 0 {
        trailer["texts"] = json!(texts.0);
        trailer["references"] = json!(texts.1);
    }
    if let Some(note) = &read.note {
        trailer["note"] = json!(note);
    }
    let body = json!({"writfold_kb": 1, "verb": "lint", "rows": rows, "notes": read.standing,
        "trailer": trailer, "diagnostics": crate::defs::json(&report)});
    Output {
        text: format!("{body}\n"),
        exit,
        report: None,
        shown: None,
        drawn: None,
    }
}
