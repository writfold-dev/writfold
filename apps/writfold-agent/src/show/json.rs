//! JSON formatting for `writfold-agent show --json` (#1843).
use super::model::{AgentUsage, Report};
use serde_json::{Value, json};

fn usage(u: &AgentUsage) -> Value {
    json!({
        "requests": u.requests,
        "tokens_in": u.input,
        "cached": u.cached,
        "tokens_out": u.output,
    })
}

pub fn of(report: &Report) -> Value {
    let children: Vec<Value> = report
        .children
        .iter()
        .map(|c| {
            let f = &c.first_request;
            json!({
                "agent": c.agent,
                "parent": c.parent,
                "name": c.name,
                "turns": c.turns,
                "calls": c.calls,
                "usage": usage(&c.usage),
                "first_request": {
                    "instructions_bytes": f.instructions_bytes,
                    "profile_rows_bytes": f.profile_rows_bytes,
                    "notes_bytes": f.notes_bytes,
                    "task_bytes": f.task_bytes,
                    "mail_bytes": f.mail_bytes,
                    "total_journaled_bytes": f.total_journaled_bytes(),
                    "first_input_tokens": f.first_input_tokens,
                },
                "read_bytes": c.read_bytes,
                "report_bytes": c.report_bytes,
                "wait_ms": c.wait_ms,
                "wait_s": c.wait_s,
                "ended": c.ended,
            })
        })
        .collect();
    let refused_total: usize = report.spawns_refused.values().sum();
    json!({
        "versions": report.versions,
        "children_started": report.children_started,
        "child_turns": report.child_turns,
        "children_two_calls_or_fewer": report.children_few_calls,
        "children_continued": report.children_continued,
        "continuations": report.continuations,
        "parent": usage(&report.parent),
        "children_total": usage(&report.children_usage),
        "total": usage(&report.total),
        "children": children,
        "reread_after_report": {
            "count": report.reread_after_report.len(),
            "paths": report.reread_after_report,
        },
        "messages": {
            "sent": report.messages.sent,
            "delivered": report.messages.delivered,
            "returned": report.messages.returned,
            "refused": report.messages.refused,
        },
        "wait": {
            "parent_wait_ms": report.wait.parent_wait_ms,
            "slowest_child_ms": report.wait.slowest_child_ms,
            "quickest_child_ms": report.wait.quickest_child_ms,
            "parent_wait_s": report.wait.parent_wait_s,
            "slowest_child_s": report.wait.slowest_child_s,
            "quickest_child_s": report.wait.quickest_child_s,
        },
        "spawns_refused": {
            "total": refused_total,
            "by_reason": report.spawns_refused,
        },
        "results_lost": {
            "total": report.results_lost,
            "parent": report.parent_lost,
            "children": report.children_lost,
        },
        "duration_s": report.duration_s,
        "skipped_unknown": report.skipped_unknown,
    })
}
