//! `runs --idle AGE`: open runs whose last recorded write (created, the
//! last checkpoint, stamped file, policy pin or plan revision) is older than AGE.
mod support;

use serde_json::{Value, json};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::plan::PlanVerb;
use writfold_kb::write::Write;
use writfold_kb::write::close_idle::CloseIdle;

const FIXTURE: &str = "run-20261101T090000Z-a1b2c3";

fn run(w: &World, id: &str, project: &str, state: &str, created: &str) -> TestResult {
    let dir = w.kb.join("runs").join(id);
    std::fs::create_dir_all(&dir)?;
    let manifest = json!({"run_id": id, "task": "t", "project": project, "mode": "authoring",
        "state": state, "created": created});
    std::fs::write(dir.join("manifest.json"), manifest.to_string())?;
    Ok(())
}

fn idle(w: &World, age: &str, project: Option<&str>) -> TestResult<(Vec<(String, String)>, u8)> {
    let seconds = writfold_kb::verbs::runs::idle_age(age).ok_or("age")?;
    let mut request = w.request(Verb::RunsIdle {
        age: seconds,
        age_text: age.into(),
        project: project.map(str::to_owned),
        plan: false,
    });
    request.json = true;
    request.budget = writfold_kb::MAX_BUDGET;
    let output = writfold_kb::run(&request)?;
    let body: Value = serde_json::from_str(&output.text)?;
    let mut rows = Vec::new();
    for row in body["rows"].as_array().ok_or("rows")? {
        let more = row["more"].as_array().ok_or("more")?;
        let idle = more
            .iter()
            .find(|m| m["label"] == "idle")
            .ok_or("no idle line")?;
        rows.push((
            row["id"].as_str().ok_or("id")?.to_owned(),
            idle["text"].as_str().ok_or("text")?.to_owned(),
        ));
    }
    assert_eq!(
        body["trailer"]["counts"]["idle"].as_u64(),
        Some(rows.len() as u64)
    );
    Ok((rows, output.exit))
}

#[test]
fn the_last_checkpoint_and_the_boundary_second() -> TestResult {
    let w = world(&[])?;
    // The fixture run's last checkpoint is 2026-11-03T16:00:00Z, 7d 8h
    // before the test clock.
    let (rows, exit) = idle(&w, "7d", None)?;
    assert_eq!(exit, 0);
    assert_eq!(
        rows,
        [(
            FIXTURE.to_owned(),
            "7d since 2026-11-03T16:00:00Z (checkpoint)".to_owned()
        )]
    );
    assert_eq!(idle(&w, "633600s", None)?.0.len(), 0);
    assert_eq!(idle(&w, "633599s", None)?.0.len(), 1);
    let (rows, exit) = idle(&w, "8d", None)?;
    assert_eq!((rows.len(), exit), (0, 2));
    Ok(())
}

#[test]
fn stamped_files_closed_runs_projects_and_created() -> TestResult {
    let w = world(&[])?;
    let covered = "run-20261101T000000Z-c0c0c0";
    run(&w, covered, "harbor", "open", "2026-11-01T00:00:00Z")?;
    let covers = w.kb.join("runs").join(covered).join("covers");
    std::fs::create_dir_all(&covers)?;
    std::fs::write(
        covers.join("review.item-20261110T000000Z-a1b2c3.json"),
        "{}\n",
    )?;
    let quiet = "run-20261102T000000Z-d0d0d0";
    run(&w, quiet, "lantern", "open", "2026-11-02T00:00:00Z")?;
    let closed = "run-20261001T000000Z-e0e0e0";
    run(&w, closed, "harbor", "closed", "2026-10-01T00:00:00Z")?;
    let (rows, _) = idle(&w, "2d", None)?;
    let ids: Vec<&str> = rows.iter().map(|(id, _)| id.as_str()).collect();
    // Oldest first; the cover row keeps its run from being idle; a
    // closed run is never listed.
    assert_eq!(ids, [quiet, FIXTURE]);
    assert_eq!(rows[0].1, "9d since 2026-11-02T00:00:00Z (created)");
    let (rows, _) = idle(&w, "2d", Some("lantern"))?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, quiet);
    let (rows, _) = idle(&w, "12h", None)?;
    let covered_row = rows
        .iter()
        .find(|(id, _)| id == covered)
        .ok_or("covered run")?;
    assert_eq!(covered_row.1, "1d since 2026-11-10T00:00:00Z (cover)");
    Ok(())
}

#[test]
fn a_policy_pin_is_a_recorded_write() -> TestResult {
    let w = world(&[])?;
    let pinned = "run-20261101T000000Z-f0f0f0";
    run(&w, pinned, "harbor", "open", "2026-11-01T00:00:00Z")?;
    let policy = w.kb.join("runs").join(pinned).join("policy");
    std::fs::create_dir_all(&policy)?;
    let pin =
        json!({"schema": "writfold-policy-pin/1", "seq": 1, "recorded": "2026-11-09T12:00:00Z"});
    std::fs::write(policy.join("pin-1-0a1b2c3d.json"), pin.to_string())?;
    let (rows, _) = idle(&w, "12h", None)?;
    let row = rows
        .iter()
        .find(|(id, _)| id == pinned)
        .ok_or("pinned run")?;
    assert_eq!(row.1, "1d since 2026-11-09T12:00:00Z (policy pin)");
    let (rows, _) = idle(&w, "2d", None)?;
    assert!(rows.iter().all(|(id, _)| id != pinned), "{rows:?}");
    Ok(())
}

fn revised() -> TestResult<World> {
    let w = world(&[])?;
    let config = w.kb.join(".writfold");
    std::fs::create_dir_all(config.join("plans"))?;
    std::fs::write(
        config.join("runs.toml"),
        "schema = \"writfold-run-policy/1\"\nclose_requires = [\"step.met\"]\n",
    )?;
    std::fs::write(
        config.join("plans/change.toml"),
        "schema = \"writfold-plan/1\"\nname = \"change\"\nsteps = [\"build:\", \"check:\"]\n",
    )?;
    let mut set = w.request(Verb::Plan(PlanVerb::Set {
        template: Some("change".into()),
        from: None,
        run: Some(FIXTURE.into()),
        repo: Some(w.code.clone()),
    }));
    set.now = Some(NOW - 10);
    let (text, exit) = w.run(&set)?;
    assert_eq!(exit, 0, "{text}");
    let mut status = w.request(Verb::Plan(PlanVerb::Status {
        run: Some(FIXTURE.into()),
        repo: Some(w.code.clone()),
        gates: false,
    }));
    status.json = true;
    status.now = set.now;
    let body: Value = serde_json::from_str(&w.run(&status)?.0)?;
    let mut revise = w.request(Verb::Plan(PlanVerb::Revise {
        run: FIXTURE.into(),
        parent: body["trailer"]["parent"].as_str().ok_or("parent")?.into(),
        steps: vec!["change#1/check".into(), "change#1/build".into()],
        reason: "check first".into(),
        by: "owner".into(),
        repo: Some(w.code.clone()),
    }));
    revise.now = Some(NOW - 2);
    let (text, exit) = w.run(&revise)?;
    assert_eq!(exit, 0, "{text}");
    Ok(w)
}

#[test]
fn a_revision_resets_idle_age() -> TestResult {
    let w = revised()?;
    let mut request = w.request(Verb::RunsIdle {
        age: 2,
        age_text: "2s".into(),
        project: None,
        plan: true,
    });
    request.json = true;
    let (text, exit) = w.run(&request)?;
    let body: Value = serde_json::from_str(&text)?;
    assert_eq!(exit, 2, "{text}");
    assert_eq!(body["rows"], json!([]), "{text}");
    let (rows, _) = idle(&w, "1s", None)?;
    assert_eq!(
        rows,
        [(
            FIXTURE.into(),
            "2s since 2026-11-10T23:59:58Z (plan revision)".into()
        )]
    );
    Ok(())
}

#[test]
fn an_unverified_revision_timestamp_is_not_a_write() -> TestResult {
    let w = revised()?;
    let graph = writfold_kb::plan::fold::read(&w.kb, &format!("runs/{FIXTURE}"), FIXTURE);
    let (file, _, _) = graph.revisions.first().ok_or("no revision")?;
    let path = w.kb.join(file);
    let mut revision: Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    revision["recorded"] = json!("2026-11-11T00:00:00Z");
    std::fs::write(path, revision.to_string())?;
    let (rows, _) = idle(&w, "2s", None)?;
    assert_eq!(
        rows,
        [(
            FIXTURE.into(),
            "10s since 2026-11-10T23:59:50Z (policy pin)".into()
        )]
    );
    Ok(())
}

#[test]
fn a_revision_between_selection_and_the_second_close_stops_the_batch() -> TestResult {
    use std::path::PathBuf;
    use std::sync::OnceLock;
    use writfold_kb::error::KbError;
    use writfold_kb::write::Step;

    static MOVE: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    fn restore_revision(step: Step) {
        if step == Step::Locked
            && let Some((saved, path)) = MOVE.get()
            && saved.exists()
        {
            assert!(std::fs::rename(saved, path).is_ok());
        }
    }
    let w = revised()?;
    let older = "run-20261101T000000Z-eeeeee";
    run(&w, older, "harbor", "open", "2026-11-01T00:00:00Z")?;
    let mut set = w.request(Verb::Plan(PlanVerb::Set {
        template: Some("change".into()),
        from: None,
        run: Some(older.into()),
        repo: Some(w.code.clone()),
    }));
    set.now = Some(NOW - 20);
    let (text, exit) = w.run(&set)?;
    assert_eq!(exit, 0, "{text}");
    let graph = writfold_kb::plan::fold::read(&w.kb, &format!("runs/{FIXTURE}"), FIXTURE);
    let path = w.kb.join(&graph.revisions.first().ok_or("no revision")?.0);
    let saved = w.base.join("later");
    std::fs::rename(&path, &saved)?;
    MOVE.set((saved, path.clone()))
        .map_err(|p| format!("probe already set: {p:?}"))?;
    let mut request = w.request(Verb::Write(Write::CloseIdle(CloseIdle {
        age: "2s".into(),
        project: None,
        note: "cleanup".into(),
        dry_run: false,
    })));
    request.cwd = w.code.clone();
    request.probe = restore_revision;
    let result = writfold_kb::run(&request);
    assert!(path.exists(), "first publication not reached");
    assert!(!writfold_kb::runs::state::read_changes(&w.kb, &format!("runs/{older}")).is_empty());
    assert!(writfold_kb::runs::state::read_changes(&w.kb, &format!("runs/{FIXTURE}")).is_empty());
    assert!(matches!(result, Err(KbError::Refused(why)) if why.contains("revision")));
    Ok(())
}

#[test]
fn bulk_close_waits_for_the_revised_run_to_be_idle() -> TestResult {
    let w = revised()?;
    for (now, dry_run, expected) in [(NOW, true, 0), (NOW, false, 0), (NOW + 1, false, 1)] {
        let mut request = w.request(Verb::Write(Write::CloseIdle(CloseIdle {
            age: "2s".into(),
            project: None,
            note: "cleanup".into(),
            dry_run,
        })));
        request.cwd = w.code.clone();
        request.now = Some(now);
        request.json = true;
        let (text, exit) = w.run(&request)?;
        assert_eq!(exit, 0, "{text}");
        let body: Value = serde_json::from_str(&text)?;
        let counts = &body["trailer"]["counts"];
        assert_eq!(counts["idle"], expected, "{text}");
        assert_eq!(
            counts[if dry_run { "would-close" } else { "closed" }],
            expected,
            "{text}"
        );
        let closed =
            !writfold_kb::runs::state::read_changes(&w.kb, &format!("runs/{FIXTURE}")).is_empty();
        assert_eq!(closed, expected == 1);
    }
    Ok(())
}
