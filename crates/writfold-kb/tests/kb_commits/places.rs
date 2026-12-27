//! Where a KB commits at all, and what Git's own settings make of the files.
use super::{SETTING, child_at, commits, committing, dirty, made, new_run, notes, ticket};
use crate::support;
use crate::support::{TestResult, git, world};
use std::path::Path;
use writfold_kb::write::run::Checkpoint;
use writfold_kb::write::{Step, Write};
use writfold_kb::{Request, Verb};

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
