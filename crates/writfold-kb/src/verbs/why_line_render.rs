//! Row formatting, decision join, and gate-receipt join for `kb why PATH:LINE` (#1405).
use super::why_line::{Blame, Lookup};
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::index::provenance::IndexedHunk;
use crate::index::query;
use crate::session::Session;
use crate::vocab::row::record_row;
use serde_json::Value;
use std::collections::BTreeSet;
use writfold_core::provenance::Attribution;
use writfold_core::scope::in_scope;

pub(super) const UNRECORDED_MSG: &str = "no record: this does not show a person wrote it";

pub(super) fn blame_row(repo_rel: &str, line: u32, blame: &Blame) -> Row {
    let short: String = blame.commit.chars().take(12).collect();
    Row {
        kind: "blame",
        id: format!("{repo_rel}:{line}"),
        status: Some(short.clone()),
        text: format!(
            "commit {short} (orig {}:{}) by {}: {}",
            blame.orig_path, blame.orig_line, blame.author, blame.summary
        ),
        path: Some(repo_rel.to_owned()),
        line: Some(line),
        ..Row::default()
    }
}

fn status_word(status: Attribution) -> &'static str {
    match status {
        Attribution::Current => "current",
        Attribution::MovedByContent => "moved-by-content",
        Attribution::MovedByHop => "moved-by-hop",
        Attribution::Unrecorded => "unrecorded",
        Attribution::StaleIndex => "stale-index",
    }
}

pub(super) fn provenance_row(
    status: Attribution,
    has_author: bool,
    found: &Lookup,
    blame: &Blame,
) -> Row {
    let word = status_word(status);
    let Some(hunk) = &found.hunk else {
        let mut flags = vec![word.to_owned()];
        if !has_author && status == Attribution::Unrecorded {
            flags.push("no-record".to_owned());
        }
        return Row {
            kind: "provenance",
            id: blame.commit.chars().take(12).collect(),
            status: Some(word.to_owned()),
            text: UNRECORDED_MSG.to_owned(),
            flags,
            ..Row::default()
        };
    };
    let more = provenance_more(hunk, &found.hops);
    let suffix = if has_author { "" } else { " — index behind" };
    let summary = format!(
        "hunk {}:{}-{} ({}) [{word}{suffix}]",
        hunk.file_path, hunk.start_line, hunk.end_line, hunk.attribution
    );
    Row {
        kind: "provenance",
        id: hunk.commit.chars().take(12).collect(),
        status: Some(word.to_owned()),
        text: summary,
        path: Some(hunk.kb_path.clone()),
        line: Some(1),
        flags: vec![word.to_owned()],
        more,
        section: Some("provenance"),
        ..Row::default()
    }
}

fn provenance_more(hunk: &IndexedHunk, hops: &[(String, String, String)]) -> Vec<More> {
    let mut more = Vec::new();
    if let Some(run) = &hunk.run {
        more.push(More {
            label: "run",
            text: run.clone(),
            path: Some(hunk.kb_path.clone()),
            line: Some(1),
            ..More::default()
        });
    }
    if let Some(step) = &hunk.step {
        more.push(More {
            label: "step",
            text: step.clone(),
            ..More::default()
        });
    }
    if hunk.calls.is_empty() {
        more.push(More {
            label: "attribution",
            text: hunk
                .note
                .clone()
                .unwrap_or_else(|| "unattributed (person or unseen command)".into()),
            ..More::default()
        });
    } else {
        for call in &hunk.calls {
            more.push(More {
                label: "call",
                text: format!(
                    "session {} call #{} (agent {})",
                    call.session, call.call, call.agent
                ),
                ..More::default()
            });
        }
    }
    for (from, to, hop_path) in hops {
        let f: String = from.chars().take(12).collect();
        let t: String = to.chars().take(12).collect();
        more.push(More {
            label: "hop",
            text: format!("commit {f} stands for {t}"),
            path: Some(hop_path.clone()),
            line: Some(1),
            ..More::default()
        });
    }
    if hunk.truncated {
        more.push(More {
            label: "note",
            text: "commit provenance record was truncated at the size cap".into(),
            ..More::default()
        });
    }
    more
}

pub(super) fn append_decisions(
    session: &Session<'_>,
    repo_rel: &str,
    out: &mut Answer,
) -> Result<()> {
    let mut ids = BTreeSet::new();
    let suffix = format!("%{repo_rel}");
    let code_pat = format!("code:%{repo_rel}%");
    let mut stmt = session.conn.prepare_cached(
        "SELECT DISTINCT rec.id FROM records rec \
         LEFT JOIN citations c ON c.path = rec.path \
         LEFT JOIN edges e ON e.src = rec.id \
         WHERE rec.kind = 'decision' \
           AND (c.cpath = ?1 OR c.cpath LIKE ?2 OR e.dst LIKE ?3) \
         ORDER BY rec.id",
    )?;
    for row in stmt.query_map((repo_rel, &suffix, &code_pat), |r| r.get::<_, String>(0))? {
        ids.insert(row?);
    }
    for id in ids {
        if let Some(rec) = query::record(&session.conn, &id)? {
            let mut row = record_row(session, &rec);
            row.section = Some("decisions");
            out.rows.push(row);
        }
    }
    Ok(())
}

/// Scan tracked gate receipts (`writfold-gate-receipt/1`) under `runs/`
/// without importing `crate::gate`, including each receipt whose `subject.scope`
/// covers `repo_rel`.
pub(super) fn append_gate_receipts(session: &Session<'_>, repo_rel: &str, out: &mut Answer) {
    let Ok(dirs) = crate::workspace::seat::list_run_dirs(&session.ws.root) else {
        return;
    };
    for (_, run_dir) in dirs {
        let gates_dir = session.ws.root.join(&run_dir).join("gates");
        let Ok(entries) = std::fs::read_dir(&gates_dir) else {
            continue;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                (!n.starts_with('.') && n.ends_with(".json")).then_some(n)
            })
            .collect();
        names.sort();
        for name in names {
            let kb_path = format!("{run_dir}/gates/{name}");
            let Ok(text) = crate::files::text(session.ws.root.join(&kb_path)) else {
                continue;
            };
            if let Some(row) = receipt_row(&kb_path, &text, repo_rel) {
                out.rows.push(row);
            }
        }
    }
}

fn receipt_row(kb_path: &str, text: &str, repo_rel: &str) -> Option<Row> {
    let v: Value = serde_json::from_str(text).ok()?;
    if v.get("schema").and_then(Value::as_str) != Some("writfold-gate-receipt/1") {
        return None;
    }
    let scope_vals = v.pointer("/subject/scope").and_then(Value::as_array)?;
    let patterns: Vec<&str> = scope_vals.iter().filter_map(Value::as_str).collect();
    if patterns.is_empty() || !in_scope(&patterns, repo_rel) {
        return None;
    }
    let gate = v.get("gate").and_then(Value::as_str).unwrap_or("gate");
    let run = v.get("run").and_then(Value::as_str).unwrap_or("");
    let outcome = v
        .pointer("/result/outcome")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let commit = v
        .pointer("/subject/commit")
        .and_then(Value::as_str)
        .unwrap_or("");
    let short: String = commit.chars().take(12).collect();
    Some(Row {
        kind: "gate-receipt",
        id: gate.to_owned(),
        status: Some(outcome.to_owned()),
        text: format!("gate {gate} [{outcome}] in {run} at {short}"),
        path: Some(kb_path.to_owned()),
        line: Some(1),
        section: Some("gates"),
        ..Row::default()
    })
}
