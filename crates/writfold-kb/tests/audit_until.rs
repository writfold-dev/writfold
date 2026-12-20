//! `audit_until` (#713, RFC 2026-12-19-audit-ends): an audit rule names its
//! last day. Through it nothing differs from an audit rule; the day after, and
//! at a site that cannot tell the day, the rule enforces and says
//! `audit ended on <day>`. The rule reader refuses either key without the
//! other and reads no clock.
mod support;

use serde_json::{Value, json};
use support::{NOW, TestResult, World, world};
use writfold_kb::guard::rule_check;
use writfold_kb::hook::{HookEnv, run};

/// 2026-12-31 and 2027-01-01 at noon UTC, with the day the rules end on.
const LAST: &str = "2026-12-31";
const ON: i64 = 1_798_718_400;
const AFTER: i64 = 1_798_804_800;

fn rule(audit: &str) -> String {
    format!(
        "schema = \"writfold-guard-rule/1\"\nid = \"no-write\"\nevent = \"pre-tool-use\"\ntools = [\"Write\"]\nrequire = [\"never\"]\naction = \"deny\"\n{audit}"
    )
}

const AUDITED: &str = "mode = \"audit\"\naudit_until = \"2026-12-31\"\n";

fn put(w: &World, text: &str) -> TestResult {
    let path = w.kb.join(".writfold/guards/no-write.toml");
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn env(w: &World, now: i64) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(now),
    }
}

/// The reason a Write was refused at `now`, `None` when it passed.
fn write(w: &World, now: i64) -> Option<String> {
    let event = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Write",
        "tool_input": {"file_path": "x.rs"}});
    let out = run("pre-tool-use", &event.to_string(), &env(w, now));
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    let d = &v["hookSpecificOutput"];
    (d["permissionDecision"] == "deny").then(|| {
        d["permissionDecisionReason"]
            .as_str()
            .unwrap_or("")
            .to_owned()
    })
}

#[test]
fn through_its_day_an_audit_rule_decides_nothing_and_after_it_enforces() -> TestResult {
    let w = world(&[])?;
    put(&w, &rule(AUDITED))?;
    assert_eq!(write(&w, ON), None, "on the last day it audits");
    let refused = write(&w, AFTER).ok_or("a lapsed audit did not enforce")?;
    assert!(
        refused.starts_with(&format!("audit ended on {LAST}; this rule now enforces\n")),
        "{refused}"
    );
    assert!(
        refused.contains("writfold guard rule no-write"),
        "{refused}"
    );
    Ok(())
}

#[test]
fn a_site_that_cannot_tell_the_day_enforces() -> TestResult {
    let w = world(&[])?;
    put(&w, &rule(AUDITED))?;
    assert!(write(&w, 0).is_some());
    Ok(())
}

#[test]
fn an_enforcing_rule_is_untouched_by_any_day() -> TestResult {
    let w = world(&[])?;
    put(&w, &rule(""))?;
    for now in [0, ON, AFTER, NOW] {
        let refused = write(&w, now).ok_or("an enforcing rule passed")?;
        assert!(!refused.contains("audit ended"), "{refused}");
    }
    Ok(())
}

#[test]
fn an_audit_stop_rule_lapses_into_a_block() -> TestResult {
    let w = world(&[])?;
    let text = "schema = \"writfold-guard-rule/1\"\nid = \"finish\"\nevent = \"stop\"\nrequire = [\"run.current\"]\naction = \"block\"\nlimit = 1\nmode = \"audit\"\naudit_until = \"2026-12-31\"\n";
    let path = w.kb.join(".writfold/guards/finish.toml");
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    let stop = |now: i64| {
        let input = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
            "hook_event_name": "Stop", "stop_hook_active": false, "last_assistant_message": "Done."});
        run("stop", &input.to_string(), &env(&w, now))
    };
    assert!(!stop(ON).stdout.contains("block"), "audit through its day");
    let lapsed = stop(AFTER);
    assert!(
        lapsed.stdout.contains("\"decision\":\"block\""),
        "{}",
        lapsed.stdout
    );
    assert!(
        lapsed.stdout.contains("audit ended on 2026-12-31"),
        "{}",
        lapsed.stdout
    );
    Ok(())
}

#[test]
fn the_reader_refuses_either_key_without_the_other_and_a_bad_day() {
    let codes = |text: &str| -> Vec<String> {
        match rule_check::check(text, "no-write", ".writfold/guards/no-write.toml") {
            Ok(_) => Vec::new(),
            Err(report) => report
                .diagnostics
                .iter()
                .map(|d| d.code.to_string())
                .collect(),
        }
    };
    assert!(codes(&rule("mode = \"audit\"\n")).contains(&"rule.audit-unbounded".to_owned()));
    assert!(
        codes(&rule("audit_until = \"2026-12-31\"\n"))
            .contains(&"rule.audit-until-unused".to_owned())
    );
    assert!(
        codes(&rule("mode = \"audit\"\naudit_until = \"2026-02-30\"\n"))
            .contains(&"value.form".to_owned())
    );
    assert!(codes(&rule(AUDITED)).is_empty());
    assert!(codes(&rule("mode = \"enforce\"\n")).is_empty());
}
