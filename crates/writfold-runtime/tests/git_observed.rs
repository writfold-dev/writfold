//! An executable admitted once for a process (#1228) is the one that was
//! read: once another file has its name, it starts nothing more.
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use writfold_domain::ByteCount;
use writfold_runtime::fs::{ContainedRoot, RelativePath};
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{GitBudgets, GitExecutable, KbRepository, kb_status};
use writfold_runtime::process::ProcessSupervisor;
use writfold_runtime::testdir::Dir;

#[test]
fn a_replaced_executable_starts_nothing_more() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Dir::new("observed")?;
    let base = std::fs::canonicalize(dir.path())?;
    let found = std::env::var_os("PATH")
        .and_then(|path| {
            std::env::split_paths(&path)
                .map(|p| p.join("git"))
                .find(|git| git.is_file())
        })
        .ok_or("git is not on PATH")?;
    let path = base.join("git");
    std::fs::copy(&found, &path)?;
    let tree = base.join("tree");
    let made = (Command::new(&found).args(["init", "-q"]).arg(&tree)).status()?;
    assert!(made.success());

    let file = ContainedRoot::open(&base)?.pin(&RelativePath::new("git")?)?;
    let supervisor = ProcessSupervisor::enable()?;
    let held = GitExecutable::admit_for_process(&file, ByteCount::new(1 << 30)?, &supervisor)?;
    let git = held.hand_out_again()?;
    let git_dir = tree.join(".git");
    let reads = KbRepository {
        git_dir: &git_dir,
        work_tree: Some(&tree),
        programs: Programs::Off,
    };
    let bytes = ByteCount::new(1 << 20)?;
    let budgets = GitBudgets::new(bytes, bytes, bytes, Duration::from_secs(60));
    let going = AtomicBool::new(false);
    kb_status(&git, reads, ".", budgets, &going)?;

    std::fs::copy(&found, base.join("other"))?;
    std::fs::rename(base.join("other"), &path)?;
    assert!(kb_status(&git, reads, ".", budgets, &going).is_err());
    assert!(held.hand_out_again().is_err());
    Ok(())
}
