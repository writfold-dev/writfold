//! Acceptance tests for `writfold kb migrate [--dry-run]` (#1783).
mod support;

use std::path::Path;
use support::{TestResult, git, world};
use writfold_kb::Verb;

fn strip_trailer(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.starts_with("# coverage=") && !line.starts_with("# note:"))
        .map(|line| {
            // Local worktree binding drops the tracked `@.../writfold-run.json:N`
            // citation once moved out of the sidecar; compare semantic content.
            if let Some(pos) = line.find(" @runs/")
                && line.trim_start().starts_with("field: worktree=")
            {
                return line[..pos].to_owned();
            }
            line.to_owned()
        })
        .collect()
}

fn configure_identity(dir: &Path) -> TestResult {
    git(dir, &["config", "user.name", "Operator"])?;
    git(dir, &["config", "user.email", "operator@example.invalid"])?;
    Ok(())
}

#[test]
fn dry_run_writes_nothing_and_second_migrate_is_a_noop() -> TestResult {
    let w = world(&[])?;
    configure_identity(&w.kb)?;
    let run_id = "run-20261101T090000Z-a1b2c3";
    let sidecar_rel = format!("runs/{run_id}/writfold-run.json");
    let sidecar_text = format!(
        "{{\n  \"schema\": \"writfold-run/1\",\n  \"run_id\": \"{run_id}\",\n  \"state\": \"open\",\n  \"repo\": \"demo-service\",\n  \"branch\": \"main\",\n  \"worktree\": \"{}\",\n  \"base\": \"1111111111111111111111111111111111111111\"\n}}\n",
        w.code.display()
    );
    std::fs::write(w.kb.join(&sidecar_rel), &sidecar_text)?;
    std::fs::create_dir_all(w.kb.join(".writfold/proposals"))?;
    std::fs::write(w.kb.join(".writfold/proposals/.tracked"), "")?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-qm", "pre-migrate state"])?;
    let head_before = git(&w.kb, &["rev-parse", "HEAD"])?;

    let (dry, exit) = w.run(&w.request(Verb::Migrate { dry_run: true }))?;
    assert_eq!(exit, 0, "{dry}");
    assert!(dry.contains(".writfold/kb.toml"), "{dry}");
    assert!(dry.contains("commit = \"each-write\""), "{dry}");
    assert!(dry.contains("proposals = \"tracked\""), "{dry}");
    assert!(dry.contains("push = \"never\""), "{dry}");
    assert!(dry.contains(&sidecar_rel), "{dry}");
    assert!(dry.contains(".writfold/proposals/.tracked"), "{dry}");
    assert!(dry.contains("dry run: nothing was written"), "{dry}");
    assert!(!w.kb.join(".writfold/kb.toml").exists());
    assert!(w.kb.join(".writfold/proposals/.tracked").is_file());
    assert!(!w.kb.join(".git/writfold/worktrees").join(run_id).exists());
    assert_eq!(git(&w.kb, &["rev-parse", "HEAD"])?, head_before);
    assert_eq!(
        git(&w.kb, &["status", "--porcelain", "--untracked-files=all"])?,
        ""
    );

    let (first, exit) = w.run(&w.request(Verb::Migrate { dry_run: false }))?;
    assert_eq!(exit, 0, "{first}");
    assert!(first.contains("committed "), "{first}");
    assert_eq!(
        git(&w.kb, &["status", "--porcelain", "--untracked-files=all"])?,
        ""
    );
    assert!(w.kb.join(".writfold/kb.toml").is_file());
    assert!(!w.kb.join(".writfold/proposals/.tracked").exists());
    let migrated_sidecar = std::fs::read_to_string(w.kb.join(&sidecar_rel))?;
    assert!(
        !migrated_sidecar.contains("\"worktree\""),
        "{migrated_sidecar}"
    );
    assert!(!migrated_sidecar.contains(&w.code.to_string_lossy().into_owned()));
    let local_wt = std::fs::read_to_string(w.kb.join(".git/writfold/worktrees").join(run_id))?;
    assert_eq!(local_wt.trim(), w.code.to_string_lossy());
    // Tracked proposals remain default via `.writfold/kb.toml`.
    assert!(writfold_kb::write::commit::proposals_tracked_at(&w.kb));

    let head_after_first = git(&w.kb, &["rev-parse", "HEAD"])?;
    let (second, exit) = w.run(&w.request(Verb::Migrate { dry_run: false }))?;
    assert_eq!(exit, 0, "{second}");
    assert!(second.contains("already migrated"), "{second}");
    assert_eq!(git(&w.kb, &["rev-parse", "HEAD"])?, head_after_first);
    Ok(())
}

#[test]
fn pre_migrate_open_and_closed_runs_read_the_same_before_and_after() -> TestResult {
    let w = world(&[])?;
    configure_identity(&w.kb)?;
    let open_id = "run-20261101T090000Z-a1b2c3";
    let closed_id = "run-20261015T080000Z-c01d00";
    let closed_dir = w.kb.join("runs").join(closed_id);
    std::fs::create_dir_all(&closed_dir)?;
    std::fs::write(
        closed_dir.join("manifest.json"),
        format!(
            "{{\n  \"schema_version\": 1,\n  \"run_id\": \"{closed_id}\",\n  \"task\": \"Older closed run\",\n  \"project\": \"harbor\",\n  \"mode\": \"authoring\",\n  \"created\": \"2026-10-15T08:00:00Z\",\n  \"state\": \"open\"\n}}\n"
        ),
    )?;
    std::fs::write(
        closed_dir.join("checkpoint.md"),
        "## 2026-10-15T08:30:00Z\n\nFinished old work on harbor-api.\n",
    )?;
    std::fs::write(
        closed_dir.join("writfold-run.json"),
        format!(
            "{{\n  \"schema\": \"writfold-run/1\",\n  \"run_id\": \"{closed_id}\",\n  \"state\": \"closed\",\n  \"repo\": \"demo-service\",\n  \"branch\": \"main\",\n  \"worktree\": \"{}\",\n  \"closed\": \"2026-10-15T09:00:00Z\",\n  \"closed_note\": \"done\"\n}}\n",
            w.code.display()
        ),
    )?;
    std::fs::write(
        w.kb.join("runs").join(open_id).join("writfold-run.json"),
        format!(
            "{{\n  \"schema\": \"writfold-run/1\",\n  \"run_id\": \"{open_id}\",\n  \"state\": \"open\",\n  \"repo\": \"demo-service\",\n  \"branch\": \"main\",\n  \"worktree\": \"{}\"\n}}\n",
            w.code.display()
        ),
    )?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-qm", "legacy open and closed runs"])?;

    let verbs = [
        Verb::Runs {
            open: false,
            project: None,
            plan: false,
            key: None,
        },
        Verb::Packet {
            run: Some(open_id.into()),
        },
        Verb::Timeline {
            target: "harbor-api".into(),
        },
    ];
    let before: Vec<Vec<String>> = verbs
        .iter()
        .map(|v| Ok(strip_trailer(&w.run(&w.request(v.clone()))?.0)))
        .collect::<TestResult<_>>()?;

    let (migrated, exit) = w.run(&w.request(Verb::Migrate { dry_run: false }))?;
    assert_eq!(exit, 0, "{migrated}");

    let after: Vec<Vec<String>> = verbs
        .iter()
        .map(|v| Ok(strip_trailer(&w.run(&w.request(v.clone()))?.0)))
        .collect::<TestResult<_>>()?;
    assert_eq!(before, after);

    // No tracked file holds an absolute path afterwards.
    let needle = w.code.to_string_lossy().into_owned();
    let tracked = git(&w.kb, &["ls-files"])?;
    for path in tracked.lines() {
        let bytes = std::fs::read_to_string(w.kb.join(path)).unwrap_or_default();
        assert!(
            !bytes.contains(&needle),
            "tracked file {path} still holds worktree path"
        );
    }
    Ok(())
}

#[test]
fn mixed_legacy_checkpoint_md_and_checkpoints_dir_reads_every_entry_once() -> TestResult {
    let w = world(&[])?;
    let run_id = "run-20261101T090000Z-a1b2c3";
    let dir = w.kb.join("runs").join(run_id).join("checkpoints");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join("20261102T100000Z-abcdef.md"),
        "## 2026-11-02T10:00:00Z\n\nNewer binary entry.\n",
    )?;
    let (resumed, exit) = w.run(&w.request(Verb::Resume {
        run: Some(run_id.into()),
    }))?;
    assert_eq!(exit, 0, "{resumed}");
    // Fixture checkpoint.md has 2 entries, plus 1 file under checkpoints/ -> 3 total.
    assert!(resumed.contains("entry 3 of 3"), "{resumed}");
    assert_eq!(
        resumed.matches("Newer binary entry.").count(),
        1,
        "{resumed}"
    );
    Ok(())
}

#[test]
fn kb_inside_code_repo_migrates_with_commit_none() -> TestResult {
    let guard = writfold_runtime::testdir::Dir::new("migrate-code-repo")?;
    let top = std::fs::canonicalize(&guard)?;
    git(&top, &["init", "-q", "-b", "main"])?;
    configure_identity(&top)?;
    let kb = top.join("kb");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    std::fs::write(top.join("Cargo.toml"), "[package]\nname = \"demo\"\n")?;
    git(&top, &["add", "-A"])?;
    git(&top, &["commit", "-qm", "code repo with kb"])?;

    let mut req = writfold_kb::Request {
        verb: Verb::Migrate { dry_run: false },
        kb: Some(kb.clone()),
        cwd: kb.clone(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(support::NOW),
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    };
    let out = writfold_kb::run(&req)?;
    assert_eq!(out.exit, 0, "{}", out.text);
    let setting = std::fs::read_to_string(kb.join(".writfold/kb.toml"))?;
    assert!(setting.contains("commit = \"none\""), "{setting}");
    assert!(!setting.contains("each-write"), "{setting}");
    // Second run is a no-op.
    req.verb = Verb::Migrate { dry_run: false };
    let second = writfold_kb::run(&req)?;
    assert!(second.text.contains("already migrated"), "{}", second.text);
    Ok(())
}
