//! The commits a brief lists since the last checkpoint: from the time it
//! was recorded, whatever the time is now.
mod support;

use std::process::Command;
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};

/// A commit of one new file, made and dated `at`.
fn commit(w: &World, name: &str, at: &str) -> TestResult {
    std::fs::write(w.kb.join(format!("{name}.md")), name)?;
    for args in [vec!["add", "-A"], vec!["commit", "-q", "-m", name]] {
        let done = Command::new("git")
            .current_dir(&w.kb)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
            .env("GIT_COMMITTER_NAME", "Fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
            .env("GIT_AUTHOR_DATE", at)
            .env("GIT_COMMITTER_DATE", at)
            .args(["-c", "commit.gpgsign=false"])
            .args(&args)
            .status()?;
        assert!(done.success(), "git {args:?}");
    }
    Ok(())
}

#[test]
fn a_brief_lists_the_commits_from_the_checkpoints_time() -> TestResult {
    let w = world(&[])?;
    // The harness's clock is at midnight of 2026-11-11; the checkpoint is
    // recorded an hour later.
    commit(&w, "just-before", "2026-11-11T00:59:59Z")?;
    commit(&w, "at-its-time", "2026-11-11T01:00:00Z")?;
    commit(&w, "that-evening", "2026-11-11T23:59:59Z")?;
    let note = Write::Checkpoint(Checkpoint {
        artifacts: Vec::new(),
        run: None,
        new_run: Some(NewRun {
            project: "harbor".into(),
            task: "Look".into(),
            mode: None,
            key: None,
        }),
        note: "start".into(),
    });
    let mut request = w.request(Verb::Write(note));
    request.now = Some(NOW + 3600);
    let (text, code) = w.run(&request)?;
    assert_eq!(code, 0, "{text}");
    let (text, code) = w.run(&w.request(Verb::Brief {
        project: None,
        all: true,
    }))?;
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("commits listed since 2026-11-11T01:00:00Z"),
        "{text}"
    );
    for listed in ["at-its-time", "that-evening"] {
        assert!(text.contains(listed), "{listed} is missing:\n{text}");
    }
    assert!(!text.contains("just-before"), "{text}");
    Ok(())
}
