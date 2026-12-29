//! Kill and fault tests of the write protocol (design section 8.4).
//!
//! The parent re-runs this test binary as a child that performs one write
//! and aborts the process at a named step (through the request's probe),
//! or is killed with SIGKILL at a random moment while it appends
//! checkpoints in a loop. After every death the target holds the complete
//! old bytes or the complete new bytes, the KB reads with nothing
//! unreadable, the index equals a rebuild, leftover temporary files are
//! dot-named and never indexed, and re-running the write either succeeds
//! or reports a conflict, never a duplicate entry.
mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use support::{NOW, TestResult, World, world};
use writfold_kb::write::asset::Asset;
use writfold_kb::write::record::Ticket;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_kb::write::status::SetStatus;
use writfold_kb::write::{Step, Write};
use writfold_kb::{Request, Verb};

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const CHILD: &str = "WRITFOLD_KB_FAULT_CHILD";

/// The writes under test, by name.
fn write(name: &str, note: &str) -> Write {
    match name {
        "checkpoint" => Write::Checkpoint(Checkpoint {
            artifacts: Vec::new(),
            run: Some(RUN.into()),
            new_run: None,
            note: note.into(),
        }),
        "new-run" => Write::Checkpoint(Checkpoint {
            artifacts: Vec::new(),
            run: None,
            new_run: Some(NewRun {
                project: "harbor".into(),
                task: "Faults".into(),
                mode: None,
                key: None,
            }),
            note: note.into(),
        }),
        "ticket" => Write::Ticket(Ticket {
            ticket: "HBR-120".into(),
            title: "Fault ticket".into(),
            assets: vec!["harbor-api".into()],
            ..Ticket::default()
        }),
        "asset" => Write::Asset(Asset {
            id: "fault-asset".into(),
            kind: "gadget".into(),
            name: "Fault asset".into(),
            ..Asset::default()
        }),
        "lifeset" => Write::SetStatus(SetStatus {
            target: "harbor-api".into(),
            state: "retired".into(),
            note: Some("The fault note.".into()),
            ..SetStatus::default()
        }),
        _ => Write::SetStatus(SetStatus {
            target: "HBR-101".into(),
            state: "blocked".into(),
            ..SetStatus::default()
        }),
    }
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

/// Abort the process at the step named in the environment.
fn abort_at(step: Step) {
    if std::env::var("WRITFOLD_KB_FAULT_STEP").ok().as_deref() == Some(step.name()) {
        std::process::abort();
    }
}

/// The child: one write that aborts at a step, or checkpoints in a loop
/// until killed. Does nothing unless the parent set the environment.
#[test]
fn child() -> TestResult {
    let (Ok(kb), Ok(what)) = (
        std::env::var(CHILD),
        std::env::var("WRITFOLD_KB_FAULT_WRITE"),
    ) else {
        return Ok(());
    };
    let kb = PathBuf::from(kb);
    if what == "loop" {
        loop {
            let n = entries(&kb)?;
            let note = format!("note {n}");
            let _ = writfold_kb::run(&request(&kb, Verb::Write(write("checkpoint", &note))));
        }
    }
    let mut req = request(&kb, Verb::Write(write(&what, "The fault note.")));
    req.probe = abort_at;
    writfold_kb::run(&req)?;
    Ok(())
}

fn spawn(kb: &Path, what: &str, step: Option<Step>) -> TestResult<std::process::Child> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["--exact", "child", "--nocapture", "--test-threads", "1"])
        .env(CHILD, kb)
        .env("WRITFOLD_KB_FAULT_WRITE", what)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(step) = step {
        command.env("WRITFOLD_KB_FAULT_STEP", step.name());
    }
    Ok(command.spawn()?)
}

fn read(kb: &Path, path: &str) -> Option<String> {
    std::fs::read_to_string(kb.join(path)).ok()
}

/// Entries of the fixture run's checkpoint files.
fn entries(kb: &Path) -> TestResult<usize> {
    let mut total = 0;
    for path in writfold_kb::runs::checkpoint_files(kb, &format!("runs/{RUN}")) {
        let text = read(kb, &path).ok_or("no checkpoint file")?;
        total += text.lines().filter(|l| l.starts_with("## ")).count();
    }
    Ok(total)
}

/// Dot-named temporary files Writfold left in the KB.
fn leftovers(dir: &Path, found: &mut Vec<String>) -> TestResult {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }
        if entry.file_type()?.is_dir() {
            leftovers(&entry.path(), found)?;
        } else if name.starts_with(".writfold-kb-") {
            found.push(name);
        }
    }
    Ok(())
}

/// The vocabulary `lifeset` needs: the fixture's services take a lifecycle
/// whose `active -> retired` is taken only on the record.
fn declare_lifecycle(kb: &Path) -> TestResult {
    let dir = kb.join(".writfold/vocabulary");
    std::fs::create_dir_all(dir.join("kinds"))?;
    std::fs::create_dir_all(dir.join("lifecycles"))?;
    let kind = "schema = \"writfold-asset-kind/1\"\nkind = \"service\"\ndescription = \"A service\"\nlifecycle = \"svc\"\n";
    let life = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"planned\", \"active\", \"retired\"]\nedges = [\"planned -> active\"]\npast = [\"active -> retired\"]\nfinal = [\"retired\"]\n";
    std::fs::write(dir.join("kinds/service.toml"), kind)?;
    std::fs::write(dir.join("lifecycles/svc.toml"), life)?;
    Ok(())
}

/// The KB reads completely and its index equals a rebuild.
fn sound(w: &World) -> TestResult {
    let (text, exit) = w.run(&w.request(Verb::IndexVerify))?;
    if exit != 0 || text.contains("unreadable") {
        return Err(format!("after a fault:\n{text}").into());
    }
    Ok(())
}

/// The new run directories (not the fixture's).
fn new_runs(kb: &Path) -> TestResult<Vec<PathBuf>> {
    Ok(writfold_kb::runs::list_dirs(kb)?
        .into_iter()
        .filter(|(id, _)| id != RUN)
        .map(|(_, rel)| kb.join(rel))
        .collect())
}

/// The observable state of one write's target: `None` before, `Some`
/// after; anything in between is a failure.
fn state(kb: &Path, what: &str, old: &str) -> TestResult<bool> {
    match what {
        "checkpoint" => {
            let legacy = read(kb, &format!("runs/{RUN}/checkpoint.md")).ok_or("checkpoint gone")?;
            if legacy != old {
                return Err(format!("legacy checkpoint.md was modified:\n{legacy}").into());
            }
            let files = writfold_kb::runs::checkpoint_files(kb, &format!("runs/{RUN}"));
            match files.as_slice() {
                [_legacy] => Ok(false),
                [_legacy, added] => {
                    let now = read(kb, added).ok_or("new entry gone")?;
                    if now == "## 2026-11-11T00:00:00Z\n\nThe fault note.\n" {
                        Ok(true)
                    } else {
                        Err(format!("checkpoint entry holds partial bytes:\n{now}").into())
                    }
                }
                other => Err(format!("unexpected checkpoint files: {other:?}").into()),
            }
        }
        "new-run" => {
            let runs = new_runs(kb)?;
            for dir in &runs {
                let manifest = std::fs::read_to_string(dir.join("manifest.json"))?;
                serde_json::from_str::<serde_json::Value>(&manifest)?;
                let rel = dir.strip_prefix(kb)?.to_string_lossy().into_owned();
                let files = writfold_kb::runs::checkpoint_files(kb, &rel);
                assert_eq!(files.len(), 1, "{files:?}");
                let checkpoint = read(kb, &files[0]).ok_or("entry file")?;
                assert_eq!(checkpoint, "## 2026-11-11T00:00:00Z\n\nThe fault note.\n");
                assert!(dir.join("writfold-run.json").is_file() && dir.join("receipts").is_dir());
            }
            Ok(!runs.is_empty())
        }
        "ticket" => match read(kb, "ktlo/2026/hbr-120-fault-ticket.md") {
            None => Ok(false),
            Some(text) if text.ends_with("## Outcome\n\n\n") => Ok(true),
            Some(text) => Err(format!("partial ticket:\n{text}").into()),
        },
        "asset" => match read(kb, "inventory/assets/fault-asset.json") {
            None => Ok(false),
            Some(text) if serde_json::from_str::<serde_json::Value>(&text).is_ok() => Ok(true),
            Some(text) => Err(format!("partial asset:\n{text}").into()),
        },
        "lifeset" => {
            let now = read(kb, "inventory/assets/harbor-api.json").ok_or("asset gone")?;
            let value: serde_json::Value = serde_json::from_str(&now)?;
            match value["lifecycle"].as_str() {
                Some("retired") if value["writfold_change"]["note"] == "The fault note." => {
                    Ok(true)
                }
                Some("active") if value.get("writfold_change").is_none() => Ok(false),
                _ => Err(format!("asset holds neither old nor new bytes:\n{now}").into()),
            }
        }
        _ => {
            let now = read(kb, "ktlo/2026/hbr-101-slow-ledger-flush.md").ok_or("ticket gone")?;
            let new = old
                .replace("status: in-progress", "status: blocked")
                .replace("updated: 2026-11-03", "updated: 2026-11-11");
            if now == old || now == new {
                Ok(now == new)
            } else {
                Err(format!("ticket holds neither old nor new bytes:\n{now}").into())
            }
        }
    }
}

#[test]
fn every_fault_point_leaves_old_or_new_bytes() -> TestResult {
    for what in [
        "checkpoint",
        "new-run",
        "ticket",
        "asset",
        "lifeset",
        "status",
    ] {
        for step in Step::ALL {
            let w = world(&[])?;
            if what == "lifeset" {
                declare_lifecycle(&w.kb)?;
            }
            let old = match what {
                "checkpoint" => read(&w.kb, &format!("runs/{RUN}/checkpoint.md")),
                _ => read(&w.kb, "ktlo/2026/hbr-101-slow-ledger-flush.md"),
            }
            .ok_or("fixture file")?;
            let status = spawn(&w.kb, what, Some(step))?.wait()?;
            assert!(!status.success(), "{what} at {} did not stop", step.name());
            let published = state(&w.kb, what, &old)?;
            let expected = matches!(step, Step::Published | Step::DirSynced | Step::Unlocked);
            assert_eq!(published, expected, "{what} at {}", step.name());
            let mut temps = Vec::new();
            leftovers(&w.kb, &mut temps)?;
            assert!(temps.iter().all(|t| t.ends_with(".tmp")), "{temps:?}");
            sound(&w)?;
            // Re-running succeeds before publication and is refused after.
            let rerun = writfold_kb::run(&w.request(Verb::Write(write(what, "The fault note."))));
            match (&rerun, published, what) {
                (Ok(_), false, _) | (Ok(_), true, "new-run") => {}
                (Err(error), true, _) if error.exit_code() == 3 => {}
                (Ok(_), true, "status" | "lifeset") => {}
                _ => {
                    return Err(
                        format!("{what} at {}: rerun gave {:?}", step.name(), rerun.err()).into(),
                    );
                }
            }
            assert!(
                state(&w.kb, what, &old)?,
                "{what} at {}: not written after rerun",
                step.name()
            );
            if what == "checkpoint" {
                assert_eq!(
                    entries(&w.kb)?,
                    3,
                    "a duplicate entry after {}",
                    step.name()
                );
            }
            sound(&w)?;
        }
    }
    Ok(())
}

#[test]
fn sigkill_at_random_moments() -> TestResult {
    let w = world(&[])?;
    let mut rng: u64 = 0x5eed_0000_0000_0003;
    let rounds: usize = std::env::var("WRITFOLD_KB_KILL_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(40);
    for round in 0..rounds {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        let last = round + 1 == rounds;
        let before = entries(&w.kb)?;
        let mut child = spawn(&w.kb, "loop", None)?;
        // Keep the random kills. In the final round require this child to
        // publish, rather than assuming a fixed delay proves progress on
        // a loaded host. Always kill and reap before reporting a timeout.
        let progressed = if last {
            let start = Instant::now();
            loop {
                if entries(&w.kb).is_ok_and(|n| n > before) {
                    break true;
                }
                if start.elapsed() >= Duration::from_secs(60) {
                    break false;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        } else {
            std::thread::sleep(Duration::from_millis(20 + rng % 180));
            true
        };
        let killed = child.kill();
        child.wait()?;
        killed?;
        assert!(progressed, "final writer published no checkpoint in 60s");
        let mut notes = Vec::new();
        for path in writfold_kb::runs::checkpoint_files(&w.kb, &format!("runs/{RUN}")) {
            let text = read(&w.kb, &path).ok_or("checkpoint")?;
            assert!(text.ends_with('\n'), "{path}: {text}");
            for line in text.lines().filter(|l| l.starts_with("note ")) {
                notes.push(line.to_owned());
            }
        }
        for (n, note) in notes.iter().enumerate() {
            assert_eq!(*note, format!("note {}", n + 2), "{notes:?}");
        }
    }
    let mut temps = Vec::new();
    leftovers(&w.kb, &mut temps)?;
    assert!(temps.iter().all(|t| t.ends_with(".tmp")), "{temps:?}");
    sound(&w)?;
    assert!(entries(&w.kb)? > 2, "no checkpoint was written");
    let (text, _) = w.run(&w.request(Verb::Resume {
        run: Some(RUN.into()),
    }))?;
    assert!(text.contains("note: note "), "{text}");
    Ok(())
}

/// The file an in-process probe edits behind the writer's back.
static EDIT: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

fn edit_after_temp_synced(step: Step) {
    if step != Step::TempSynced {
        return;
    }
    if let Ok(guard) = EDIT.lock()
        && let Some(path) = guard.as_ref()
    {
        let mut text = std::fs::read_to_string(path).unwrap_or_default();
        text.push_str("\nAn edit from another tool.\n");
        let _ = std::fs::write(path, text);
    }
}

/// An edit that lands after the writer read the file (here: after its
/// temporary file is synced) is never overwritten: the re-check refuses.
#[test]
fn recheck_refuses_an_edit_made_during_the_write() -> TestResult {
    let w = world(&[])?;
    let path = w.kb.join("ktlo/2026/hbr-101-slow-ledger-flush.md");
    if let Ok(mut guard) = EDIT.lock() {
        *guard = Some(path.clone());
    }
    let mut req = w.request(Verb::Write(write("status", "Racing note.")));
    req.probe = edit_after_temp_synced;
    let outcome = writfold_kb::run(&req);
    if let Ok(mut guard) = EDIT.lock() {
        *guard = None;
    }
    match outcome {
        Err(error) if error.exit_code() == 3 => {}
        other => {
            return Err(format!("expected a conflict, got {:?}", other.map(|o| o.text)).into());
        }
    }
    let text = std::fs::read_to_string(&path)?;
    assert!(text.ends_with("An edit from another tool.\n") && !text.contains("status: blocked"));
    let mut temps = Vec::new();
    leftovers(&w.kb, &mut temps)?;
    assert!(temps.is_empty(), "{temps:?}");
    Ok(())
}
