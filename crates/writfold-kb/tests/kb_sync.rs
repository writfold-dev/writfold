//! Acceptance tests for `writfold kb sync` (#1778).
#[path = "kb_sync/edge_cases.rs"]
mod edge_cases;
mod support;

use std::path::{Path, PathBuf};
use support::{NOW, TestResult, git, world};
use writfold_kb::sync::SyncOptions;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_kb::write::status::SetStatus;
use writfold_kb::{Request, Verb};

pub(crate) struct SyncWorld {
    pub _guard: writfold_runtime::testdir::Dir,
    pub base: PathBuf,
    pub bare: PathBuf,
    pub a: PathBuf,
    pub b: PathBuf,
}

pub(crate) fn configure_id(dir: &Path) -> TestResult {
    git(dir, &["config", "user.name", "Operator"])?;
    git(dir, &["config", "user.email", "operator@example.invalid"])?;
    Ok(())
}

pub(crate) fn run_in(kb: &Path, verb: Verb, now: i64) -> TestResult<(String, u8)> {
    let req = Request {
        verb,
        kb: Some(kb.to_path_buf()),
        cwd: kb.to_path_buf(),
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

pub(crate) fn setup_pair(name: &str) -> TestResult<SyncWorld> {
    let w = world(&[])?;
    let guard = writfold_runtime::testdir::Dir::new(name)?;
    let base = std::fs::canonicalize(&guard)?;
    let bare = base.join("origin.git");
    git(&base, &["init", "--bare", "-q", "-b", "main", "origin.git"])?;

    // Seed KB into clone A via push to bare origin.
    configure_id(&w.kb)?;
    std::fs::create_dir_all(w.kb.join(".writfold"))?;
    std::fs::write(
        w.kb.join(".writfold/kb.toml"),
        "schema = \"writfold-kb/1\"\ncommit = \"each-write\"\nproposals = \"tracked\"\npush = \"never\"\n",
    )?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-qm", "enable each-write"])?;
    git(&w.kb, &["remote", "add", "origin", &bare.to_string_lossy()])?;
    git(&w.kb, &["push", "-q", "-u", "origin", "main"])?;

    let a = base.join("clone-a");
    let b = base.join("clone-b");
    git(&base, &["clone", "-q", &bare.to_string_lossy(), "clone-a"])?;
    git(&base, &["clone", "-q", &bare.to_string_lossy(), "clone-b"])?;
    configure_id(&a)?;
    configure_id(&b)?;
    Ok(SyncWorld {
        _guard: guard,
        base,
        bare,
        a,
        b,
    })
}

pub(crate) fn new_run_checkpoint(
    kb: &Path,
    task: &str,
    note: &str,
    now: i64,
) -> TestResult<String> {
    let (out, exit) = run_in(
        kb,
        Verb::Write(Write::Checkpoint(Checkpoint {
            run: None,
            new_run: Some(NewRun {
                project: "harbor".into(),
                task: task.into(),
                mode: None,
                key: None,
            }),
            note: note.into(),
            artifacts: Vec::new(),
        })),
        now,
    )?;
    assert_eq!(exit, 0, "{out}");
    let run_id = out
        .lines()
        .find_map(|l| l.strip_prefix("run ")?.split_whitespace().next())
        .ok_or("missing run id")?
        .to_owned();
    Ok(run_id)
}

pub(crate) fn add_checkpoint(kb: &Path, run: &str, note: &str, now: i64) -> TestResult {
    let (out, exit) = run_in(
        kb,
        Verb::Write(Write::Checkpoint(Checkpoint {
            run: Some(run.into()),
            new_run: None,
            note: note.into(),
            artifacts: Vec::new(),
        })),
        now,
    )?;
    assert_eq!(exit, 0, "{out}");
    Ok(())
}

#[test]
fn two_clone_rehearsal_merges_and_syncs_cleanly() -> TestResult {
    let sw = setup_pair("sync-rehearsal")?;
    let run_id = new_run_checkpoint(&sw.a, "Two machine run", "A starts.", NOW)?;
    let (said, exit) = run_in(&sw.a, Verb::Sync(SyncOptions::default()), NOW + 1)?;
    assert_eq!(exit, 0, "{said}");
    assert!(said.contains("pushed 1 to origin/main"), "{said}");

    // Clone B pulls A's run, adds a note, and syncs back.
    let (said, exit) = run_in(&sw.b, Verb::Sync(SyncOptions::default()), NOW + 2)?;
    assert_eq!(exit, 0, "{said}");
    assert!(said.contains("pulled 1 commits, pushed 0"), "{said}");
    add_checkpoint(&sw.b, &run_id, "B continues.", NOW + 3)?;
    let (said, exit) = run_in(&sw.b, Verb::Sync(SyncOptions::default()), NOW + 4)?;
    assert_eq!(exit, 0, "{said}");
    assert!(said.contains("pushed 1 to origin/main"), "{said}");

    // Clone A makes an offline commit, then syncs: merges B's entry cleanly and pushes.
    add_checkpoint(&sw.a, &run_id, "A offline note.", NOW + 5)?;
    let (said, exit) = run_in(&sw.a, Verb::Sync(SyncOptions::default()), NOW + 6)?;
    assert_eq!(exit, 0, "{said}");
    assert!(said.contains("pulled 1 commits"), "{said}");
    assert!(said.contains("sync complete:"), "{said}");

    // Clone B syncs and both read all 3 entries once.
    let (_, exit) = run_in(&sw.b, Verb::Sync(SyncOptions::default()), NOW + 7)?;
    assert_eq!(exit, 0);
    for kb in [&sw.a, &sw.b] {
        let (res, exit) = run_in(
            kb,
            Verb::Resume {
                run: Some(run_id.clone()),
            },
            NOW + 8,
        )?;
        assert_eq!(exit, 0, "{res}");
        assert!(res.contains("entry 3 of 3"), "{res}");
    }
    Ok(())
}

#[test]
fn conflict_aborts_merge_pushes_held_branch_and_surfaces_on_fresh_clone_resume() -> TestResult {
    let sw = setup_pair("sync-conflict")?;
    let run_id = new_run_checkpoint(&sw.a, "Stranded run", "Initial.", NOW)?;
    let (_, exit) = run_in(&sw.a, Verb::Sync(SyncOptions::default()), NOW + 1)?;
    assert_eq!(exit, 0);
    let (_, exit) = run_in(&sw.b, Verb::Sync(SyncOptions::default()), NOW + 2)?;
    assert_eq!(exit, 0);

    // Clone B changes HBR-101 to `blocked` and syncs to origin.
    let (_, exit) = run_in(
        &sw.b,
        Verb::Write(Write::SetStatus(SetStatus {
            target: "HBR-101".into(),
            state: "blocked".into(),
            ..SetStatus::default()
        })),
        NOW + 3,
    )?;
    assert_eq!(exit, 0);
    let (_, exit) = run_in(&sw.b, Verb::Sync(SyncOptions::default()), NOW + 4)?;
    assert_eq!(exit, 0);

    // Clone A changes HBR-101 to `done` (conflicting!) AND writes a new checkpoint to the run.
    let (_, exit) = run_in(
        &sw.a,
        Verb::Write(Write::SetStatus(SetStatus {
            target: "HBR-101".into(),
            state: "done".into(),
            ..SetStatus::default()
        })),
        NOW + 5,
    )?;
    assert_eq!(exit, 0);
    add_checkpoint(&sw.a, &run_id, "Stranded checkpoint on A.", NOW + 6)?;

    let (said, exit) = run_in(&sw.a, Verb::Sync(SyncOptions::default()), NOW + 7)?;
    assert_eq!(exit, 2, "{said}");
    assert!(said.contains("stopped:conflict"), "{said}");
    assert!(
        said.contains("saved local tip to held branch origin/writfold-held/"),
        "{said}"
    );
    assert!(
        !sw.a.join(".git/MERGE_HEAD").exists(),
        "merge must be aborted"
    );

    // Next read verb on A shows sync=stopped:conflict in trailer.
    let (brief, _) = run_in(
        &sw.a,
        Verb::Brief {
            project: None,
            all: true,
        },
        NOW + 8,
    )?;
    assert!(brief.contains("sync=stopped:conflict"), "{brief}");

    // Fresh clone C runs `kb sync` and sees A's held branch, and `resume` names it.
    let c = sw.base.join("clone-c");
    git(
        &sw.base,
        &["clone", "-q", &sw.bare.to_string_lossy(), "clone-c"],
    )?;
    configure_id(&c)?;
    let (c_sync, exit) = run_in(&c, Verb::Sync(SyncOptions::default()), NOW + 9)?;
    assert_eq!(exit, 0, "{c_sync}");
    assert!(c_sync.contains("origin/writfold-held/"), "{c_sync}");
    let (c_res, exit) = run_in(
        &c,
        Verb::Resume {
            run: Some(run_id.clone()),
        },
        NOW + 10,
    )?;
    assert_eq!(exit, 0, "{c_res}");
    assert!(
        c_res.contains("held branch origin/writfold-held/"),
        "{c_res}"
    );
    Ok(())
}

#[test]
fn automatic_sync_stops_on_policy_change_while_typed_sync_merges_and_names_it() -> TestResult {
    let sw = setup_pair("sync-policy")?;
    // Clone B adds a gate file under `.writfold/gates/` and pushes.
    std::fs::create_dir_all(sw.b.join(".writfold/gates"))?;
    std::fs::write(
        sw.b.join(".writfold/gates/unit.toml"),
        "schema = \"writfold-gate/1\"\nid = \"unit\"\nclass = \"mechanical\"\ncommand = [\"true\"]\n",
    )?;
    git(&sw.b, &["add", ".writfold/gates/unit.toml"])?;
    git(&sw.b, &["commit", "-qm", "add unit gate"])?;
    let (_, exit) = run_in(&sw.b, Verb::Sync(SyncOptions::default()), NOW + 1)?;
    assert_eq!(exit, 0);

    // Clone A has an unpushed commit and runs an automatic sync: stops with stopped:policy,
    // does NOT merge the gate file, and pushes A's tip to a held branch.
    let _ = new_run_checkpoint(&sw.a, "Local work", "Before policy pull.", NOW + 2)?;
    let xdg = sw.bare.parent().ok_or("parent")?.join("xdg");
    std::fs::create_dir_all(&xdg)?;
    let (said, exit) = writfold_kb::workspace::sync_config::with_config_dir(&xdg, || {
        writfold_kb::workspace::sync_config::write_push_allow(
            &sw.bare.display().to_string(),
            "main",
        )?;
        let auto_opts = SyncOptions {
            automatic: true,
            ..Default::default()
        };
        run_in(&sw.a, Verb::Sync(auto_opts), NOW + 3)
    })?;
    assert_eq!(exit, 2, "{said}");
    assert!(said.contains("stopped:policy"), "{said}");
    assert!(said.contains(".writfold/gates/unit.toml"), "{said}");
    assert!(!sw.a.join(".writfold/gates/unit.toml").exists());
    assert!(
        said.contains("saved local tip to held branch origin/writfold-held/"),
        "{said}"
    );

    // Typed `kb sync` merges the policy change, names the file, pushes, and cleans up own held branch.
    let (typed, exit) = run_in(&sw.a, Verb::Sync(SyncOptions::default()), NOW + 4)?;
    assert_eq!(exit, 0, "{typed}");
    assert!(
        typed.contains("policy changed: .writfold/gates/unit.toml"),
        "{typed}"
    );
    assert!(sw.a.join(".writfold/gates/unit.toml").is_file());
    let held_refs = git(&sw.bare, &["for-each-ref", "refs/heads/writfold-held"])?;
    assert!(
        held_refs.is_empty(),
        "own held branch should be cleaned up: {held_refs}"
    );
    Ok(())
}
