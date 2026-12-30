//! Acceptance tests for #1774 (create-only checkpoint entry files under
//! `runs/.../checkpoints/`) and #1825 (month-foldered new runs
//! `runs/<YYYY-MM>/<run id>/`).
mod support;

use std::path::Path;
use support::{NOW, TestResult, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::plan::PlanVerb;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};

fn run_verb(kb: &Path, cwd: &Path, verb: Verb, now: i64) -> TestResult<(String, u8)> {
    let req = writfold_kb::Request {
        verb,
        kb: Some(kb.to_path_buf()),
        cwd: cwd.to_path_buf(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(now),
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    };
    let out = writfold_kb::run(&req)?;
    Ok((out.text, out.exit))
}

fn clone_pair(kb: &Path, base: &Path) -> TestResult<(std::path::PathBuf, std::path::PathBuf)> {
    let bare = base.join("origin.git");
    git(
        base,
        &[
            "clone",
            "--bare",
            "-q",
            &kb.display().to_string(),
            &bare.display().to_string(),
        ],
    )?;
    let a = base.join("clone-a");
    let b = base.join("clone-b");
    for dst in [&a, &b] {
        git(
            base,
            &[
                "clone",
                "-q",
                &bare.display().to_string(),
                &dst.display().to_string(),
            ],
        )?;
        git(dst, &["config", "user.name", "Tester"])?;
        git(dst, &["config", "user.email", "tester@example.invalid"])?;
    }
    Ok((a, b))
}

#[test]
fn two_clones_adding_checkpoints_merge_without_conflict_in_both_orders() -> TestResult {
    let w = world(&[])?;
    let (a, b) = clone_pair(&w.kb, &w.base)?;
    let fixture = "run-20261101T090000Z-a1b2c3";
    // Clone A adds entry at NOW + 10; clone B adds entry at NOW + 20.
    let add = |dir: &Path, note: &str, at: i64| -> TestResult {
        let (_, exit) = run_verb(
            dir,
            dir,
            Verb::Write(Write::Checkpoint(Checkpoint {
                run: Some(fixture.into()),
                new_run: None,
                note: note.into(),
                artifacts: Vec::new(),
            })),
            at,
        )?;
        assert_eq!(exit, 0);
        git(dir, &["add", "-A"])?;
        git(dir, &["commit", "-qm", note])?;
        Ok(())
    };
    add(&a, "Entry from clone A", NOW + 10)?;
    add(&b, "Entry from clone B", NOW + 20)?;
    git(&a, &["push", "-q", "origin", "HEAD"])?;
    // Merge order 1: B pulls A (no conflict).
    git(&b, &["fetch", "-q", "origin"])?;
    git(&b, &["merge", "-q", "--no-edit", "origin/main"])?;
    git(&b, &["push", "-q", "origin", "HEAD"])?;
    // Merge order 2: A pulls B (fast-forward / clean).
    git(&a, &["pull", "-q", "--no-edit", "origin", "main"])?;
    let (ta, _) = run_verb(
        &a,
        &a,
        Verb::Timeline {
            target: fixture.into(),
        },
        NOW + 30,
    )?;
    let (tb, _) = run_verb(
        &b,
        &b,
        Verb::Timeline {
            target: fixture.into(),
        },
        NOW + 30,
    )?;
    assert!(
        ta.contains("Entry from clone A") && ta.contains("Entry from clone B"),
        "{ta}"
    );
    assert_eq!(
        ta.lines()
            .filter(|l| l.starts_with("checkpoint "))
            .collect::<Vec<_>>(),
        tb.lines()
            .filter(|l| l.starts_with("checkpoint "))
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn ten_writers_across_two_clones_lose_no_entries_and_never_conflict() -> TestResult {
    let w = world(&[])?;
    let (a, b) = clone_pair(&w.kb, &w.base)?;
    let fixture = "run-20261101T090000Z-a1b2c3";
    for writer in 0..5 {
        let note_a = format!("Writer A{writer} entry");
        let note_b = format!("Writer B{writer} entry");
        run_verb(
            &a,
            &a,
            Verb::Write(Write::Checkpoint(Checkpoint {
                run: Some(fixture.into()),
                new_run: None,
                note: note_a.clone(),
                artifacts: Vec::new(),
            })),
            NOW + 100 + writer * 2,
        )?;
        run_verb(
            &b,
            &b,
            Verb::Write(Write::Checkpoint(Checkpoint {
                run: Some(fixture.into()),
                new_run: None,
                note: note_b.clone(),
                artifacts: Vec::new(),
            })),
            NOW + 101 + writer * 2,
        )?;
    }
    git(&a, &["add", "-A"])?;
    git(&a, &["commit", "-qm", "batch a"])?;
    git(&a, &["push", "-q", "origin", "HEAD"])?;
    git(&b, &["add", "-A"])?;
    git(&b, &["commit", "-qm", "batch b"])?;
    git(&b, &["fetch", "-q", "origin"])?;
    git(&b, &["merge", "-q", "--no-edit", "origin/main"])?;
    let (timeline, exit) = run_verb(
        &b,
        &b,
        Verb::Timeline {
            target: fixture.into(),
        },
        NOW + 200,
    )?;
    assert_eq!(exit, 0, "{timeline}");
    assert!(timeline.contains("checkpoints=12"), "{timeline}");
    for writer in 0..5 {
        assert!(timeline.contains(&format!("Writer A{writer} entry")));
        assert!(timeline.contains(&format!("Writer B{writer} entry")));
    }
    Ok(())
}

fn check_run_verbs(kb: &Path, code: &Path, id: &str) -> TestResult {
    let (packet, exit) = run_verb(
        kb,
        kb,
        Verb::Packet {
            run: Some(id.into()),
        },
        NOW + 10,
    )?;
    assert_eq!(exit, 0, "{id}: {packet}");
    assert!(packet.contains("coverage=complete"), "{id}: {packet}");
    let (resume, exit) = run_verb(
        kb,
        kb,
        Verb::Resume {
            run: Some(id.into()),
        },
        NOW + 10,
    )?;
    assert_eq!(exit, 0, "{id}: {resume}");
    let (tl, exit) = run_verb(kb, kb, Verb::Timeline { target: id.into() }, NOW + 10)?;
    assert_eq!(exit, 0, "{id}: {tl}");
    let (ps, exit) = run_verb(
        kb,
        code,
        Verb::Plan(PlanVerb::Status {
            gates: false,
            run: Some(id.into()),
            repo: Some(code.to_path_buf()),
        }),
        NOW + 10,
    )?;
    assert_eq!(exit, 2, "{id}: {ps}");
    assert!(ps.contains("reason=no-plan"), "{id}: {ps}");
    let (gs, exit) = run_verb(
        kb,
        code,
        Verb::Gate(GateVerb::Status {
            run: Some(id.into()),
            repo: Some(code.to_path_buf()),
        }),
        NOW + 10,
    )?;
    assert_eq!(exit, 2, "{id}: {gs}");
    assert!(gs.contains("reason=no-gates"), "{id}: {gs}");
    Ok(())
}

fn check_kb_wide_verbs(kb: &Path, legacy: &str, new_id: &str) -> TestResult {
    let (runs_out, exit) = run_verb(
        kb,
        kb,
        Verb::Runs {
            open: false,
            project: None,
            plan: false,
            key: None,
        },
        NOW + 10,
    )?;
    assert_eq!(exit, 0);
    assert!(
        runs_out.contains(legacy) && runs_out.contains(new_id),
        "{runs_out}"
    );
    let (brief, exit) = run_verb(
        kb,
        kb,
        Verb::Brief {
            project: None,
            all: true,
        },
        NOW + 10,
    )?;
    assert_eq!(exit, 0, "{brief}");
    assert!(brief.contains("First entry in month run"), "{brief}");
    let (found, exit) = run_verb(
        kb,
        kb,
        Verb::Find {
            text: "Month folder task".into(),
            filter: writfold_kb::verbs::find::Filter {
                kinds: vec!["run".into()],
                ..Default::default()
            },
            signatures: false,
        },
        NOW + 10,
    )?;
    assert_eq!(exit, 0, "{found}");
    assert!(found.contains(new_id), "{found}");
    let (lint, exit) = run_verb(
        kb,
        kb,
        Verb::Lint {
            paths: Vec::new(),
            repo: None,
            deny_warnings: false,
            records: true,
            rename: None,
        },
        NOW + 10,
    )?;
    assert_eq!(exit, 0, "{lint}");
    Ok(())
}

#[test]
fn mixed_legacy_and_month_folder_runs_work_across_all_verbs_and_packet() -> TestResult {
    let w = world(&[])?;
    let legacy = "run-20261101T090000Z-a1b2c3";
    let (_, exit) = run_verb(
        &w.kb,
        &w.kb,
        Verb::Write(Write::Checkpoint(Checkpoint {
            run: Some(legacy.into()),
            new_run: None,
            note: "Third entry in legacy run".into(),
            artifacts: Vec::new(),
        })),
        NOW,
    )?;
    assert_eq!(exit, 0);
    let (started, exit) = run_verb(
        &w.kb,
        &w.code,
        Verb::Write(Write::Checkpoint(Checkpoint {
            run: None,
            new_run: Some(NewRun {
                project: "harbor".into(),
                task: "Month folder task".into(),
                mode: None,
                key: None,
            }),
            note: "First entry in month run".into(),
            artifacts: Vec::new(),
        })),
        NOW + 5,
    )?;
    assert_eq!(exit, 0, "{started}");
    let new_id = writfold_kb::runs::list_dirs(&w.kb)?
        .into_iter()
        .map(|(id, _)| id)
        .find(|id| id != legacy)
        .ok_or("new run")?;
    let new_dir = writfold_kb::runs::dir_of(&w.kb, &new_id);
    assert_eq!(new_dir, format!("runs/2026-11/{new_id}"));
    assert!(!w.kb.join(&new_dir).join("checkpoint.md").exists());
    for id in [legacy, new_id.as_str()] {
        check_run_verbs(&w.kb, &w.code, id)?;
    }
    check_kb_wide_verbs(&w.kb, legacy, &new_id)
}

#[test]
fn two_clones_opening_runs_in_same_minute_merge_under_one_month_folder() -> TestResult {
    let w = world(&[])?;
    let (a, b) = clone_pair(&w.kb, &w.base)?;
    for (dir, task) in [(&a, "Task A"), (&b, "Task B")] {
        let (_, exit) = run_verb(
            dir,
            dir,
            Verb::Write(Write::Checkpoint(Checkpoint {
                run: None,
                new_run: Some(NewRun {
                    project: "harbor".into(),
                    task: task.into(),
                    mode: None,
                    key: None,
                }),
                note: format!("Start {task}"),
                artifacts: Vec::new(),
            })),
            NOW,
        )?;
        assert_eq!(exit, 0);
        git(dir, &["add", "-A"])?;
        git(dir, &["commit", "-qm", task])?;
    }
    git(&a, &["push", "-q", "origin", "HEAD"])?;
    git(&b, &["fetch", "-q", "origin"])?;
    git(&b, &["merge", "-q", "--no-edit", "origin/main"])?;
    let dirs = writfold_kb::runs::list_dirs(&b)?;
    let month_runs: Vec<_> = dirs
        .iter()
        .filter(|(_, rel)| rel.starts_with("runs/2026-11/"))
        .collect();
    assert_eq!(month_runs.len(), 2, "{dirs:?}");
    Ok(())
}

#[test]
fn unreadable_date_run_id_rejected_for_new_dir_while_legacy_custom_name_reads() -> TestResult {
    assert_eq!(writfold_kb::layout::new_run_dir("custom-run-name"), None);
    assert_eq!(
        writfold_kb::layout::new_run_dir("run-notadate-abc123"),
        None
    );
    assert_eq!(
        writfold_kb::layout::new_run_dir("run-20261229T000000Z-a1b2c3").as_deref(),
        Some("runs/2026-12/run-20261229T000000Z-a1b2c3")
    );
    let w = world(&[])?;
    let custom = w.kb.join("runs/custom-run-name");
    std::fs::create_dir_all(&custom)?;
    std::fs::write(
        custom.join("manifest.json"),
        "{\"schema_version\":1,\"run_id\":\"custom-run-name\",\"task\":\"Custom\",\"project\":\"harbor\",\"state\":\"open\"}\n",
    )?;
    let (res, exit) = run_verb(
        &w.kb,
        &w.kb,
        Verb::Resume {
            run: Some("custom-run-name".into()),
        },
        NOW,
    )?;
    assert_eq!(exit, 0, "{res}");
    assert!(res.contains("custom-run-name"), "{res}");
    Ok(())
}
