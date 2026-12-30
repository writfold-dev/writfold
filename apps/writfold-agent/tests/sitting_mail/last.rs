//! Stress cases 13–14 for sitting mail (#1083).
use super::support::*;
use std::time::Duration;

/// Case 13 (`spec/HarnessInbox.tla`: `StopStops`, mutant `RunAfterStop`):
/// `stop` while a command runs ends the command and its descendants, ends the
/// turn `interrupted`, runs `session-end`, and writes the draft.
#[test]
fn case_13_stop_ends_command_and_descendants_interrupted_with_draft() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (_dir, kb, run) = world("c13")?;
    let cmd = "sh -c 'exec 9>child.lock; flock -x 9; touch running.flag; sleep 60' & wait";
    let server = Loopback::start(vec![
        Step::now(sse_run("c13", cmd, true)),
        Step::now(sse_text("Must not run after stop.")),
    ])?;
    let child = spawn_sitting(&kb, &run, "s-c13", &server.base, "Run long.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    // Confirm the descendant holds the file lock before stop.
    let lock_file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(kb.join("child.lock"))?;
    assert!(
        matches!(lock_file.try_lock(), Err(std::fs::TryLockError::WouldBlock)),
        "descendant should hold child.lock while running"
    );
    let kb_str = kb.display().to_string();
    let (stopped, code) = run_verb(&kb, &["stop", "s-c13", "--kb", &kb_str], None)?;
    assert_eq!(code, 0, "{stopped}");
    assert!(stopped.contains("stop taken"), "{stopped}");
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 1, "interrupted turn exits 1: {out}");
    assert_eq!(server.recorded().len(), 1, "no second request after stop");
    // Descendant process must be gone: the file lock it held is now free.
    assert!(
        wait_until(Duration::from_secs(3), || lock_file.try_lock().is_ok()),
        "descendant still holds child.lock after stop"
    );
    let draft_text = std::fs::read_to_string(draft_path(&kb, "s-c13"))?;
    let draft: serde_json::Value = serde_json::from_str(&draft_text)?;
    assert_eq!(draft["ended"], "interrupted", "{draft_text}");
    Ok(())
}

/// Case 14 (`spec/HarnessInbox.tla`: `OneFate` / monotonic journal rows):
/// `wait --after N` twice prints no row twice.
#[test]
fn case_14_wait_after_n_twice_prints_no_row_twice() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (_dir, kb, run) = world("c14")?;
    let cmd = "touch running.flag && while [ ! -f go.flag ]; do sleep 0.02; done && echo OK";
    let server = Loopback::start(vec![
        Step::now(sse_run("c14", cmd, true)),
        Step::now(sse_text("Final answer.")),
    ])?;
    let child = spawn_sitting(&kb, &run, "s-c14", &server.base, "Work.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    let kb_str = kb.display().to_string();
    // While running: --seconds 0 returns status immediately with exit 9.
    let (w1, c1) = run_verb(
        &kb,
        &[
            "wait",
            "s-c14",
            "--seconds",
            "0",
            "--after",
            "0",
            "--kb",
            &kb_str,
        ],
        None,
    )?;
    assert_eq!(c1, 9, "{w1}");
    assert!(w1.contains("state=running"), "{w1}");
    let row1 = parse_row_number(&w1)?;
    put(&kb.join("go.flag"), "1")?;
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    // Second wait from row1 gets only newer rows and exits 0.
    let row1_str = row1.to_string();
    let (w2, c2) = run_verb(
        &kb,
        &["wait", "s-c14", "--after", &row1_str, "--kb", &kb_str],
        None,
    )?;
    assert_eq!(c2, 0, "{w2}");
    let row2 = parse_row_number(&w2)?;
    assert!(row2 >= row1, "{w1}\n---\n{w2}");
    // Calling wait --after row2 twice prints zero transcript rows both times.
    let row2_str = row2.to_string();
    for _ in 0..2 {
        let (again, c_again) = run_verb(
            &kb,
            &["wait", "s-c14", "--after", &row2_str, "--kb", &kb_str],
            None,
        )?;
        assert_eq!(c_again, 0, "{again}");
        let non_state: Vec<&str> = again
            .lines()
            .filter(|line| !line.starts_with("# session="))
            .collect();
        assert!(
            non_state.is_empty(),
            "duplicate rows printed: {non_state:?}"
        );
    }
    Ok(())
}

fn parse_row_number(output: &str) -> TestResult<usize> {
    let state = output
        .lines()
        .find(|line| line.starts_with("# session="))
        .ok_or_else(|| format!("missing state line: {output}"))?;
    let token = state
        .split_whitespace()
        .find_map(|word| word.strip_prefix("row="))
        .ok_or_else(|| format!("missing row= token: {state}"))?;
    Ok(token.parse()?)
}
