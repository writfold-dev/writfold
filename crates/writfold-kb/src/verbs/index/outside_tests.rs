//! `index verify` outside Git leaves no scratch directory, on any path.
use super::outside_git_in;
use crate::index::build;
use rusqlite::Connection;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn is_empty(dir: &Dir) -> std::io::Result<bool> {
    Ok(std::fs::read_dir(dir.path())?.next().is_none())
}

#[test]
fn a_comparison_leaves_no_scratch_directory_and_calls_do_not_share_one() -> TestResult {
    let (base, kb) = (Dir::new("outside-ok")?, Dir::new("outside-kb")?);
    let mut current = Connection::open_in_memory()?;
    build::build(
        &mut current,
        crate::index::inputs(kb.path(), Vec::new()),
        &[],
        true,
    )?;
    for _ in 0..2 {
        outside_git_in(base.path(), kb.path(), &current)?;
        assert!(is_empty(&base)?);
    }
    Ok(())
}

#[test]
fn a_failure_after_the_directory_was_made_removes_it() -> TestResult {
    let base = Dir::new("outside-fail")?;
    let current = Connection::open_in_memory()?;
    // The KB root does not exist, so the walk fails after the scratch
    // database was opened.
    let missing = base.path().join("no-kb");
    assert!(outside_git_in(base.path(), &missing, &current).is_err());
    assert!(is_empty(&base)?);
    Ok(())
}
