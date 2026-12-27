//! What a write leaves to the person, and what it does not run.
use super::{commits, committing, dirty, made, new_run, ticket};
use crate::support::{TestResult, git};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::run::Checkpoint;

#[test]
fn what_the_person_staged_is_left_to_them() -> TestResult {
    let w = committing()?;
    made(&w, new_run("Mine", "First."))?;
    let file = git(&w.kb, &["ls-files", "runs/*/checkpoint.md"])?;
    let file = file.lines().last().ok_or("no checkpoint")?.to_owned();
    let run = file.split('/').nth(1).ok_or("no run")?.to_owned();
    let path = w.kb.join(&file);
    std::fs::write(&path, std::fs::read_to_string(&path)? + "\nMy own line.\n")?;
    git(&w.kb, &["add", &file])?;
    let staged = git(&w.kb, &["diff", "--cached"])?;
    let before = commits(&w.kb)?;
    let said = made(
        &w,
        Write::Checkpoint(Checkpoint {
            artifacts: Vec::new(),
            run: Some(run),
            new_run: None,
            note: "Second.".into(),
        }),
    )?;
    assert!(said.contains("written, not committed:"), "{said}");
    assert!(said.contains("staged change"), "{said}");
    assert_eq!(commits(&w.kb)?, before);
    assert_eq!(git(&w.kb, &["diff", "--cached"])?, staged);
    let (lint, _) = w.run(&w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
    }))?;
    assert!(lint.contains("written, not committed ("), "{lint}");
    Ok(())
}

#[test]
fn a_change_after_the_write_is_never_committed_as_ours() -> TestResult {
    let w = committing()?;
    git(&w.kb, &["checkout", "-q", "--detach"])?;
    made(&w, ticket("HBR-123"))?;
    let file = git(&w.kb, &["status", "--porcelain", "--untracked-files=all"])?;
    let file = file.trim_start_matches("?? ").to_owned();
    let path = w.kb.join(&file);
    std::fs::write(&path, std::fs::read_to_string(&path)? + "\nBy hand.\n")?;
    git(&w.kb, &["checkout", "-q", "main"])?;
    let said = made(&w, new_run("After", "Next."))?;
    assert!(said.contains("changed after it was written"), "{said}");
    assert_eq!(dirty(&w)?, format!("?? {file}"));
    Ok(())
}

#[test]
fn a_held_index_gives_up_and_touches_nothing() -> TestResult {
    let w = committing()?;
    std::fs::write(w.kb.join(".git/index.lock"), "")?;
    let index = std::fs::read(w.kb.join(".git/index"))?;
    let before = commits(&w.kb)?;
    let said = made(&w, ticket("HBR-124"))?;
    assert!(said.contains("written, not committed:"), "{said}");
    assert_eq!(std::fs::read(w.kb.join(".git/index"))?, index);
    assert_eq!(commits(&w.kb)?, before);
    std::fs::remove_file(w.kb.join(".git/index.lock"))?;
    made(&w, new_run("After", "Next."))?;
    assert_eq!(commits(&w.kb)?, before + 2);
    assert_eq!(dirty(&w)?, "");
    Ok(())
}

#[test]
fn no_hook_runs_and_nothing_is_signed() -> TestResult {
    let w = committing()?;
    let ran = w.kb.join(".git/ran");
    for hook in [
        "pre-commit",
        "commit-msg",
        "post-commit",
        "reference-transaction",
    ] {
        let file = w.kb.join(".git/hooks").join(hook);
        std::fs::create_dir_all(w.kb.join(".git/hooks"))?;
        std::fs::write(
            &file,
            format!("#!/bin/sh\necho {hook} >> '{}'\n", ran.display()),
        )?;
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    }
    git(&w.kb, &["config", "commit.gpgsign", "true"])?;
    git(&w.kb, &["config", "gpg.program", "/nonexistent"])?;
    let said = made(&w, ticket("HBR-125"))?;
    assert!(said.contains("committed "), "{said}");
    assert!(!ran.exists(), "{}", std::fs::read_to_string(&ran)?);
    assert!(!git(&w.kb, &["cat-file", "commit", "HEAD"])?.contains("gpgsig"));
    Ok(())
}

#[test]
fn an_ignored_path_is_said_once_and_left() -> TestResult {
    let w = committing()?;
    std::fs::write(w.kb.join(".gitignore"), "runs/\n")?;
    git(&w.kb, &["add", ".gitignore"])?;
    git(&w.kb, &["commit", "-qm", "ignore"])?;
    let before = commits(&w.kb)?;
    let said = made(&w, new_run("Ignored", "Note."))?;
    assert!(said.contains("is ignored"), "{said}");
    assert_eq!(commits(&w.kb)?, before);
    let said = made(&w, ticket("HBR-126"))?;
    assert!(
        said.contains("committed ") && !said.contains("is ignored"),
        "{said}"
    );
    Ok(())
}
