//! The staged Vale directory leaves nothing behind, on any path.
use super::super::vale_profile::{Profile, Vale};
use super::{evaluate_under, stage_in};
use writfold_core::vale::BlockFrom;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn is_empty(dir: &Dir) -> std::io::Result<bool> {
    Ok(std::fs::read_dir(dir.path())?.next().is_none())
}

#[test]
fn a_failed_write_while_staging_removes_the_directory() -> TestResult {
    let base = Dir::new("vale-stage-fail")?;
    // The second name needs a directory that does not exist, so its write
    // fails after the first file was written.
    let files: [(&str, &[u8]); 2] = [("document.md", b"a"), ("no/such/canary.md", b"b")];
    assert!(stage_in(base.path(), &files).is_err());
    assert!(is_empty(&base)?);
    Ok(())
}

#[test]
fn a_staged_directory_holds_its_files_and_goes_on_drop() -> TestResult {
    let base = Dir::new("vale-stage-ok")?;
    let files: [(&str, &[u8]); 1] = [("document.md", b"a")];
    let staged = stage_in(base.path(), &files)?;
    assert!(staged.path().join("document.md").is_file());
    drop(staged);
    assert!(is_empty(&base)?);
    Ok(())
}

#[test]
fn an_evaluation_that_stops_early_leaves_nothing_behind() -> TestResult {
    let base = Dir::new("vale-evaluate")?;
    let vale = Vale {
        profile: Profile {
            name: "p".into(),
            path: "p.toml".into(),
            version: "0.0.0-none".into(),
            canary: "canary".into(),
            timeout_seconds: 5,
            inventory: Vec::new(),
        },
        block: BlockFrom::Error,
    };
    // Whether Vale is installed or not, the run ends without a verdict
    // (the pinned version cannot match, or it does not run) and the
    // staged directory is gone.
    let nowhere = base.path().join("no-kb");
    let _ = evaluate_under(base.path(), &nowhere, "text", &vale);
    assert!(is_empty(&base)?);
    // A base that does not exist cannot be staged into: also nothing left.
    let missing = base.path().join("missing");
    let evaluated = evaluate_under(&missing, &nowhere, "text", &vale);
    assert!(
        evaluated
            .note
            .is_some_and(|n| n.contains("could not stage"))
    );
    assert!(is_empty(&base)?);
    Ok(())
}
