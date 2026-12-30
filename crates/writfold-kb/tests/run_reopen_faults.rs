//! Kill tests of a reopen's sidecar write (#271), as for every write plan
//! (design section 8.4): the parent re-runs this binary as a child that
//! reopens a closed run and aborts at a named step. After the death the
//! sidecar holds the complete old bytes or the complete new bytes (with the
//! close still in it), the KB reads, and running the reopen again either
//! succeeds (before publication) or says the run is already open (after).
mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use support::{NOW, TestResult, World, world};
use writfold_kb::write::status::SetStatus;
use writfold_kb::write::{Step, Write};
use writfold_kb::{Request, Verb};

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const CHILD: &str = "WRITFOLD_KB_REOPEN_CHILD";
const CLOSED: &str = "{\n  \"schema\": \"writfold-run/1\",\n  \"run_id\": \"run-20261101T090000Z-a1b2c3\",\n  \"state\": \"closed\",\n  \"closed\": \"2026-11-02T10:00:00Z\",\n  \"closed_note\": \"done for now\"\n}\n";

fn reopen() -> Verb {
    Verb::Write(Write::SetStatus(SetStatus {
        target: RUN.into(),
        state: "open".into(),
        note: Some("review found a missed case".into()),
        by: Some("owner".into()),
        ..SetStatus::default()
    }))
}

fn request(kb: &Path, verb: Verb) -> Request {
    Request {
        verb,
        kb: Some(kb.to_path_buf()),
        cwd: kb.to_path_buf(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    }
}

fn abort_at(step: Step) {
    if std::env::var("WRITFOLD_KB_REOPEN_STEP").ok().as_deref() == Some(step.name()) {
        std::process::abort();
    }
}

/// The child: one reopen that aborts at a step. Does nothing unless the
/// parent set the environment.
#[test]
fn child() -> TestResult {
    let Ok(kb) = std::env::var(CHILD) else {
        return Ok(());
    };
    let mut req = request(&PathBuf::from(kb), reopen());
    req.probe = abort_at;
    writfold_kb::run(&req)?;
    Ok(())
}

fn state_files(w: &World) -> Vec<(String, String)> {
    let dir = w.kb.join("runs").join(RUN).join("state");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".json")
            && let Ok(text) = std::fs::read_to_string(entry.path())
        {
            out.push((name, text));
        }
    }
    out.sort();
    out
}

#[test]
fn every_fault_point_leaves_the_closed_or_the_reopened_sidecar() -> TestResult {
    for step in Step::ALL {
        let w = world(&[])?;
        std::fs::write(
            w.kb.join("runs").join(RUN).join("writfold-run.json"),
            CLOSED,
        )?;
        let status = Command::new(std::env::current_exe()?)
            .args(["--exact", "child", "--nocapture", "--test-threads", "1"])
            .env(CHILD, &w.kb)
            .env("WRITFOLD_KB_REOPEN_STEP", step.name())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        assert!(!status.success(), "reopen at {} did not stop", step.name());
        let files = state_files(&w);
        let published = !files.is_empty();
        let expected = matches!(step, Step::Published | Step::DirSynced | Step::Unlocked);
        assert_eq!(published, expected, "at {}: {files:?}", step.name());
        // The legacy sidecar is never rewritten!
        let sidecar =
            std::fs::read_to_string(w.kb.join("runs").join(RUN).join("writfold-run.json"))?;
        assert_eq!(sidecar, CLOSED, "legacy sidecar must stay untouched");
        if let Some((_, now)) = files.last() {
            let value: serde_json::Value = serde_json::from_str(now)?;
            assert_eq!(value["to"], "open", "{now}");
            assert_eq!(value["note"], "review found a missed case", "{now}");
            assert_eq!(value["by"], "owner", "{now}");
        }
        let (text, exit) = w.run(&w.request(Verb::IndexVerify))?;
        assert!(exit == 0 && !text.contains("unreadable"), "{text}");
        // Again: before publication it reopens; after, nothing is left to do.
        let (again, exit) = w.run(&w.request(reopen()))?;
        assert_eq!(exit, 0, "at {}: {again}", step.name());
        assert_eq!(
            again.contains("already open"),
            published,
            "at {}: {again}",
            step.name()
        );
        let folded =
            writfold_kb::runs::state::fold_dir(&w.kb, &format!("runs/{RUN}"), Some("closed"));
        assert_eq!(folded.word(), "open");
    }
    Ok(())
}
