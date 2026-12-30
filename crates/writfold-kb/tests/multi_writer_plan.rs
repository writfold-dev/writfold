//! #1775 acceptance tests: unique-named `done`/`skip` records, step counts once,
//! `saw`-based step windows, done + unseen skip (`complete-with-exceptions`),
//! unseen failing receipts on done steps, and backward compatibility with legacy
//! `done-<step>.json` files.
mod support;

use std::path::{Path, PathBuf};
use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::plan::PlanVerb;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};

const FLAG_GATE: &str = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"sh\", \"-c\", \"test -e .flag\"]\ntimeout_seconds = 30\nscope = [\"src/**\"]\n";
const REC_GATE: &str = "schema = \"writfold-gate/1\"\nid = \"backfill\"\nversion = 1\nclass = \"run-record\"\nrequire = [\"research.backfilled\"]\n";
const PLAN_TWO: &str = "schema = \"writfold-plan/1\"\nname = \"work\"\ndescription = \"two steps\"\nsteps = [\"check: unit\", \"finish:\"]\n";
const PLAN_REC: &str = "schema = \"writfold-plan/1\"\nname = \"work\"\ndescription = \"run-record\"\nsteps = [\"research: backfill\", \"implement: backfill\"]\n";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn clone_pair(w: &World) -> TestResult<(World, World)> {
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
    Ok((mk(kb_a), mk(kb_b)))
}

fn commit_all(kb: &Path, msg: &str) -> TestResult {
    git(kb, &["add", "-A"])?;
    git(kb, &["commit", "-q", "-m", msg])?;
    Ok(())
}

fn create_run(w: &World, at: i64) -> TestResult<String> {
    let mut req = w.request(Verb::Write(Write::Checkpoint(Checkpoint {
        run: None,
        new_run: Some(NewRun {
            project: "proj".into(),
            task: "plan work".into(),
            mode: Some("authoring".into()),
            key: None,
        }),
        note: "started".into(),
        artifacts: Vec::new(),
    })));
    req.now = Some(at);
    let (out, code) = w.run(&req)?;
    assert_eq!(code, 0, "{out}");
    Ok(out
        .lines()
        .find_map(|l| l.split_whitespace().find(|t| t.starts_with("run-")))
        .ok_or("no run id")?
        .to_owned())
}

fn add_cp(w: &World, run: &str, note: &str, at: i64) -> TestResult {
    let mut req = w.request(Verb::Write(Write::Checkpoint(Checkpoint {
        run: Some(run.into()),
        new_run: None,
        note: note.into(),
        artifacts: Vec::new(),
    })));
    req.now = Some(at);
    let (out, code) = w.run(&req)?;
    assert_eq!(code, 0, "{out}");
    Ok(())
}

fn plan_set(w: &World, run: &str, at: i64) -> TestResult {
    let mut req = w.request(Verb::Plan(PlanVerb::Set {
        template: Some("work".into()),
        from: None,
        run: Some(run.into()),
        repo: Some(w.code.clone()),
    }));
    req.now = Some(at);
    let (out, code) = w.run(&req)?;
    assert_eq!(code, 0, "{out}");
    Ok(())
}

fn gate_run(w: &World, run: &str, id: &str, at: i64) -> TestResult<(String, u8)> {
    let mut req = w.request(Verb::Gate(GateVerb::Run {
        id: id.into(),
        run: Some(run.into()),
        repo: Some(w.code.clone()),
        record: None,
        base: None,
    }));
    req.now = Some(at);
    w.run(&req)
}

fn advance(w: &World, run: &str, at: i64) -> TestResult<(String, u8)> {
    let mut req = w.request(Verb::Plan(PlanVerb::Advance {
        run: Some(run.into()),
        repo: Some(w.code.clone()),
    }));
    req.now = Some(at);
    w.run(&req)
}

fn skip(w: &World, run: &str, reason: &str, at: i64) -> TestResult<(String, u8)> {
    let mut req = w.operator_request(Verb::Plan(PlanVerb::Skip {
        reason: reason.into(),
        by: "owner".into(),
        run: Some(run.into()),
        repo: Some(w.code.clone()),
    }));
    req.now = Some(at);
    w.run(&req)
}

fn plan_status(w: &World, run: &str) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::Plan(PlanVerb::Status {
        run: Some(run.into()),
        repo: Some(w.code.clone()),
        gates: false,
    })))
}

#[test]
fn two_clones_close_same_step_without_conflict_and_step_counts_once() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), FLAG_GATE)?;
    put(&w.kb.join(".writfold/plans/work.toml"), PLAN_TWO)?;
    put(&w.code.join(".gitignore"), ".flag\n")?;
    git(&w.code, &["add", ".gitignore"])?;
    git(&w.code, &["commit", "-q", "-m", "ignore"])?;
    put(&w.code.join(".flag"), "ok\n")?;
    let run = create_run(&w, NOW)?;
    plan_set(&w, &run, NOW + 1)?;
    let (a, b) = clone_pair(&w)?;
    assert_eq!(gate_run(&a, &run, "unit", NOW + 10)?.1, 0);
    assert_eq!(advance(&a, &run, NOW + 11)?.1, 0);
    commit_all(&a.kb, "advance A")?;
    assert_eq!(gate_run(&b, &run, "unit", NOW + 12)?.1, 0);
    assert_eq!(advance(&b, &run, NOW + 13)?.1, 0);
    commit_all(&b.kb, "advance B")?;
    // Merge both ways without any add/add conflict!
    git(&a.kb, &["push", "-q"])?;
    git(&b.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    git(&b.kb, &["push", "-q"])?;
    git(&a.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    for side in [&a, &b] {
        let (out, code) = plan_status(side, &run)?;
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("done=1"), "step must count once: {out}");
        assert!(out.contains("2 records"), "both done records shown: {out}");
        assert!(
            out.contains("work#1/finish [current]"),
            "same next step: {out}"
        );
    }
    // Within one clone, advancing an already-done step is still refused.
    assert_eq!(advance(&a, &run, NOW + 20)?.1, 0); // advances `finish`
    assert!(advance(&a, &run, NOW + 21).is_err(), "no current step left");
    Ok(())
}

#[test]
fn saw_windows_keep_done_run_record_gate_fresh_and_exclude_both_clones_step1_entries() -> TestResult
{
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/backfill.toml"), REC_GATE)?;
    put(&w.kb.join(".writfold/plans/work.toml"), PLAN_REC)?;
    let run = create_run(&w, NOW)?;
    plan_set(&w, &run, NOW + 1)?;
    let (a, b) = clone_pair(&w)?;
    // Clone A writes 1 cited entry and closes step 1.
    add_cp(&a, &run, "read ⟦cite kind=src path=a.c⟧", NOW + 10)?;
    assert_eq!(gate_run(&a, &run, "backfill", NOW + 11)?.1, 0);
    assert_eq!(advance(&a, &run, NOW + 12)?.1, 0);
    commit_all(&a.kb, "A step 1")?;
    // Clone B writes 2 entries (1 cited) and closes step 1.
    add_cp(&b, &run, "note B1", NOW + 13)?;
    add_cp(&b, &run, "read ⟦cite kind=src path=b.c⟧", NOW + 14)?;
    assert_eq!(gate_run(&b, &run, "backfill", NOW + 15)?.1, 0);
    assert_eq!(advance(&b, &run, NOW + 16)?.1, 0);
    commit_all(&b.kb, "B step 1")?;
    git(&a.kb, &["push", "-q"])?;
    git(&b.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    // Step 1 stays done (NOT stale!), and step 2 has NO cited entry in its window yet.
    let (st, code) = plan_status(&b, &run)?;
    assert_eq!(code, 0, "{st}");
    assert!(
        st.contains("done=1") && !st.contains("!stale"),
        "step 1 must not be stale: {st}"
    );
    let (g2_fail, g2_code) = gate_run(&b, &run, "backfill", NOW + 20)?;
    assert_eq!(
        g2_code, 2,
        "step 2 window must exclude both clones' step-1 entries: {g2_fail}"
    );
    // Writing a cited entry for step 2 satisfies step 2's window.
    add_cp(&b, &run, "step 2 ⟦cite kind=src path=c.c⟧", NOW + 21)?;
    let (g2_pass, g2_ok) = gate_run(&b, &run, "backfill", NOW + 22)?;
    assert_eq!(g2_ok, 0, "step 2 should pass with its own entry: {g2_pass}");
    Ok(())
}

#[test]
fn done_stands_over_unseen_skip_and_summary_is_complete_with_exceptions() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), FLAG_GATE)?;
    put(&w.kb.join(".writfold/plans/work.toml"), PLAN_TWO)?;
    put(&w.code.join(".gitignore"), ".flag\n")?;
    git(&w.code, &["add", ".gitignore"])?;
    git(&w.code, &["commit", "-q", "-m", "ignore"])?;
    put(&w.code.join(".flag"), "ok\n")?;
    let run = create_run(&w, NOW)?;
    plan_set(&w, &run, NOW + 1)?;
    let (a, b) = clone_pair(&w)?;
    // A advances step 1; B skips step 1 unseen.
    assert_eq!(gate_run(&a, &run, "unit", NOW + 10)?.1, 0);
    assert_eq!(advance(&a, &run, NOW + 11)?.1, 0);
    commit_all(&a.kb, "A done")?;
    assert_eq!(skip(&b, &run, "not needed on B", NOW + 12)?.1, 0);
    commit_all(&b.kb, "B skip")?;
    git(&a.kb, &["push", "-q"])?;
    git(&b.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    // Advance step 2 on B so the whole plan is closed.
    assert_eq!(advance(&b, &run, NOW + 20)?.1, 0);
    let (st, code) = plan_status(&b, &run)?;
    assert_eq!(code, 0, "{st}");
    assert!(
        st.contains("work#1/check [done]"),
        "done stands over skip: {st}"
    );
    assert!(
        st.contains("set aside"),
        "unseen skip shown under done: {st}"
    );
    assert!(
        st.contains("complete-with-exceptions"),
        "unseen skip must prevent plain complete: {st}"
    );
    Ok(())
}

#[test]
fn done_step_with_unseen_failing_receipt_is_flagged_and_not_complete() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), FLAG_GATE)?;
    put(&w.kb.join(".writfold/plans/work.toml"), PLAN_TWO)?;
    put(&w.code.join(".gitignore"), ".flag\n")?;
    git(&w.code, &["add", ".gitignore"])?;
    git(&w.code, &["commit", "-q", "-m", "ignore"])?;
    put(&w.code.join(".flag"), "ok\n")?;
    let run = create_run(&w, NOW)?;
    plan_set(&w, &run, NOW + 1)?;
    let (a, b) = clone_pair(&w)?;
    // A passes unit and advances both steps.
    assert_eq!(gate_run(&a, &run, "unit", NOW + 10)?.1, 0);
    assert_eq!(advance(&a, &run, NOW + 11)?.1, 0);
    assert_eq!(advance(&a, &run, NOW + 12)?.1, 0);
    commit_all(&a.kb, "A done all")?;
    // B fails unit on the same tracked bytes (`.flag` is untracked/ignored).
    std::fs::remove_file(w.code.join(".flag"))?;
    assert_eq!(gate_run(&b, &run, "unit", NOW + 13)?.1, 2);
    commit_all(&b.kb, "B fail unit")?;
    git(&a.kb, &["push", "-q"])?;
    git(&b.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    let (st, _) = plan_status(&b, &run)?;
    assert!(
        st.contains("!failed:unit"),
        "step must be flagged !failed:unit: {st}"
    );
    assert!(st.contains("a receipt this done did not see"), "{st}");
    assert!(st.contains("failed=1"), "{st}");
    assert!(
        st.contains("complete-stale"),
        "plan must not read plain complete: {st}"
    );
    Ok(())
}

#[test]
fn done_and_skip_on_revised_route_and_legacy_done_name_both_read() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), FLAG_GATE)?;
    put(
        &w.kb.join(".writfold/plans/work.toml"),
        "schema = \"writfold-plan/1\"\nname = \"work\"\ndescription = \"two\"\nsteps = [\"first:\", \"second:\"]\n",
    )?;
    let run = create_run(&w, NOW)?;
    plan_set(&w, &run, NOW + 1)?;
    // Revise the route to swap order: second before first.
    let (before_st, _) = plan_status(&w, &run)?;
    let parent = before_st
        .split_whitespace()
        .find_map(|tok| tok.strip_prefix("parent="))
        .ok_or("no parent digest")?
        .to_owned();
    let mut rev_req = w.operator_request(Verb::Plan(PlanVerb::Revise {
        run: run.clone(),
        parent,
        steps: vec!["work#1/second".into(), "work#1/first".into()],
        reason: "do second first".into(),
        by: "owner".into(),
        repo: Some(w.code.clone()),
    }));
    rev_req.now = Some(NOW + 2);
    assert_eq!(w.run(&rev_req)?.1, 0);
    let (a, b) = clone_pair(&w)?;
    assert_eq!(advance(&a, &run, NOW + 10)?.1, 0);
    commit_all(&a.kb, "A done second")?;
    assert_eq!(skip(&b, &run, "skip on B", NOW + 11)?.1, 0);
    commit_all(&b.kb, "B skip second")?;
    git(&a.kb, &["push", "-q"])?;
    git(&b.kb, &["pull", "-q", "--no-rebase", "--no-edit"])?;
    // No reader stops on the revised route with done + skip!
    let (st, code) = plan_status(&b, &run)?;
    assert_eq!(code, 0, "{st}");
    assert!(st.contains("work#1/second [done]"), "{st}");
    assert!(st.contains("set aside"), "{st}");
    // Legacy `done-<step>.json` file (from an older binary without `~8hex` or `saw`) still reads!
    let rel = writfold_kb::runs::find_dir(&w.kb, &run).ok_or("run dir")?;
    let plan_dir = b.kb.join(rel).join("plan");
    let mut legacy_done = None;
    for entry in std::fs::read_dir(&plan_dir)? {
        let p = entry?.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with("done-work.1~second~") {
            let text = std::fs::read_to_string(&p)?;
            std::fs::remove_file(&p)?;
            let legacy_path = plan_dir.join("done-work.1~second.json");
            std::fs::write(&legacy_path, text)?;
            legacy_done = Some(legacy_path);
            break;
        }
    }
    assert!(legacy_done.is_some());
    let (legacy_st, legacy_code) = plan_status(&b, &run)?;
    assert_eq!(legacy_code, 0, "{legacy_st}");
    assert!(legacy_st.contains("work#1/second [done]"), "{legacy_st}");
    Ok(())
}
