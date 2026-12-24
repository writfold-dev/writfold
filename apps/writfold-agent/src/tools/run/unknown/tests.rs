use super::*;
use crate::tools::run::inventory;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), std::io::Error>;

/// The result's lines for `why`, as the first of a session.
fn first(why: &Why) -> String {
    why.lines(&AtomicBool::new(false))
}

#[test]
fn a_walk_past_its_limit_names_the_folder_that_holds_most() -> TestResult {
    let root = Dir::new("unknown-limit")?;
    for (folder, files) in [
        ("src", 20),
        ("vendor/a", 300),
        ("vendor/b", 300),
        ("vendor/c", 300),
    ] {
        std::fs::create_dir_all(root.join(folder))?;
        for file in 0..files {
            std::fs::write(root.join(format!("{folder}/f{file}")), "x")?;
        }
    }
    let cut = inventory::walk_to(root.path(), 800);
    let said = cut.why.as_ref().map(first).unwrap_or_default();
    assert!(
        said.starts_with("changes unknown: the inventory stopped at 800 entries, in vendor/ ("),
        "{said}"
    );
    assert!(
        said.contains("not ignored by Git)\nnext: if Git should not track vendor/"),
        "{said}"
    );
    Ok(())
}

#[test]
fn an_entry_that_cannot_be_read_is_named() -> TestResult {
    use std::os::unix::fs::PermissionsExt;
    let root = Dir::new("unknown-unread")?;
    let closed = root.join("cache/x");
    std::fs::create_dir_all(&closed)?;
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000))?;
    let walked = inventory::walk_to(root.path(), 500);
    let open = std::fs::read_dir(&closed).is_ok();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755))?;
    // Someone who may read everything cannot make this.
    if open {
        return Ok(());
    }
    let said = walked.why.as_ref().map(first).unwrap_or_default();
    assert!(
        said.starts_with("changes unknown: could not read cache/x (permission denied)\nnext: "),
        "{said}"
    );
    Ok(())
}

#[test]
fn git_that_did_not_answer_is_named_late_or_failed() -> TestResult {
    let root = Dir::new("unknown-git")?;
    for (late, cause, step) in [
        (true, "within 10 s", "next: run the command again"),
        (false, "Git failed when asked", "next: run `git status`"),
    ] {
        let taken = inventory::silent(root.path(), late);
        assert!(!taken.complete);
        let said = taken.why.as_ref().map(first).unwrap_or_default();
        assert!(said.contains(cause) && said.contains(step), "{said}");
    }
    Ok(())
}

#[test]
fn every_cause_is_said_and_only_the_first_result_says_the_step() {
    let told = AtomicBool::new(false);
    let full = Why::Stopped.lines(&told);
    assert_eq!(
        full,
        "changes unknown: the command was stopped before it finished\nnext: see what it changed with `git status`\n"
    );
    let later = Why::Moved.lines(&told);
    assert_eq!(later.lines().count(), 1, "{later}");
    assert!(
        later.starts_with("changes unknown: the tree differs"),
        "{later}"
    );
    let whole = Inventory::default();
    assert_eq!(Why::of(&whole, &whole, true), Why::Stopped);
    assert_eq!(Why::of(&whole, &whole, false), Why::Moved);
    assert_eq!(grouped(200_000), "200,000");
    assert_eq!(grouped(999), "999");
}
