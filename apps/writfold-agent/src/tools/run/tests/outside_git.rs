//! What a command outside the sandbox makes is the operator's: the host
//! runs Git there, and not in what a contained command made.
use super::*;
use writfold_runtime::git::host;

/// A tool in a tree with no repository, as a session that began there.
fn plain(name: &str) -> Result<Guarded<Run>, String> {
    let run = tool(name)?;
    std::fs::remove_dir_all(run.tree.join(".git")).map_err(|e| e.to_string())?;
    host::open(None, &[&run.tree], false).map_err(|e| e.to_string())?;
    Ok(run)
}

fn outside(run: &Guarded<Run>, line: &str) -> Status {
    let asked = call(
        line,
        serde_json::json!({"outside": true, "why": "the operator's"}),
    );
    run.approve(&asked);
    run.run_given(&asked, &mut |_| {}).status
}

#[test]
fn a_repository_an_approved_outside_run_makes_is_used() -> TestResult {
    let run = plain("adopts")?;
    assert_eq!(outside(&run, "git init -q"), Status::Ok);
    assert_eq!(host::refused(&run.tree), None);
    assert!(host::command(&run.tree).is_ok());
    Ok(())
}

#[test]
fn a_contained_repository_stays_untrusted_after_an_outside_run() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = plain("stays")?;
    let made = call("git init -q", serde_json::json!({"write": true}));
    // The result calls it a write to a reserved place; the repository is
    // there all the same.
    run.run_given(&made, &mut |_| {});
    assert!(run.tree.join(".git/HEAD").is_file());
    assert!(host::refused(&run.tree).is_some());
    assert_eq!(outside(&run, "git init -q; git status"), Status::Ok);
    let why = host::refused(&run.tree).ok_or("trusted")?;
    assert!(why.contains("a contained command of this session"), "{why}");
    // Removed and made anew by the operator's command, it is theirs.
    assert_eq!(outside(&run, "rm -rf .git; git init -q"), Status::Ok);
    assert_eq!(host::refused(&run.tree), None);
    Ok(())
}
