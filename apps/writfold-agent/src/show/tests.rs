//! Unit tests for `writfold-agent show` counter folding (#1843).
use super::{fold, json as show_json, model, rows};
use crate::journal;
use serde_json::{Value, json};
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn fold_lines(lines: &[Value]) -> Result<model::Report, Box<dyn std::error::Error>> {
    let dir = Dir::new("show-fold")?;
    let at = dir.join("session-show.jsonl");
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(&at, text)?;
    let read = journal::view(&at)
        .map_err(|why| why.to_string())?
        .ok_or("no journal")?;
    Ok(fold::fold(&read))
}

fn usage(agent: u32, input: u64, cached: u64, output: u64, after: Option<u64>) -> Value {
    json!({"applied": {"usage": {
        "agent": agent, "tokens": input + output,
        "input": input, "cached": cached, "output": output,
        "written": null, "after": after,
    }}})
}

#[test]
fn request_sum_equals_session_total_and_tracks_lost_and_refused_spawns() -> TestResult {
    let lines = vec![
        json!({"applied": {"instructions": {
            "files": [{"name": "AGENTS.md", "yours": false, "bytes": 1200, "digest": "abc"}],
            "skipped": []
        }}}),
        json!({"applied": {"prompt": {"agent": 0, "text": "check"}}}),
        usage(0, 1000, 500, 100, Some(2)),
        json!({"applied": {"calls": {"agent": 0, "calls": [
            {"tool": "spawn", "kind": "spawn", "subject": "bad", "args": "{}",
             "unread": true, "wants": {"unread": "spawn: missing task"}}
        ]}}}),
        json!({"released": {"agent": 0, "call": 1, "kind": "spawn", "how": "refused"}}),
        json!({"given": {"agent": 0, "call": 1, "refused": "spawn: depth limit"}}),
        usage(1, 400, 0, 50, Some(1)),
        usage(1, 450, 400, 60, Some(1)),
        usage(2, 300, 0, 40, Some(3)),
        usage(0, 1200, 800, 90, Some(4)),
        json!({"released": {"agent": 0, "call": 5, "kind": "shell", "how": "lost"}}),
        json!({"released": {"agent": 1, "call": 6, "kind": "read", "how": "lost"}}),
    ];
    let report = fold_lines(&lines)?;
    assert_eq!(report.parent.requests, 2);
    assert_eq!(report.children_usage.requests, 3);
    assert_eq!(
        report.total.requests,
        report.parent.requests + report.children_usage.requests
    );
    assert_eq!(report.total.requests, 5);
    assert_eq!(report.total.input, Some(3350));
    assert_eq!(report.results_lost, 2);
    assert_eq!((report.parent_lost, report.children_lost), (1, 1));
    assert_eq!(report.spawns_refused.get("spawn: missing task"), Some(&1));
    assert_eq!(report.spawns_refused.get("spawn: depth limit"), Some(&1));

    let rendered = rows::of(&report, 100, |_| 1).join("\n");
    assert!(rendered.contains("5 requests total"), "{rendered}");
    assert!(rendered.contains("results lost: 2"), "{rendered}");
    assert!(rendered.contains("spawns refused: 2"), "{rendered}");
    let encoded = show_json::of(&report);
    assert_eq!(encoded["total"]["requests"], 5);
    assert_eq!(encoded["results_lost"]["total"], 2);
    Ok(())
}

#[test]
fn mentions_path_matches_standalone_tokens_only() {
    assert!(model::mentions_path(
        "Checked `src/config.rs`.",
        "src/config.rs"
    ));
    assert!(model::mentions_path(
        "See src/config.rs:12 for details",
        "src/config.rs"
    ));
    assert!(!model::mentions_path(
        "See other_src/config.rs",
        "src/config.rs"
    ));
    assert!(!model::mentions_path(
        "See src/config.rs.bak",
        "src/config.rs"
    ));
    assert!(!model::mentions_path("", "src/config.rs"));
}

#[test]
fn folds_ticks_children_turns_mail_and_reread_paths_through_engine_replay() -> TestResult {
    let dir = Dir::new("show-replay")?;
    let at = dir.join("session-replay.jsonl");
    let lines = vec![
        json!({"applied": {"tick": 1000}}),
        json!({"applied": {"prompt": {"agent": 0, "text": "delegate"}}}),
        json!({"applied": {"verdict": {"agent": 0, "site": "prompt-submit", "consult": 1, "call": null,
               "verdict": {"decision": "pass", "reason": "", "fix": null, "injected": [], "record": null, "parts": null}}}}),
        usage(0, 1000, 0, 50, None),
        json!({"applied": {"calls": {"agent": 0, "calls": [
            {"tool": "spawn", "kind": "spawn", "subject": "fast", "args": "{\"task\":\"check src/a.rs\"}"},
            {"tool": "spawn", "kind": "spawn", "subject": "slow", "args": "{\"task\":\"check src/b.rs\"}"}
        ]}}}),
        json!({"applied": {"verdict": {"agent": 0, "site": "subagent-start", "consult": 2, "call": 1,
               "verdict": {"decision": "pass", "reason": "", "fix": null, "injected": [], "record": null, "parts": null}}}}),
        json!({"applied": {"verdict": {"agent": 0, "site": "subagent-start", "consult": 3, "call": 2,
               "verdict": {"decision": "pass", "reason": "", "fix": null, "injected": [], "record": null, "parts": null}}}}),
        // Child 1 finishes quickly at t=1200 with 1 read call and mentions src/a.rs.
        json!({"applied": {"tick": 1200}}),
        usage(1, 500, 0, 30, None),
        json!({"applied": {"call": {"agent": 1, "tool": "read", "kind": "read", "subject": "src/a.rs", "args": ""}}}),
        json!({"intent": {"call": 3, "agent": 1, "tool": "read", "kind": "read", "subject": "src/a.rs", "args": "", "held": []}}),
        json!({"applied": {"returned": {"call": 3, "outcome": {
            "status": "ok", "text": "line1\nline2\n", "record": null, "source": "src/a.rs",
            "coverage": "whole", "lines": null, "did": []
        }}}}),
        json!({"applied": {"text": {"agent": 1, "text": "Found default in `src/a.rs`."}}}),
        json!({"applied": {"done": 1}}),
        json!({"applied": {"verdict": {"agent": 1, "site": "stop", "consult": 4, "call": null,
               "verdict": {"decision": "pass", "reason": "", "fix": null, "injected": [], "record": null, "parts": null}}}}),
        // Child 2 finishes later at t=1800 with 0 calls.
        json!({"applied": {"tick": 1800}}),
        usage(2, 400, 0, 20, None),
        json!({"applied": {"text": {"agent": 2, "text": "All good."}}}),
        json!({"applied": {"done": 2}}),
        json!({"applied": {"verdict": {"agent": 2, "site": "stop", "consult": 5, "call": null,
               "verdict": {"decision": "pass", "reason": "", "fix": null, "injected": [], "record": null, "parts": null}}}}),
    ];
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(&at, text)?;
    let out = super::run_to_string(&at, true)?;
    let v: Value = serde_json::from_str(&out)?;
    assert_eq!(v["children_started"], 2, "{v}");
    assert_eq!(v["children_two_calls_or_fewer"], 2, "{v}");
    assert_eq!(v["total"]["requests"], 3, "{v}");
    assert_eq!(v["parent"]["requests"], 1, "{v}");
    assert_eq!(v["children_total"]["requests"], 2, "{v}");
    assert_eq!(v["children"][0]["read_bytes"], 12, "{v}");
    assert!(
        v["children"][0]["first_request"]["task_bytes"]
            .as_u64()
            .unwrap_or(0)
            > 0,
        "{v}"
    );
    Ok(())
}
