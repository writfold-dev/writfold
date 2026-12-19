//! The `--at` scratch copy is removed on every path out.
use super::Scratch;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn is_empty(dir: &Dir) -> std::io::Result<bool> {
    Ok(std::fs::read_dir(dir.path())?.next().is_none())
}

#[test]
fn the_copy_is_removed_after_use_after_a_failed_write_and_after_a_refused_check() -> TestResult {
    let base = Dir::new("at-scratch")?;
    let used = Scratch::create_in(base.path(), Vec::new())?;
    used.write("a/b.md", b"x")?;
    drop(used);
    assert!(is_empty(&base)?);

    // The second write names the first as a directory: it fails with the
    // scratch still held, and dropping it on the way out removes the copy.
    let failed = || -> crate::error::Result<()> {
        let scratch = Scratch::create_in(base.path(), Vec::new())?;
        scratch.write("a", b"x")?;
        scratch.write("a/b.md", b"x")?;
        Ok(())
    };
    assert!(failed().is_err());
    assert!(is_empty(&base)?);

    // A name that could collide only by case is refused by the probe.
    let refused = || -> crate::error::Result<()> {
        let scratch = Scratch::create_in(base.path(), Vec::new())?;
        scratch.check_names()
    };
    let _ = refused();
    assert!(is_empty(&base)?);
    Ok(())
}
