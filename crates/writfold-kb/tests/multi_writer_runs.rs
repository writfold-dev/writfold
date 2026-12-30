//! #1776 acceptance tests: write-once run state changes under `runs/<run>/state/`,
//! union fold (`state_of`, `frees_key`, `close_incomplete`), no machine path in
//! tracked sidecars, and `resume RUN --here` local binding.
mod support;

use std::path::{Path, PathBuf};
use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_kb::write::status::SetStatus;

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn clone_pair(w: &World) -> TestResult<(PathBuf, World, World)> {
    let bare = w.base.join("origin.git");
    git(
        &w.base,
        &["init", "--bare", "-q", bare.to_str().ok_or("utf8")?],
    )?;
    git(
        &w.kb,
        &["remote", "add", "origin", bare.to_str().ok_or("utf8")?],
    )?;
    git(&w.kb, &["add", "-A"])?;
    let _ = git(&w.kb, &["commit", "-q", "-m", "init"]);
    git(&w.kb, &["push", "-q", "-u", "origin", "HEAD"])?;
    let kb_a = w.base.join("clone-a");
    let kb_b = w.base.join("clone-b");
    for dst in [&kb_a, &kb_b] {
        git(
            &w.base,
            &[
                "clone",
                "-q",
                bare.to_str().ok_or("utf8")?,
                dst.to_str().ok_or("utf8")?,
            ],
        )?;
        git(dst, &["config", "user.name", "Test"])?;
        git(dst, &["config", "user.email", "test@example.test"])?;
    }
    let mk = |kb: PathBuf| World {
        base: w.base.clone(),
        kb,
        code: w.code.clone(),
        dir: None,
    };
    Ok((bare, mk(kb_a), mk(kb_b)))
}

fn commit_all(kb: &Path, msg: &str) -> TestResult {
    git(kb, &["add", "-A"])?;
    git(kb, &["commit", "-q", "-m", msg])?;
    Ok(())
}

fn set_state(
    w: &World,
    run: &str,
    to: &str,
    note: Option<&str>,
    incomplete: bool,
    at: i64,
) -> TestResult<(String, u8)> {
    let mut req = w.request(Verb::Write(Write::SetStatus(SetStatus {
        target: run.into(),
        state: to.into(),
        by: None,
        superseded_by: None,
        note: note.map(str::to_owned),
        commit: None,
        evidence: None,
        run: None,
        repo: None,
        incomplete,
    })));
    req.now = Some(at);
    w.run(&req)
}

fn add_checkpoint(w: &World, run: &str, note: &str, at: i64) -> TestResult<(String, u8)> {
    let mut req = w.request(Verb::Write(Write::Checkpoint(Checkpoint {
        run: Some(run.into()),
        new_run: None,
        note: note.into(),
        artifacts: Vec::new(),
    })));
    req.now = Some(at);
    w.run(&req)
}

fn create_run(w: &World, key: Option<&str>, note: &str, at: i64) -> TestResult<String> {
    let mut req = w.request(Verb::Write(Write::Checkpoint(Checkpoint {
        run: None,
        new_run: Some(NewRun {
            project: "proj".into(),
            task: "multi-writer task".into(),
            mode: Some("authoring".into()),
            key: key.map(str::to_owned),
        }),
        note: note.into(),
        artifacts: Vec::new(),
    })));
    req.now = Some(at);
    let (out, code) = w.run(&req)?;
    assert_eq!(code, 0, "create run failed: {out}");
    let id = out
        .lines()
        .find_map(|l| l.split_whitespace().find(|t| t.starts_with("run-")))
        .ok_or_else(|| format!("no run id in: {out}"))?
        .to_owned();
    Ok(id)
}

#[test]
fn concurrent_closes_merge_cleanly_in_both_orders_and_incomplete_dominates() -> TestResult {
    let w = world(&[])?;
    let run = create_run(&w, None, "initial work", NOW)?;
    let (_, a, b) = clone_pair(&w)?;
    assert_eq!(
        set_state(&a, &run, "closed", Some("done A"), false, NOW + 10)?.1,
        0
    );
    commit_all(&a.kb, "close A")?;
    assert_eq!(
        set_state(&b, &run, "closed", Some("stopped B"), true, NOW + 11)?.1,
        0
    );
    commit_all(&b.kb, "close B incomplete")?;
    // Push A, pull into B (no conflict in writfold-run.json!), push B, pull into A.
    git(&a.kb, &["push", "-q"])?;
    git(&b.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    git(&b.kb, &["push", "-q"])?;
    git(&a.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    for side in [&a, &b] {
        let (runs_out, code) = side.run(&side.request(Verb::Runs {
            open: false,
            project: None,
            plan: false,
            key: None,
        }))?;
        assert_eq!(code, 0, "{runs_out}");
        assert!(
            runs_out.contains("[closed]"),
            "expected [closed]: {runs_out}"
        );
        assert!(
            !runs_out.contains("!unseen:"),
            "no unseen records expected: {runs_out}"
        );
        assert!(
            runs_out.contains("!incomplete"),
            "incomplete must dominate complete: {runs_out}"
        );
    }
    Ok(())
}

#[test]
fn close_vs_entry_shows_unseen_and_second_close_clears_it() -> TestResult {
    let w = world(&[])?;
    let run = create_run(&w, None, "initial work", NOW)?;
    let (_, a, b) = clone_pair(&w)?;
    assert_eq!(
        set_state(&a, &run, "closed", Some("done"), false, NOW + 10)?.1,
        0
    );
    commit_all(&a.kb, "close A")?;
    assert_eq!(
        add_checkpoint(&b, &run, "extra note from B", NOW + 12)?.1,
        0
    );
    commit_all(&b.kb, "entry B")?;
    git(&a.kb, &["push", "-q"])?;
    git(&b.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    git(&b.kb, &["push", "-q"])?;
    git(&a.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    for side in [&a, &b] {
        let (runs_out, _) = side.run(&side.request(Verb::Runs {
            open: false,
            project: None,
            plan: false,
            key: None,
        }))?;
        assert!(
            runs_out.contains("[closed]") && runs_out.contains("!unseen:1"),
            "{runs_out}"
        );
        let (res_out, _) = side.run(&side.request(Verb::Resume {
            run: Some(run.clone()),
        }))?;
        assert!(
            res_out.contains("!unseen:1") && res_out.contains("checkpoints/"),
            "{res_out}"
        );
        let (brief_out, _) = side.run(&side.request(Verb::Brief {
            project: None,
            all: false,
        }))?;
        assert!(brief_out.contains("!unseen:1"), "{brief_out}");
    }
    // Second close covers the unseen record and clears !unseen.
    assert_eq!(
        set_state(&a, &run, "closed", Some("covering B"), false, NOW + 20)?.1,
        0
    );
    let (after, _) = a.run(&a.request(Verb::Runs {
        open: false,
        project: None,
        plan: false,
        key: None,
    }))?;
    assert!(
        after.contains("[closed]") && !after.contains("!unseen"),
        "{after}"
    );
    Ok(())
}

#[test]
fn both_clones_add_and_close_independently_still_reads_unseen() -> TestResult {
    let w = world(&[])?;
    let run = create_run(&w, None, "start", NOW)?;
    let (_, a, b) = clone_pair(&w)?;
    assert_eq!(add_checkpoint(&a, &run, "work on A", NOW + 5)?.1, 0);
    assert_eq!(
        set_state(&a, &run, "closed", Some("close A"), false, NOW + 6)?.1,
        0
    );
    commit_all(&a.kb, "A work+close")?;
    assert_eq!(add_checkpoint(&b, &run, "work on B", NOW + 7)?.1, 0);
    assert_eq!(
        set_state(&b, &run, "closed", Some("close B"), false, NOW + 8)?.1,
        0
    );
    commit_all(&b.kb, "B work+close")?;
    git(&a.kb, &["push", "-q"])?;
    git(&b.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    git(&b.kb, &["push", "-q"])?;
    git(&a.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    // Each record was seen by one close, but neither deciding close saw both!
    for side in [&a, &b] {
        let (out, _) = side.run(&side.request(Verb::Runs {
            open: false,
            project: None,
            plan: false,
            key: None,
        }))?;
        assert!(
            out.contains("[closed]") && out.contains("!unseen:2"),
            "{out}"
        );
    }
    Ok(())
}

#[test]
fn closed_unseen_keeps_key_until_second_close() -> TestResult {
    let w = world(&[])?;
    let run = create_run(&w, Some("issue-42"), "start", NOW)?;
    let (_, a, b) = clone_pair(&w)?;
    assert_eq!(
        set_state(&a, &run, "closed", Some("close A"), false, NOW + 5)?.1,
        0
    );
    commit_all(&a.kb, "close A")?;
    assert_eq!(add_checkpoint(&b, &run, "extra on B", NOW + 6)?.1, 0);
    commit_all(&b.kb, "entry B")?;
    git(&a.kb, &["push", "-q"])?;
    git(&b.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    // Opening a new run for key "issue-42" must be refused and name the run.
    let mut open_new = b.request(Verb::Write(Write::Checkpoint(Checkpoint {
        run: None,
        new_run: Some(NewRun {
            project: "proj".into(),
            task: "second attempt".into(),
            mode: Some("authoring".into()),
            key: Some("issue-42".into()),
        }),
        note: "new run".into(),
        artifacts: Vec::new(),
    })));
    open_new.now = Some(NOW + 10);
    let err = b.run(&open_new);
    let refused = match err {
        Err(e) => e.to_string(),
        Ok((out, code)) => {
            assert_ne!(code, 0, "expected refusal: {out}");
            out
        }
    };
    assert!(
        refused.contains(&run),
        "refusal should name {run}: {refused}"
    );
    // After a second close covering the unseen entry, a new run for the key succeeds.
    assert_eq!(
        set_state(&b, &run, "closed", Some("cover B"), false, NOW + 15)?.1,
        0
    );
    let (ok_out, code) = b.run(&open_new)?;
    assert_eq!(code, 0, "new run after full close should succeed: {ok_out}");
    Ok(())
}

#[test]
fn unseen_detects_every_record_kind_under_run_dir() -> TestResult {
    let w = world(&[])?;
    let run = create_run(&w, None, "start", NOW)?;
    assert_eq!(
        set_state(&w, &run, "closed", Some("done"), false, NOW + 5)?.1,
        0
    );
    let rel = writfold_kb::runs::find_dir(&w.kb, &run).ok_or("run dir")?;
    let run_dir = w.kb.join(rel);
    let samples = [
        "checkpoints/20261230T000001Z-111111.md",
        "plan/done-work.1~a~12345678.json",
        "gates/unit-1.json",
        "statements/unit-1.json",
        "covers/check-1.json",
        "observed/obs-1.json",
        "deliveries/d1/delivery.json",
        "invocations/inv-1.json",
    ];
    for sample in samples {
        put(&run_dir.join(sample), "{}\n")?;
        let (out, _) = w.run(&w.request(Verb::Runs {
            open: false,
            project: None,
            plan: false,
            key: None,
        }))?;
        assert!(
            out.contains("!unseen:1"),
            "expected !unseen:1 for {sample}: {out}"
        );
        assert!(out.contains(sample), "expected {sample} named in: {out}");
        std::fs::remove_file(run_dir.join(sample))?;
    }
    Ok(())
}

#[test]
fn new_run_has_no_absolute_path_and_resume_here_binds_locally() -> TestResult {
    let w = world(&[])?;
    let run = create_run(&w, None, "start", NOW)?;
    let rel = writfold_kb::runs::find_dir(&w.kb, &run).ok_or("run dir")?;
    let sidecar_path = w.kb.join(&rel).join("writfold-run.json");
    let sidecar_text = std::fs::read_to_string(&sidecar_path)?;
    assert!(
        !sidecar_text.contains("worktree"),
        "tracked sidecar must not store worktree: {sidecar_text}"
    );
    assert!(
        !sidecar_text.contains(&w.code.to_string_lossy().to_string()),
        "no abs path: {sidecar_text}"
    );
    let (lint_out, lint_code) = w.run(&w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: true,
        records: true,
        rename: None,
    }))?;
    assert_eq!(
        lint_code, 0,
        "new run should pass lint --records --deny-warnings: {lint_out}"
    );
    // Fresh clone: `resume RUN --here` binds local worktree without modifying tracked files.
    let (_, a, _) = clone_pair(&w)?;
    let mut req = a.request(Verb::Attach { run: run.clone() });
    req.cwd = a.code.clone();
    let (res_out, code) = a.run(&req)?;
    assert_eq!(code, 0, "resume --here failed: {res_out}");
    assert!(
        res_out.contains("worktree=<WORLD>/demo-service"),
        "should show bound worktree: {res_out}"
    );
    let status = git(&a.kb, &["status", "--porcelain"])?;
    assert!(
        status.trim().is_empty(),
        "resume --here changed tracked files: {status}"
    );
    // Lint flags a sidecar that carries an absolute machine path.
    put(
        &sidecar_path,
        "{\"schema\":\"writfold-run/1\",\"run_id\":\"r\",\"state\":\"open\",\"worktree\":\"/tmp/host-only\"}\n",
    )?;
    let mut bad_req = w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: true,
        records: true,
        rename: None,
    });
    bad_req.json = true;
    let (bad_lint, bad_code) = w.run(&bad_req)?;
    assert_ne!(
        bad_code, 0,
        "expected lint warning on absolute worktree path: {bad_lint}"
    );
    assert!(bad_lint.contains("run.machine-path"), "{bad_lint}");
    Ok(())
}
