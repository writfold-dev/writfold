//! Human-readable Markdown tables for `writfold-agent show` (#1843).
use super::model::{AgentUsage, Report};
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::markdown::{self, Resume};

const UNRECORDED: &str = "not recorded";

fn short(count: u64) -> String {
    let tenths = |unit: u64| {
        let all = count.saturating_mul(10).saturating_add(unit / 2) / unit;
        format!("{}.{}", all / 10, all % 10)
    };
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{}k", tenths(1_000)),
        _ => format!("{}M", tenths(1_000_000)),
    }
}

fn opt_count(count: Option<u64>) -> String {
    count.map_or_else(|| UNRECORDED.to_owned(), short)
}

fn table(out: &mut Vec<String>, heads: &[&str], rows: &[Vec<String>]) {
    let line = |cells: &[String]| format!("| {} |", cells.join(" | "));
    let heads: Vec<String> = heads.iter().map(|h| (*h).to_owned()).collect();
    out.push(line(&heads));
    let rule: Vec<String> = (0..heads.len())
        .map(|at| if at == 0 { "---" } else { "---:" }.to_owned())
        .collect();
    out.push(line(&rule));
    out.extend(rows.iter().map(|cells| line(cells)));
}

fn section(out: &mut Vec<String>, title: &str) {
    out.push(String::new());
    out.push(format!("**{title}**"));
    out.push(String::new());
}

fn usage_row(label: String, u: &AgentUsage) -> Vec<String> {
    vec![
        label,
        u.requests.to_string(),
        opt_count(u.input),
        opt_count(u.cached),
        opt_count(u.output),
    ]
}

fn requests_section(out: &mut Vec<String>, report: &Report) {
    section(out, "Requests and tokens");
    let mut rows = vec![usage_row("main".to_owned(), &report.parent)];
    for child in &report.children {
        let label = format!("{} (agent:{})", child.name, child.agent);
        rows.push(usage_row(label, &child.usage));
    }
    rows.push(usage_row("children".to_owned(), &report.children_usage));
    rows.push(usage_row("total".to_owned(), &report.total));
    table(out, &["agent", "requests", "in", "cached", "out"], &rows);
}

fn children_section(out: &mut Vec<String>, report: &Report) {
    section(out, "Children");
    out.push(format!(
        "started a turn: {} ({} turns) · two calls or fewer: {} · continued: {} ({} continuations)",
        report.children_started,
        report.child_turns,
        report.children_few_calls,
        report.children_continued,
        report.continuations,
    ));
    if report.children.is_empty() {
        return;
    }
    out.push(String::new());
    let rows: Vec<Vec<String>> = report
        .children
        .iter()
        .map(|c| {
            vec![
                format!("{} (agent:{})", c.name, c.agent),
                c.turns.to_string(),
                c.calls.to_string(),
                short(u64::try_from(c.read_bytes).unwrap_or(u64::MAX)),
                short(u64::try_from(c.report_bytes).unwrap_or(u64::MAX)),
                c.ended.clone().unwrap_or_else(|| "open".to_owned()),
            ]
        })
        .collect();
    table(
        out,
        &[
            "child",
            "turns",
            "calls",
            "read bytes",
            "report bytes",
            "ended",
        ],
        &rows,
    );
}

fn first_request_section(out: &mut Vec<String>, report: &Report) {
    section(out, "Child first request by part (bytes)");
    if report.children.is_empty() {
        out.push("none".to_owned());
        return;
    }
    let rows: Vec<Vec<String>> = report
        .children
        .iter()
        .map(|c| {
            let f = &c.first_request;
            vec![
                format!("{} (agent:{})", c.name, c.agent),
                opt_count(f.instructions_bytes),
                f.profile_rows_bytes.to_string(),
                f.notes_bytes.to_string(),
                f.task_bytes.to_string(),
                f.mail_bytes.to_string(),
                f.total_journaled_bytes().to_string(),
                opt_count(f.first_input_tokens),
            ]
        })
        .collect();
    table(
        out,
        &[
            "child",
            "instructions",
            "profile",
            "notes",
            "task",
            "mail",
            "journaled",
            "first in tok",
        ],
        &rows,
    );
}

fn fleet_section(out: &mut Vec<String>, report: &Report) {
    section(out, "Messages, waits, refusals and lost results");
    out.push(format!(
        "messages: sent {} · delivered {} · returned {} · refused {}",
        report.messages.sent,
        report.messages.delivered,
        report.messages.returned,
        report.messages.refused,
    ));
    let w = &report.wait;
    let wait_line = if w.parent_wait_ms.is_some()
        || w.slowest_child_ms.is_some()
        || w.quickest_child_ms.is_some()
    {
        format!(
            "wait (ms): parent {} · slowest child {} · quickest child {}",
            opt_count(w.parent_wait_ms),
            opt_count(w.slowest_child_ms),
            opt_count(w.quickest_child_ms),
        )
    } else if w.parent_wait_s.is_some()
        || w.slowest_child_s.is_some()
        || w.quickest_child_s.is_some()
    {
        format!(
            "wait (s): parent {} · slowest child {} · quickest child {}",
            opt_count(w.parent_wait_s),
            opt_count(w.slowest_child_s),
            opt_count(w.quickest_child_s),
        )
    } else {
        format!("wait: {UNRECORDED}")
    };
    out.push(wait_line);
    out.push(format!(
        "results lost: {} (parent {}, children {})",
        report.results_lost, report.parent_lost, report.children_lost
    ));
    out.push(format!(
        "paths parent re-read after report: {}",
        report.reread_after_report.len()
    ));
    for path in &report.reread_after_report {
        out.push(format!("  - {path}"));
    }
    let refused_total: usize = report.spawns_refused.values().sum();
    out.push(format!("spawns refused: {refused_total}"));
    for (reason, count) in &report.spawns_refused {
        out.push(format!("  - {reason}: {count}"));
    }
}

fn text(report: &Report) -> String {
    let mut out = vec![format!(
        "{} requests total ({} main, {} children) · {} children started · {} lost",
        report.total.requests,
        report.parent.requests,
        report.children_usage.requests,
        report.children_started,
        report.results_lost,
    )];
    if !report.versions.is_empty() {
        out.push(format!("written by: {}", report.versions.join(" · ")));
    }
    if let Some(secs) = report.duration_s {
        out.push(format!(
            "duration: {}",
            crate::journal::time::format_duration(secs)
        ));
    }
    if report.skipped_unknown > 0 {
        out.push(format!("skipped unknown lines: {}", report.skipped_unknown));
    }
    requests_section(&mut out, report);
    children_section(&mut out, report);
    first_request_section(&mut out, report);
    fleet_section(&mut out, report);
    let mut joined = String::new();
    for line in out {
        joined.push_str(&line);
        joined.push('\n');
    }
    joined
}

/// Lay out `report` at `width` terminal cells.
pub fn of(report: &Report, width: usize, measure: fn(char) -> usize) -> Vec<String> {
    let room = Room {
        width,
        measure,
        draw: Draw::Full,
    };
    let from = Resume::default();
    markdown::rows(&text(report), from, true, true, room)
        .into_iter()
        .map(|row| row.line.text)
        .collect()
}
