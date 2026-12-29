//! Fault boundaries: after each receipt publication, before judgment.
use super::{
    MAIN, Receive, TestResult, Verb, commit, fs, gate, git, put, request, runs, setup, update,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use writfold_kb::write::Step;

const CHILD: &str = "WRITFOLD_RECEIVE_CHILD";
const STOP: &str = "WRITFOLD_RECEIVE_STOP";

fn stop(step: Step) {
    static WRITES: AtomicUsize = AtomicUsize::new(0);
    if step == Step::Unlocked {
        let completed = WRITES.fetch_add(1, Ordering::SeqCst);
        if std::env::var(STOP).ok() == Some(completed.to_string()) {
            std::process::abort();
        }
    }
}

#[test]
fn child() -> TestResult {
    let Ok(base) = std::env::var(CHILD) else {
        return Ok(());
    };
    let base = PathBuf::from(base);
    let code = base.join("demo-service");
    let r = Receive {
        protected: MAIN.into(),
        old: git(&code, &["rev-parse", MAIN])?,
        candidate: git(&code, &["rev-parse", "HEAD"])?,
        repo: Some(code),
        project: None,
        objects: None,
        base: None,
    };
    let req = writfold_kb::Request {
        verb: Verb::HandoffReceive(r),
        kb: Some(base.join("kb")),
        cwd: base,
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(super::support::NOW),
        probe: stop,
        contain: Default::default(),
    };
    println!("{}", writfold_kb::run(&req)?.text);
    Ok(())
}

#[test]
fn interrupted_between_gates_or_before_judgment_never_accepts_and_retry_starts_over() -> TestResult
{
    use std::os::unix::process::ExitStatusExt;
    for count in [1, 2] {
        let w = setup(&["unit", "other"])?;
        put(
            &w.code.join(".writfold/gates/other.toml"),
            &gate("other", "true"),
        )?;
        let r = update(&w)?;
        let output = Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "faults::child",
                "--nocapture",
                "--test-threads",
                "1",
            ])
            .env(CHILD, &w.base)
            .env(STOP, count.to_string())
            .env("TMPDIR", &w.base)
            .current_dir(&w.base)
            .output()?;
        assert_eq!(output.status.signal(), Some(6), "{output:?}");
        assert!(!String::from_utf8_lossy(&output.stdout).contains("received=yes"));
        let first = runs(&w.kb)?;
        assert_eq!(first.len(), 1);
        let dir = first.first().ok_or("first run")?.join("gates");
        assert_eq!(fs::read_dir(&dir)?.count(), count);
        let (text, exit) = w.run(&request(&w, &r))?;
        assert_eq!(exit, 0, "{text}");
        let second = runs(&w.kb)?;
        assert_eq!(second.len(), 2);
        let retry = second.iter().find(|d| !first.contains(d)).ok_or("retry")?;
        assert_eq!(fs::read_dir(retry.join("gates"))?.count(), 2);
        assert_eq!(fs::read_dir(&dir)?.count(), count);
    }
    Ok(())
}

/// A file error names the step it came from (#1305).
#[test]
fn a_file_error_says_which_step_met_it() -> TestResult {
    let w = setup(&["unit"])?;
    let update = update(&w)?;
    let missing = w.base.join("missing");
    let mut nowhere = update.clone();
    nowhere.repo = Some(missing.clone());
    let mut unstored = update;
    unstored.objects = Some(missing);
    for (r, step) in [
        (nowhere, "finding the repository"),
        (unstored, "finding the other object store"),
    ] {
        let err = writfold_kb::run(&request(&w, &r)).err().ok_or("ran")?;
        assert_eq!(err.exit_code(), 1, "{err}");
        let said = format!("filesystem: {step}: ");
        assert!(err.to_string().starts_with(&said), "{err}");
    }
    Ok(())
}

#[test]
fn operational_abort_is_not_a_judged_failure_and_cleans_the_checkout() -> TestResult {
    let w = setup(&["unit", "missing", "last"])?;
    let dir = w.code.join(".writfold/gates");
    put(
        &dir.join("missing.toml"),
        &super::UNIT
            .replace("unit", "missing")
            .replace("true", "writfold-missing-command"),
    )?;
    put(
        &dir.join("last.toml"),
        &gate("last", &format!("touch {}/last", w.base.display())),
    )?;
    let r = update(&w)?;
    let err = writfold_kb::run(&request(&w, &r))
        .err()
        .ok_or("reported a verdict")?;
    assert_eq!(err.exit_code(), 1, "{err}");
    assert!(
        err.to_string().contains("gate missing did not run"),
        "{err}"
    );
    assert!(!w.base.join("last").exists());
    let top = fs::read_to_string(w.base.join("ran"))?;
    assert!(!Path::new(top.trim()).parent().ok_or("scratch")?.exists());
    Ok(())
}

#[test]
fn a_complete_empty_policy_is_a_strict_refusal() -> TestResult {
    let w = setup(&[])?;
    let r = update(&w)?;
    let (text, exit) = w.run(&request(&w, &r))?;
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("refused: empty:") && text.contains("handoff=refused received=no"));
    assert!(!text.contains("this call ran"));
    Ok(())
}

#[test]
fn changes_to_this_gates_inputs_or_definition_cannot_pass() -> TestResult {
    for action in [
        "echo edited > .writfold/gates/unit.toml",
        "echo extra > .writfold/gates/config/added",
        "echo changed > .writfold/gates/config/file",
        "mv .writfold/gates/config files && ln -s ../../files .writfold/gates/config",
    ] {
        let w = setup(&["unit"])?;
        let dir = w.code.join(".writfold/gates");
        put(
            &dir.join("unit.toml"),
            &format!("{}inputs = [\"config/\"]\n", gate("unit", action)),
        )?;
        put(&dir.join("config/file"), "old")?;
        let r = update(&w)?;
        let (text, exit) = w.run(&request(&w, &r))?;
        assert_eq!(exit, 2, "{action}: {text}");
        assert!(text.contains("unit [refused] not-passed"), "{text}");
    }
    Ok(())
}

#[test]
fn a_passing_command_on_the_overlay_does_not_prove_the_candidates_scope() -> TestResult {
    let w = setup(&["unit"])?;
    let dir = w.code.join(".writfold/gates");
    put(
        &dir.join("unit.toml"),
        &super::UNIT.replace("src/ledger.rs", ".writfold/**"),
    )?;
    let mut r = update(&w)?;
    put(&dir.join("unit.toml"), "different")?;
    r.candidate = commit(&w.code)?;
    let (text, exit) = w.run(&request(&w, &r))?;
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("unit [refused] stale"), "{text}");
    Ok(())
}

#[test]
fn unread_evidence_in_the_new_run_keeps_the_strict_refusal() -> TestResult {
    let w = setup(&["unit"])?;
    // Test-only injection: a trusted fixture can reach the KB, unlike code
    // that a receiver must isolate in a real deployment.
    let script = format!(
        "cd {} && run=$(cat .git/writfold/current-run) && dir=$(find runs -maxdepth 2 -type d -name $run | head -n 1) && mkdir -p $dir/gates && echo broken > $dir/gates/extra.json",
        w.kb.display()
    );
    put(
        &w.code.join(".writfold/gates/unit.toml"),
        &gate("unit", &script),
    )?;
    let r = update(&w)?;
    let (text, exit) = w.run(&request(&w, &r))?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("refused: incomplete:") && text.contains("extra.json"),
        "{text}"
    );
    assert!(text.contains("handoff=refused received=no"));
    Ok(())
}
