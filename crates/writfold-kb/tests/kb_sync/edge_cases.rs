//! Edge-case, secret, lock, timeout, and code-repo refusal tests for `kb sync` (#1778).
use super::{add_checkpoint, configure_id, new_run_checkpoint, run_in, setup_pair};
use crate::support::{NOW, TestResult, git};
use std::time::Duration;
use writfold_kb::Verb;
use writfold_kb::sync::SyncOptions;

#[test]
fn planted_secret_in_commit_holds_push_and_held_branch_until_publish() -> TestResult {
    let sw = setup_pair("sync-secret")?;
    // Commit a hand-written file containing a realistic GitHub token shape.
    let token = format!("{}_{}", "ghp", "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8");
    std::fs::write(sw.a.join("notes.md"), format!("leaked {token}\n"))?;
    git(&sw.a, &["add", "notes.md"])?;
    git(&sw.a, &["commit", "-qm", "hand commit with token"])?;
    let oid = git(&sw.a, &["rev-parse", "--short=7", "HEAD"])?;
    let bare_head_before = git(&sw.bare, &["rev-parse", "main"])?;

    let (said, exit) = run_in(&sw.a, Verb::Sync(SyncOptions::default()), NOW + 1)?;
    assert_eq!(exit, 2, "{said}");
    assert!(said.contains("held:secret"), "{said}");
    assert!(said.contains("notes.md:1"), "{said}");
    assert_eq!(git(&sw.bare, &["rev-parse", "main"])?, bare_head_before);
    assert!(
        git(&sw.bare, &["for-each-ref", "refs/heads/writfold-held"])?.is_empty(),
        "secret must not be pushed to held branch either"
    );

    // Operator explicitly publishes that commit.
    let opts = SyncOptions {
        publish: Some(oid),
        ..Default::default()
    };
    let (said, exit) = run_in(&sw.a, Verb::Sync(opts), NOW + 2)?;
    assert_eq!(exit, 0, "{said}");
    assert!(said.contains("pushed 1 to origin/main"), "{said}");
    Ok(())
}

#[test]
fn reset_clone_uses_new_held_branch_name_and_never_forces() -> TestResult {
    let sw = setup_pair("sync-reset-held")?;
    let run_id = new_run_checkpoint(&sw.a, "Reset held", "First.", NOW)?;
    let (_, exit) = run_in(&sw.a, Verb::Sync(SyncOptions::default()), NOW + 1)?;
    assert_eq!(exit, 0);
    let (_, exit) = run_in(&sw.b, Verb::Sync(SyncOptions::default()), NOW + 2)?;
    assert_eq!(exit, 0);

    // Put a conflicting change on B and push.
    std::fs::write(sw.b.join("conflict.txt"), "from b\n")?;
    git(&sw.b, &["add", "conflict.txt"])?;
    git(&sw.b, &["commit", "-qm", "b conflict"])?;
    let (_, exit) = run_in(&sw.b, Verb::Sync(SyncOptions::default()), NOW + 3)?;
    assert_eq!(exit, 0);

    // A creates conflict #1 and triggers held push #1.
    std::fs::write(sw.a.join("conflict.txt"), "from a v1\n")?;
    git(&sw.a, &["add", "conflict.txt"])?;
    git(&sw.a, &["commit", "-qm", "a conflict v1"])?;
    let (first, exit) = run_in(&sw.a, Verb::Sync(SyncOptions::default()), NOW + 4)?;
    assert_eq!(exit, 2, "{first}");
    assert!(first.contains("origin/writfold-held/"), "{first}");

    // Reset A back one commit and make a diverged commit so held branch push is non-ff!
    git(&sw.a, &["reset", "--hard", "HEAD~1"])?;
    std::fs::write(sw.a.join("conflict.txt"), "from a v2 diverged\n")?;
    git(&sw.a, &["add", "conflict.txt"])?;
    git(&sw.a, &["commit", "-qm", "a conflict v2"])?;
    add_checkpoint(&sw.a, &run_id, "After reset.", NOW + 5)?;

    let (second, exit) = run_in(&sw.a, Verb::Sync(SyncOptions::default()), NOW + 6)?;
    assert_eq!(exit, 2, "{second}");
    let refs = git(
        &sw.bare,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/heads/writfold-held",
        ],
    )?;
    assert_eq!(
        refs.lines().count(),
        2,
        "expected 2 held branches without forcing: {refs}"
    );
    Ok(())
}

#[test]
fn remote_refusing_new_branches_records_held_failed() -> TestResult {
    let sw = setup_pair("sync-held-refused")?;
    // Install a pre-receive hook on bare origin rejecting writfold-held/* branches.
    let hook = sw.bare.join("hooks/pre-receive");
    std::fs::write(
        &hook,
        "#!/bin/sh\nwhile read old new ref; do\n  case \"$ref\" in refs/heads/writfold-held/*) echo 'no held branches' >&2; exit 1;; esac\ndone\n",
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755))?;
    }
    std::fs::write(sw.b.join("conflict.txt"), "from b\n")?;
    git(&sw.b, &["add", "conflict.txt"])?;
    git(&sw.b, &["commit", "-qm", "b"])?;
    let (_, exit) = run_in(&sw.b, Verb::Sync(SyncOptions::default()), NOW + 1)?;
    assert_eq!(exit, 0);

    std::fs::write(sw.a.join("conflict.txt"), "from a\n")?;
    git(&sw.a, &["add", "conflict.txt"])?;
    git(&sw.a, &["commit", "-qm", "a"])?;
    let (said, exit) = run_in(&sw.a, Verb::Sync(SyncOptions::default()), NOW + 2)?;
    assert_eq!(exit, 2, "{said}");
    assert!(said.contains("held=failed"), "{said}");
    assert!(said.contains("unpushed=1"), "{said}");
    Ok(())
}

#[test]
fn concurrent_sync_does_nothing_when_lock_is_held() -> TestResult {
    let sw = setup_pair("sync-lock")?;
    let state_dir = sw.a.join(".git/writfold");
    let _held = writfold_kb::sync::lock::SyncLock::try_acquire(&state_dir)?
        .ok_or("could not acquire test lock")?;
    let (said, exit) = run_in(&sw.a, Verb::Sync(SyncOptions::default()), NOW + 1)?;
    assert_eq!(exit, 0, "{said}");
    assert!(said.contains("another sync is already running"), "{said}");
    Ok(())
}

#[test]
fn hanging_remote_ends_within_timeout_and_records_failed_timeout() -> TestResult {
    let sw = setup_pair("sync-timeout")?;
    // Configure uploadpack to a script that sleeps forever.
    let slow = sw.base.join("slow-upload-pack.sh");
    std::fs::write(&slow, "#!/bin/sh\nsleep 30\n")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755))?;
    }
    git(
        &sw.a,
        &[
            "config",
            "remote.origin.uploadpack",
            &slow.to_string_lossy(),
        ],
    )?;
    let opts = SyncOptions {
        timeout: Some(Duration::from_millis(800)),
        ..Default::default()
    };
    let start = std::time::Instant::now();
    let (said, exit) = run_in(&sw.a, Verb::Sync(opts), NOW + 1)?;
    let elapsed = start.elapsed();
    assert_eq!(exit, 2, "{said}");
    assert!(said.contains("failed:timeout"), "{said}");
    assert!(
        elapsed < Duration::from_secs(5),
        "sync hung for {elapsed:?}"
    );
    let (brief, _) = run_in(
        &sw.a,
        Verb::Brief {
            project: None,
            all: true,
        },
        NOW + 2,
    )?;
    assert!(brief.contains("sync=failed:timeout"), "{brief}");
    Ok(())
}

#[test]
fn sync_refused_in_repository_that_holds_code() -> TestResult {
    let guard = writfold_runtime::testdir::Dir::new("sync-code-repo")?;
    let top = std::fs::canonicalize(&guard)?;
    git(&top, &["init", "-q", "-b", "main"])?;
    configure_id(&top)?;
    let kb = top.join("kb");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    std::fs::write(top.join("Cargo.toml"), "[package]\nname = \"demo\"\n")?;
    git(&top, &["add", "-A"])?;
    git(&top, &["commit", "-qm", "init"])?;

    let req = writfold_kb::Request {
        verb: Verb::Sync(SyncOptions::default()),
        kb: Some(kb.clone()),
        cwd: kb,
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    };
    let err = writfold_kb::run(&req).err().ok_or("expected refusal")?;
    assert!(err.to_string().contains("holds code"), "{err}");
    Ok(())
}
