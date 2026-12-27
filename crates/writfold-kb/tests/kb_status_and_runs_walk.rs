//! Tests for #1781: `--untracked-files=normal` parity with `all`,
//! one-time `core.untrackedCache` setup under the write lock on committing KBs,
//! and index-backed run sidecar/section queries.
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use writfold_kb::gate::contain::Contain;
use writfold_kb::write::Write;
use writfold_kb::write::record::Ticket;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_kb::{Request, Verb};
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{KbRepository, kb_status};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const NOW: i64 = 1_777_100_000;

fn git(dir: &Path, args: &[&str]) -> TestResult<String> {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Tarek Nawara")
        .env("GIT_AUTHOR_EMAIL", "tarek@example.com")
        .env("GIT_COMMITTER_NAME", "Tarek Nawara")
        .env("GIT_COMMITTER_EMAIL", "tarek@example.com")
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn raw_all_dirty_paths(dir: &Path) -> TestResult<Vec<String>> {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .args([
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
            "--no-renames",
            "--",
            ".",
        ])
        .output()?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
    }
    let mut paths = Vec::new();
    for rec in out.stdout.split(|&b| b == 0).filter(|r| !r.is_empty()) {
        let line = std::str::from_utf8(rec)?;
        if line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        if let Some(p) = line.strip_prefix("? ") {
            paths.push(p.to_owned());
        } else if let Some(p) = line.splitn(9, ' ').nth(8) {
            paths.push(p.to_owned());
        }
    }
    paths.sort();
    Ok(paths)
}

#[test]
fn kb_status_matches_untracked_files_all_parity() -> TestResult {
    let dir = Dir::new("status-parity")?;
    let r = dir.path();
    git(r, &["init", "-q", "-b", "main"])?;
    git(r, &["config", "user.name", "Tarek Nawara"])?;
    git(r, &["config", "user.email", "tarek@example.com"])?;
    std::fs::write(r.join("tracked.txt"), "v1\n")?;
    std::fs::write(r.join(".gitignore"), "*.ign\n")?;
    git(r, &["add", "tracked.txt", ".gitignore"])?;
    git(r, &["commit", "-q", "-m", "init"])?;

    // Modify tracked file, add top-level untracked file, nested untracked folders,
    // ignored files (both root .gitignore and nested .gitignore), and nested git repos.
    std::fs::write(r.join("tracked.txt"), "v2\n")?;
    std::fs::write(r.join("loose.txt"), "loose\n")?;
    std::fs::create_dir_all(r.join("untracked/deep/leaf"))?;
    std::fs::write(r.join("untracked/deep/leaf/item.md"), "ok\n")?;
    std::fs::write(r.join("untracked/deep/skip.ign"), "ignored\n")?;
    std::fs::write(r.join("untracked/deep/.gitignore"), "*.local\n")?;
    std::fs::write(r.join("untracked/deep/secret.local"), "ignored nested\n")?;
    std::fs::create_dir_all(r.join("untracked/subrepo"))?;
    git(&r.join("untracked/subrepo"), &["init", "-q"])?;
    std::fs::write(r.join("untracked/subrepo/inside.txt"), "nested\n")?;
    std::fs::create_dir_all(r.join("toprepo"))?;
    git(&r.join("toprepo"), &["init", "-q"])?;
    std::fs::write(r.join("toprepo/inside.txt"), "top nested\n")?;

    let expected = raw_all_dirty_paths(r)?;
    let tool = writfold_kb::workspace::GitTool::locate()?;
    let git_exe = tool.admit()?;
    let cancelled = AtomicBool::new(false);
    let reads = KbRepository {
        git_dir: &r.join(".git"),
        work_tree: Some(r),
        programs: Programs::Off,
    };
    let status = kb_status(
        &git_exe,
        reads,
        ".",
        writfold_kb::workspace::budgets()?,
        &cancelled,
    )?;
    let mut actual: Vec<String> = status.dirty.into_iter().map(|d| d.path).collect();
    actual.sort();
    assert_eq!(actual, expected);

    // Also test a repo WITHOUT any .gitignore (the fast in-process Rust walk path).
    let dir2 = Dir::new("status-parity-plain")?;
    let r2 = dir2.path();
    git(r2, &["init", "-q", "-b", "main"])?;
    git(r2, &["config", "user.name", "Tarek Nawara"])?;
    git(r2, &["config", "user.email", "tarek@example.com"])?;
    std::fs::write(r2.join("a.txt"), "v1\n")?;
    git(r2, &["add", "a.txt"])?;
    git(r2, &["commit", "-q", "-m", "init"])?;
    std::fs::create_dir_all(r2.join("runs/r1/plan"))?;
    std::fs::write(r2.join("runs/r1/manifest.json"), "{}\n")?;
    std::fs::write(r2.join("runs/r1/plan/step.json"), "{}\n")?;
    std::fs::create_dir_all(r2.join("runs/nested-repo"))?;
    git(&r2.join("runs/nested-repo"), &["init", "-q"])?;
    std::fs::write(r2.join("runs/nested-repo/x.txt"), "x\n")?;

    let expected2 = raw_all_dirty_paths(r2)?;
    let reads2 = KbRepository {
        git_dir: &r2.join(".git"),
        work_tree: Some(r2),
        programs: Programs::Off,
    };
    let status2 = kb_status(
        &git_exe,
        reads2,
        ".",
        writfold_kb::workspace::budgets()?,
        &cancelled,
    )?;
    let mut actual2: Vec<String> = status2.dirty.into_iter().map(|d| d.path).collect();
    actual2.sort();
    assert_eq!(actual2, expected2);
    Ok(())
}

fn req(kb: &Path, verb: Verb) -> Request {
    Request {
        verb,
        kb: Some(kb.to_path_buf()),
        cwd: kb.to_path_buf(),
        budget: 1000,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: writfold_kb::write::no_probe,
        contain: Contain::default(),
    }
}

fn make_committing_kb(name: &str) -> TestResult<(Dir, PathBuf)> {
    let dir = Dir::new(name)?;
    let kb = dir.path().to_path_buf();
    git(&kb, &["init", "-q", "-b", "main"])?;
    git(&kb, &["config", "user.name", "Tarek Nawara"])?;
    git(&kb, &["config", "user.email", "tarek@example.com"])?;
    let init = Request {
        verb: Verb::Init(writfold_kb::init::Init {
            dir: None,
            example: None,
            dry_run: false,
        }),
        kb: None,
        cwd: kb.clone(),
        budget: 1000,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: writfold_kb::write::no_probe,
        contain: Contain::default(),
    };
    writfold_kb::run(&init)?;
    // Reset core.untrackedCache so we can verify readers never write it and
    // the first write verb enables it once under the write lock.
    let _ = git(
        &kb,
        &["config", "--local", "--unset", "core.untrackedCache"],
    );
    Ok((dir, kb))
}

#[test]
fn committing_kb_enables_untracked_cache_once_under_write_lock() -> TestResult {
    let (_dir, kb) = make_committing_kb("untracked-cache-once")?;

    // A reader never writes core.untrackedCache.
    let brief = writfold_kb::run(&req(
        &kb,
        Verb::Brief {
            project: None,
            all: true,
        },
    ))?;
    assert_eq!(brief.exit, 0);
    let cfg_after_read = std::fs::read_to_string(kb.join(".git/config"))?;
    assert!(
        !cfg_after_read
            .to_ascii_lowercase()
            .contains("untrackedcache"),
        "reader must not enable untrackedCache: {cfg_after_read}"
    );

    // First write enables it once under the write lock and says so.
    let first = writfold_kb::run(&req(
        &kb,
        Verb::Write(Write::Checkpoint(Checkpoint {
            run: None,
            new_run: Some(NewRun {
                project: "demo".into(),
                task: "cache setup".into(),
                mode: None,
                key: None,
            }),
            note: "first write".into(),
            artifacts: Vec::new(),
        })),
    ))?;
    assert_eq!(first.exit, 0);
    assert!(
        first.text.contains("enabled Git untracked cache"),
        "expected untracked cache note on first write: {}",
        first.text
    );
    let cfg_after_write = git(&kb, &["config", "--local", "--get", "core.untrackedCache"])?;
    assert_eq!(cfg_after_write.trim(), "true");
    let index_bytes = std::fs::read(kb.join(".git/index"))?;
    assert!(
        index_bytes.windows(4).any(|w| w == b"UNTR"),
        "expected UNTR extension in .git/index"
    );

    // Second write does not repeat the setup.
    let second = writfold_kb::run(&req(
        &kb,
        Verb::Write(Write::Ticket(Ticket {
            ticket: "DEMO-1".into(),
            title: "second write".into(),
            status: Some("todo".into()),
            ..Ticket::default()
        })),
    ))?;
    assert_eq!(second.exit, 0);
    assert!(
        !second.text.contains("enabled Git untracked cache"),
        "must not repeat untracked cache setup: {}",
        second.text
    );
    Ok(())
}

#[test]
fn brief_and_runs_use_indexed_sidecars_and_sections_for_closed_runs() -> TestResult {
    let (_dir, kb) = make_committing_kb("closed-runs-index")?;
    for i in 0..25 {
        let id = format!("run-20260101T0000{i:02}Z-0000{i:02}");
        let rdir = kb.join("runs").join(&id);
        std::fs::create_dir_all(&rdir)?;
        std::fs::write(
            rdir.join("manifest.json"),
            format!(
                "{{\"id\":\"{id}\",\"project\":\"demo\",\"task\":\"closed {i}\",\"state\":\"open\",\"created\":\"2026-01-01T00:00:{i:02}Z\"}}\n"
            ),
        )?;
        std::fs::write(
            rdir.join("writfold-run.json"),
            "{\"schema\":\"writfold-run/1\",\"state\":\"closed\"}\n",
        )?;
        std::fs::write(
            rdir.join("checkpoint.md"),
            format!("# Checkpoint\n\n## 2026-01-01T00:01:{i:02}Z\n\nClosed run {i}.\n"),
        )?;
    }
    git(&kb, &["add", "runs"])?;
    git(&kb, &["commit", "-q", "-m", "25 closed runs"])?;

    let open = writfold_kb::run(&req(
        &kb,
        Verb::Write(Write::Checkpoint(Checkpoint {
            run: None,
            new_run: Some(NewRun {
                project: "demo".into(),
                task: "one open run".into(),
                mode: None,
                key: None,
            }),
            note: "open run active".into(),
            artifacts: Vec::new(),
        })),
    ))?;
    assert_eq!(open.exit, 0);

    let runs_open = writfold_kb::run(&req(
        &kb,
        Verb::Runs {
            open: true,
            project: None,
            plan: false,
            key: None,
        },
    ))?;
    assert_eq!(runs_open.exit, 0);
    assert!(
        runs_open.text.contains("one open run"),
        "{}",
        runs_open.text
    );
    assert!(
        !runs_open.text.contains("closed 0"),
        "closed runs must not appear in runs --open: {}",
        runs_open.text
    );

    let brief = writfold_kb::run(&req(
        &kb,
        Verb::Brief {
            project: None,
            all: true,
        },
    ))?;
    assert_eq!(brief.exit, 0);
    assert!(brief.text.contains("one open run"), "{}", brief.text);

    let verify = writfold_kb::run(&req(&kb, Verb::IndexVerify))?;
    assert_eq!(verify.exit, 0, "index verify failed: {}", verify.text);
    Ok(())
}
