//! Hook fact entry (no draft text) and failure/recovery visibility tests (#1779).
use super::{AutoWorld, req};
use crate::support::{NOW, TestResult};
use std::path::{Path, PathBuf};
use writfold_kb::Verb;
use writfold_kb::hook::{HookEnv, run as run_hook};
use writfold_kb::workspace::discover;
use writfold_kb::workspace::sync_config::with_config_dir;
use writfold_kb::workspace::sync_state::{SyncState, harness_status_line};
use writfold_kb::write::Write;

#[test]
fn hook_fact_entry_has_no_draft_text() -> TestResult {
    let w = AutoWorld::new("auto-hooks-fact")?;
    with_config_dir(&w.cfg, || -> TestResult {
        let cp = Verb::Write(Write::Checkpoint(writfold_kb::write::run::Checkpoint {
            run: None,
            new_run: Some(writfold_kb::write::run::NewRun {
                project: "demo".into(),
                task: "t".into(),
                mode: None,
                key: None,
            }),
            note: "start".into(),
            artifacts: Vec::new(),
        }));
        assert_eq!(writfold_kb::run(&req(&w.a, cp, None, NOW + 1))?.exit, 0);
        let secret_sentence = "UNIQUE_MODEL_WORDS_NEVER_COMMITTED_98765";
        let env = HookEnv {
            home: None,
            kb: Some(w.a.clone()),
            cwd: w.a.clone(),
            now: Some(NOW + 2),
        };
        let input = format!(
            "{{\"session_id\":\"s-hook\",\"cwd\":\"{}\",\"last_assistant_message\":\"{secret_sentence}\"}}",
            w.a.display()
        );
        let _ = run_hook("stop", &input, &env);
        let mut found_fact = false;
        for entry in walk_md(&w.a.join("runs")) {
            let text = std::fs::read_to_string(&entry)?;
            assert!(
                !text.contains(secret_sentence),
                "draft text leaked into {}",
                entry.display()
            );
            if text.contains("draft_chars:") && text.contains("session: s-hook") {
                found_fact = true;
            }
        }
        assert!(found_fact, "expected hook fact entry in runs/");
        Ok(())
    })
}

#[test]
fn visibility_notifies_once_on_failure_and_recovery() -> TestResult {
    let w = AutoWorld::new("auto-hooks-vis")?;
    with_config_dir(&w.cfg, || -> TestResult {
        let env = HookEnv {
            home: None,
            kb: Some(w.a.clone()),
            cwd: w.a.clone(),
            now: Some(NOW + 120),
        };
        SyncState {
            status: "failed:timeout".into(),
            since: NOW,
            tries: 3,
            unpushed: 4,
            updated: NOW + 120,
            ..SyncState::default()
        }
        .save(&w.a.join(".git/writfold"))?;
        let ws = discover(Some(&w.a), &w.a)?;
        let bar = harness_status_line(&ws, NOW + 120).ok_or("status bar")?;
        assert!(
            bar.contains("4 not pushed") && bar.contains("remote unreachable"),
            "{bar}"
        );
        let s_in = format!("{{\"session_id\":\"s2\",\"cwd\":\"{}\"}}", w.a.display());
        let first = run_hook("session-start", &s_in, &env);
        assert!(
            first.stdout.contains("systemMessage") && first.stdout.contains("failed:timeout"),
            "{}",
            first.stdout
        );
        let second = run_hook("session-start", &s_in, &env);
        assert!(
            !second.stdout.contains("systemMessage"),
            "must notify only once: {}",
            second.stdout
        );
        SyncState {
            status: "ok".into(),
            hook_notify_recovered: true,
            updated: NOW + 200,
            ..SyncState::default()
        }
        .save(&w.a.join(".git/writfold"))?;
        let rec = run_hook(
            "session-start",
            &s_in,
            &HookEnv {
                now: Some(NOW + 200),
                ..env
            },
        );
        assert!(rec.stdout.contains("sync is well again"), "{}", rec.stdout);
        Ok(())
    })
}

fn walk_md(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk_md(&p));
        } else if p.extension().and_then(|s| s.to_str()) == Some("md") {
            out.push(p);
        }
    }
    out
}
