//! The receive scratch directory is removed on every path out.
use super::Scratch;
use std::os::unix::fs::PermissionsExt;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn is_empty(dir: &Dir) -> std::io::Result<bool> {
    Ok(std::fs::read_dir(dir.path())?.next().is_none())
}

#[test]
fn drop_removes_the_container_after_use_renewal_and_close() -> TestResult {
    let base = Dir::new("receive-scratch")?;
    let mut scratch = Scratch::create_in(base.path())?;
    std::fs::write(scratch.base.join("f"), "x")?;
    scratch.renew()?;
    assert!(scratch.base.is_dir() && !scratch.base.join("f").exists());
    std::fs::write(scratch.base.join("g"), "x")?;
    drop(scratch);
    assert!(is_empty(&base)?);

    let mut closed = Scratch::create_in(base.path())?;
    closed.close()?;
    assert!(is_empty(&base)?);
    drop(closed);
    assert!(is_empty(&base)?);
    Ok(())
}

#[test]
fn a_close_that_fails_is_retried_by_drop_and_renew_keeps_ownership() -> TestResult {
    let base = Dir::new("receive-scratch-fail")?;
    let mut scratch = Scratch::create_in(base.path())?;
    // A directory that cannot be listed stops the removal part way.
    let locked = scratch.base.join("locked");
    std::fs::create_dir(&locked)?;
    std::fs::write(locked.join("f"), "x")?;
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000))?;
    let failed = scratch.renew().is_err();
    // A failed close or renew must not mark the container removed.
    assert!(failed || !locked.exists(), "root can remove it anyway");
    if failed {
        assert!(!scratch.removed);
    }
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).ok();
    drop(scratch);
    assert!(is_empty(&base)?);
    Ok(())
}
