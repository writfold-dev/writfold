//! Writfold commits what it wrote (#1724, `spec/KbCommit.tla`). The child
//! test re-runs this binary to abort, or to act as the person, at a named
//! step of a write.
mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use support::{TestResult, World, git, world};
use writfold_kb::write::record::Ticket;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_kb::write::{Step, Write};
use writfold_kb::{Request, Verb};

const CHILD: &str = "WRITFOLD_KB_COMMIT_CHILD";
const SETTING: &str = "schema = \"writfold-kb/1\"\ncommit = \"each-write\"\nsign = false\n";

/// The fixture KB with the switch on and an identity of its own.
fn committing() -> TestResult<World> {
    let w = world(&[])?;
    std::fs::create_dir_all(w.kb.join(".writfold"))?;
    std::fs::write(w.kb.join(".writfold/kb.toml"), SETTING)?;
    git(&w.kb, &["config", "user.name", "Operator"])?;
    git(&w.kb, &["config", "user.email", "operator@example.invalid"])?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-qm", "switch on"])?;
    Ok(w)
}

fn new_run(task: &str, note: &str) -> Write {
    Write::Checkpoint(Checkpoint {
        artifacts: Vec::new(),
        run: None,
        new_run: Some(NewRun {
            project: "harbor".into(),
            task: task.into(),
            mode: None,
            key: None,
        }),
        note: note.into(),
    })
}

fn ticket(id: &str) -> Write {
    Write::Ticket(Ticket {
        ticket: id.into(),
        title: "Commit ticket".into(),
        assets: vec!["harbor-api".into()],
        ..Ticket::default()
    })
}

fn made(w: &World, write: Write) -> TestResult<String> {
    let (text, exit) = w.run(&w.request(Verb::Write(write)))?;
    if exit != 0 {
        return Err(text.into());
    }
    Ok(text)
}

/// What is not committed, the lock and note folders aside.
fn dirty(w: &World) -> TestResult<String> {
    git(&w.kb, &["status", "--porcelain", "--untracked-files=all"])
}

fn head_files(kb: &Path) -> TestResult<String> {
    git(kb, &["show", "--name-only", "--format=%B", "HEAD"])
}

fn commits(kb: &Path) -> TestResult<usize> {
    Ok(git(kb, &["rev-list", "--count", "HEAD"])?.parse()?)
}

fn notes(kb: &Path) -> usize {
    std::fs::read_dir(kb.join(".git/writfold/uncommitted")).map_or(0, |entries| entries.count())
}

/// At the step the environment names: die, or act as the person.
fn at(step: Step) {
    if std::env::var("WRITFOLD_KB_COMMIT_STEP").ok().as_deref() != Some(step.name()) {
        return;
    }
    match std::env::var("WRITFOLD_KB_COMMIT_ACT") {
        Ok(act) => {
            let kb = std::env::var(CHILD).unwrap_or_default();
            let done = Command::new("sh")
                .arg("-c")
                .arg(act)
                .current_dir(kb)
                .status();
            assert!(done.is_ok_and(|status| status.success()));
        }
        Err(_) => std::process::abort(),
    }
}

#[test]
fn child() -> TestResult {
    let (Ok(kb), Ok(what)) = (
        std::env::var(CHILD),
        std::env::var("WRITFOLD_KB_COMMIT_WRITE"),
    ) else {
        return Ok(());
    };
    let kb = PathBuf::from(kb);
    let write = match what.as_str() {
        "ticket" => ticket("HBR-130"),
        "artifact" => Write::Checkpoint(Checkpoint {
            artifacts: vec![std::env::var("WRITFOLD_KB_COMMIT_ARTIFACT")?],
            run: Some(std::env::var("WRITFOLD_KB_COMMIT_RUN")?),
            new_run: None,
            note: "With evidence.".into(),
        }),
        _ => new_run("Child", "From the child."),
    };
    let request = Request {
        verb: Verb::Write(write),
        kb: Some(kb.clone()),
        cwd: kb.clone(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(support::NOW),
        probe: at,
        contain: Default::default(),
    };
    let out = writfold_kb::run(&request)?;
    std::fs::write(kb.join(".git/child-said"), out.text)?;
    Ok(())
}

/// Run one write in a child that reaches `step`; with `act` the person's
/// command there, else the death of the writer.
fn child_at(w: &World, what: &str, step: Step, act: Option<&str>) -> TestResult<String> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["--exact", "child", "--nocapture", "--test-threads", "1"])
        .env(CHILD, &w.kb)
        .env("WRITFOLD_KB_COMMIT_WRITE", what)
        .env("WRITFOLD_KB_COMMIT_STEP", step.name())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(act) = act {
        command.env("WRITFOLD_KB_COMMIT_ACT", act);
    }
    let status = command.status()?;
    if act.is_some() && !status.success() {
        return Err("the child failed".into());
    }
    Ok(std::fs::read_to_string(w.kb.join(".git/child-said")).unwrap_or_default())
}

#[test]
fn each_write_is_one_commit_of_its_own_files() -> TestResult {
    let w = committing()?;
    let before = commits(&w.kb)?;
    let said = made(&w, new_run("One", "First."))?;
    assert!(said.contains("committed "), "{said}");
    assert!(!said.contains("commit it to share it"), "{said}");
    let said = made(&w, ticket("HBR-121"))?;
    assert!(said.contains("kb: record"), "{said}");
    assert_eq!(commits(&w.kb)?, before + 2);
    assert_eq!(dirty(&w)?, "");
    let head = head_files(&w.kb)?;
    assert!(
        head.contains("HBR-121") || head.contains("hbr-121"),
        "{head}"
    );
    assert!(!head.contains("runs/"), "{head}");
    assert_eq!(notes(&w.kb), 0);
    assert_eq!(git(&w.kb, &["for-each-ref", "refs/writfold"])?, "");
    Ok(())
}

#[test]
fn ten_writers_in_one_clone_share_no_commit() -> TestResult {
    let w = committing()?;
    let before = commits(&w.kb)?;
    let results: Vec<Result<(), String>> = std::thread::scope(|scope| {
        let writers: Vec<_> = (0..10)
            .map(|n| {
                let w = &w;
                scope.spawn(move || {
                    for i in 0..3 {
                        let write = new_run(&format!("writer {n} {i}"), "Work.");
                        let request = w.request(Verb::Write(write));
                        let session = format!("writer-{n}");
                        let out = writfold_kb::run_as(&request, Some(&session))
                            .map_err(|e| e.to_string())?;
                        if !out.text.contains("committed ") {
                            return Err(out.text);
                        }
                    }
                    Ok(())
                })
            })
            .collect();
        writers
            .into_iter()
            .map(|one| {
                one.join()
                    .unwrap_or_else(|_| Err("a writer panicked".into()))
            })
            .collect()
    });
    for one in results {
        one?;
    }
    assert_eq!(commits(&w.kb)?, before + 30);
    assert_eq!(dirty(&w)?, "");
    let log = git(&w.kb, &["log", "-30", "--format=--%h", "--name-only"])?;
    for commit in log.split("--").filter(|c| !c.trim().is_empty()) {
        let runs: std::collections::BTreeSet<&str> = (commit.lines())
            .filter_map(|line| line.strip_prefix("runs/")?.split('/').next())
            .collect();
        assert_eq!(runs.len(), 1, "{commit}");
    }
    Ok(())
}

#[test]
fn a_writer_killed_at_any_step_is_committed_by_the_next() -> TestResult {
    let steps = [
        Step::Noted,
        Step::Published,
        Step::Built,
        Step::Indexed,
        Step::Committed,
    ];
    for step in steps {
        let w = committing()?;
        let before = commits(&w.kb)?;
        child_at(&w, "ticket", step, None)?;
        let said = made(&w, new_run("After", "Next."))?;
        // Nothing was published at `noted`; at `committed` it stands.
        let theirs = usize::from(step != Step::Noted);
        assert_eq!(
            commits(&w.kb)?,
            before + theirs + 1,
            "{}: {said}",
            step.name()
        );
        assert_eq!(dirty(&w)?, "", "{}: {said}", step.name());
        assert_eq!(notes(&w.kb), 0, "{}: {said}", step.name());
        if !matches!(step, Step::Noted | Step::Committed) {
            let body = git(&w.kb, &["log", "-1", "--format=%B", "HEAD~1"])?;
            assert!(
                body.contains("Writfold-Recovered: true"),
                "{}: {body}",
                step.name()
            );
            assert!(body.contains("Writfold-Verb: record"), "{body}");
        }
    }
    Ok(())
}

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
fn a_detached_head_or_an_open_merge_waits_for_the_next_write() -> TestResult {
    for (name, open, close) in [
        (
            "detached",
            "git checkout -q --detach",
            "git checkout -q main",
        ),
        (
            "merge",
            "git rev-parse HEAD > .git/MERGE_HEAD",
            "rm .git/MERGE_HEAD",
        ),
    ] {
        let w = committing()?;
        let shell = |line: &str| {
            Command::new("sh")
                .arg("-c")
                .arg(line)
                .current_dir(&w.kb)
                .status()
        };
        assert!(shell(open)?.success());
        let before = commits(&w.kb)?;
        let said = made(&w, ticket("HBR-122"))?;
        assert!(said.contains("written, not committed:"), "{name}: {said}");
        assert_eq!(commits(&w.kb)?, before, "{name}");
        assert!(shell(close)?.success());
        let said = made(&w, new_run("After", "Next."))?;
        assert_eq!(commits(&w.kb)?, before + 2, "{name}: {said}");
        assert_eq!(dirty(&w)?, "", "{name}: {said}");
    }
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
fn a_switch_at_the_last_moment_takes_the_commit_along() -> TestResult {
    let w = committing()?;
    let main = git(&w.kb, &["rev-parse", "main"])?;
    let said = child_at(&w, "ticket", Step::Built, Some("git switch -q -c feature"))?;
    assert!(said.contains("committed "), "{said}");
    assert_eq!(git(&w.kb, &["rev-parse", "main"])?, main);
    assert_eq!(git(&w.kb, &["symbolic-ref", "--short", "HEAD"])?, "feature");
    assert_eq!(dirty(&w)?, "");
    Ok(())
}

#[test]
fn a_detach_at_the_last_moment_keeps_the_commit_under_a_ref() -> TestResult {
    let w = committing()?;
    let said = child_at(&w, "ticket", Step::Built, Some("git checkout -q --detach"))?;
    assert!(said.contains("on a detached HEAD"), "{said}");
    assert!(said.contains("git cherry-pick"), "{said}");
    let kept = git(
        &w.kb,
        &[
            "for-each-ref",
            "--format=%(objectname)",
            "refs/writfold/kept",
        ],
    )?;
    assert_eq!(kept, git(&w.kb, &["rev-parse", "HEAD"])?);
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

#[test]
fn a_plan_cut_between_two_files_is_committed_as_its_part() -> TestResult {
    let w = committing()?;
    let store = format!(
        "schema = \"writfold-store/1\"\nname = \"code\"\nurl = \"file://{0}\"\nrole = \"attached\"\npaths = [\"{0}\"]\n",
        w.code.display()
    );
    std::fs::create_dir_all(w.kb.join(".writfold/stores"))?;
    std::fs::write(w.kb.join(".writfold/stores/code.toml"), store)?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-qm", "store"])?;
    made(&w, new_run("Cut", "First."))?;
    let run = git(&w.kb, &["ls-files", "runs/*/checkpoint.md"])?;
    let run = run
        .lines()
        .filter_map(|line| line.split('/').nth(1))
        .next_back();
    let rev = git(&w.code, &["rev-parse", "HEAD"])?;
    let held = git(&w.code, &["ls-files"])?;
    let held = held
        .lines()
        .next()
        .ok_or("an empty code repository")?
        .to_owned();
    let clone = w.base.join("code-clone");
    let url = format!("file://{}", w.code.display());
    git(
        &w.base,
        &["clone", "-q", &url, &clone.display().to_string()],
    )?;
    let store = format!(
        "schema = \"writfold-store/1\"\nname = \"code\"\nurl = \"{url}\"\nrole = \"attached\"\npaths = [\"{}\"]\n",
        clone.display()
    );
    std::fs::write(w.kb.join(".writfold/stores/code.toml"), store)?;
    git(&w.kb, &["commit", "-qam", "clone"])?;
    // The child reads both from its environment, which `child_at` passes on.
    let mut command = Command::new(std::env::current_exe()?);
    let status = command
        .args(["--exact", "child", "--nocapture", "--test-threads", "1"])
        .env(CHILD, &w.kb)
        .env("WRITFOLD_KB_COMMIT_WRITE", "artifact")
        .env("WRITFOLD_KB_COMMIT_STEP", Step::Published.name())
        .env("WRITFOLD_KB_COMMIT_RUN", run.ok_or("no run")?)
        .env("WRITFOLD_KB_COMMIT_ARTIFACT", format!("code@{rev}:{held}"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    assert!(!status.success());
    assert!(dirty(&w)?.contains("artifacts/"), "{}", dirty(&w)?);
    made(&w, ticket("HBR-131"))?;
    assert_eq!(dirty(&w)?, "");
    let part = git(&w.kb, &["log", "-1", "--format=%B", "HEAD~1"])?;
    assert!(
        part.contains("(part: 1 of 2 files of an unfinished write)"),
        "{part}"
    );
    assert!(part.contains("Writfold-Part: 1/2"), "{part}");
    for verb in [
        Verb::Lint {
            paths: Vec::new(),
            repo: None,
            deny_warnings: false,
            records: false,
        },
        Verb::Brief {
            project: None,
            all: false,
        },
    ] {
        let (text, _) = w.run(&w.request(verb))?;
        assert!(text.contains("is a part:"), "{text}");
    }
    Ok(())
}

fn init(dir: &Path) -> TestResult<String> {
    let verb = Verb::Init(writfold_kb::init::Init {
        dir: None,
        example: None,
        dry_run: false,
    });
    let request = Request {
        verb,
        kb: None,
        cwd: dir.to_path_buf(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(support::NOW),
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    };
    Ok(writfold_kb::run(&request)?.text)
}

fn fresh(dir: &Path) -> TestResult {
    std::fs::create_dir_all(dir)?;
    git(dir, &["init", "-q", "-b", "main"])?;
    git(dir, &["config", "user.name", "Operator"])?;
    git(dir, &["config", "user.email", "operator@example.invalid"])?;
    Ok(())
}

#[test]
fn init_switches_on_only_a_repository_of_the_kbs_own() -> TestResult {
    let guard = writfold_runtime::testdir::Dir::new("commit-init")?;
    let base = std::fs::canonicalize(&guard)?;
    let own = base.join("own");
    fresh(&own)?;
    let said = init(&own)?;
    assert!(said.contains("committed "), "{said}");
    assert_eq!(commits(&own)?, 1);
    assert_eq!(
        git(&own, &["status", "--porcelain", "--untracked-files=all"])?,
        ""
    );
    let shared = base.join("shared");
    fresh(&shared)?;
    std::fs::write(shared.join("code.rs"), "fn main() {}\n")?;
    let said = init(&shared)?;
    assert!(!said.contains("committed "), "{said}");
    assert!(!shared.join(".writfold/kb.toml").exists());
    Ok(())
}

#[test]
fn a_kb_without_the_switch_is_offered_it_once_and_below_a_root_is_refused() -> TestResult {
    let w = world(&[])?;
    let lint = || Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
    };
    let (first, _) = w.run(&w.request(lint()))?;
    let (second, _) = w.run(&w.request(lint()))?;
    let offer = "writes are not committed by Writfold";
    assert!(
        first.contains(offer) && !second.contains(offer),
        "{first}{second}"
    );
    assert!(!w.kb.join(".writfold/kb.toml").exists());

    let guard = writfold_runtime::testdir::Dir::new("commit-below")?;
    let top = std::fs::canonicalize(&guard)?;
    fresh(&top)?;
    let kb = top.join("kb");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    std::fs::create_dir_all(kb.join(".writfold"))?;
    std::fs::write(kb.join(".writfold/kb.toml"), SETTING)?;
    git(&top, &["add", "-A"])?;
    git(&top, &["commit", "-qm", "kb below the root"])?;
    let mut request = w.request(Verb::Write(new_run("Below", "Note.")));
    (request.kb, request.cwd) = (Some(kb.clone()), kb.clone());
    let out = writfold_kb::run(&request)?;
    assert!(!out.text.contains("committed "), "{}", out.text);
    assert_eq!(commits(&top)?, 1);
    request.verb = lint();
    let out = writfold_kb::run(&request)?;
    assert!(
        out.text.contains("is read as commit = \"none\""),
        "{}",
        out.text
    );
    Ok(())
}

#[test]
fn line_ends_and_filters_are_stored_as_git_add_stores_them() -> TestResult {
    let w = committing()?;
    std::fs::write(w.kb.join(".gitattributes"), "*.md text eol=crlf\n")?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-qm", "attributes"])?;
    let said = made(&w, new_run("Lines", "Note."))?;
    assert!(said.contains("committed "), "{said}");
    assert_eq!(dirty(&w)?, "");
    let said = made(&w, ticket("HBR-127"))?;
    assert!(said.contains("committed "), "{said}");
    assert_eq!(dirty(&w)?, "");
    Ok(())
}

#[test]
fn a_skip_worktree_entry_is_not_committed() -> TestResult {
    let w = committing()?;
    made(&w, new_run("Skip", "First."))?;
    let file = git(&w.kb, &["ls-files", "runs/*/checkpoint.md"])?;
    let file = file.lines().last().ok_or("no checkpoint")?.to_owned();
    let run = file.split('/').nth(1).ok_or("no run")?.to_owned();
    git(&w.kb, &["update-index", "--skip-worktree", &file])?;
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
    assert_eq!(commits(&w.kb)?, before, "{said}");
    Ok(())
}

#[test]
fn a_linked_work_tree_reads_its_own_state_of_git() -> TestResult {
    let w = committing()?;
    let linked = w.base.join("linked");
    git(
        &w.kb,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            &linked.display().to_string(),
        ],
    )?;
    let head = git(&linked, &["rev-parse", "HEAD"])?;
    let merge = git(&linked, &["rev-parse", "--git-path", "MERGE_HEAD"])?;
    std::fs::write(&merge, format!("{head}\n"))?;
    let write = |dir: &Path, task: &str| -> TestResult<String> {
        let mut request = w.request(Verb::Write(new_run(task, "Note.")));
        (request.kb, request.cwd) = (Some(dir.to_path_buf()), dir.to_path_buf());
        Ok(writfold_kb::run(&request)?.text)
    };
    let said = write(&linked, "Linked")?;
    assert!(said.contains("written, not committed:"), "{said}");
    // The main work tree has no merge open.
    let said = write(&w.kb, "Main")?;
    assert!(said.contains("committed "), "{said}");
    std::fs::remove_file(&merge)?;
    let said = write(&linked, "Linked again")?;
    assert_eq!(
        git(&linked, &["status", "--porcelain", "--untracked-files=all"])?,
        "",
        "{said}"
    );
    Ok(())
}

#[test]
fn a_persons_commit_between_two_steps_is_not_doubled() -> TestResult {
    let w = committing()?;
    let before = commits(&w.kb)?;
    child_at(&w, "ticket", Step::Indexed, Some("git commit -qm mine"))?;
    assert_eq!(commits(&w.kb)?, before + 1);
    assert_eq!(git(&w.kb, &["log", "-1", "--format=%s"])?, "mine");
    assert_eq!(dirty(&w)?, "");
    assert_eq!(notes(&w.kb), 0);
    Ok(())
}
