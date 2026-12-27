//! A file written whole (#1679): stopped at any step, a write leaves the
//! old file or the new one.
use std::os::unix::fs::PermissionsExt as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use writfold_runtime::fs::{Keep, Step, lock, replace, replace_probed};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn folder(name: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("writfold-replace-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// A panic at a step unwinds past every cleanup of the writer, so the
/// folder is left as a kill there leaves it.
#[test]
fn a_write_stopped_at_any_step_leaves_one_whole_file() -> TestResult {
    let dir = folder("stopped")?;
    let file = dir.join("record");
    for (at, keep, left) in [
        (Step::Written, Keep::Durable, "old"),
        (Step::Synced, Keep::Durable, "old"),
        (Step::Renamed, Keep::Durable, "new"),
        (Step::Written, Keep::Cache, "old"),
        (Step::Renamed, Keep::Cache, "new"),
    ] {
        std::fs::write(&file, "old")?;
        let stop = |step| assert!(step != at, "stopped here");
        let ran = catch_unwind(AssertUnwindSafe(|| {
            replace_probed(&file, b"new", keep, &stop)
        }));
        assert!(ran.is_err(), "{at:?} is not a step of {keep:?}");
        assert_eq!(std::fs::read_to_string(&file)?, left, "{at:?} {keep:?}");
        replace(&file, b"after", keep)?;
        assert_eq!(std::fs::read_to_string(&file)?, "after");
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_file_keeps_its_mode_and_a_secret_is_private() -> TestResult {
    let dir = folder("mode")?;
    let file = dir.join("file");
    let mode = |path: &PathBuf| std::fs::metadata(path).map(|m| m.permissions().mode() & 0o777);
    replace(&file, b"1", Keep::Durable)?;
    assert_eq!(mode(&file)?, 0o600);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640))?;
    replace(&file, b"2", Keep::Durable)?;
    assert_eq!(mode(&file)?, 0o640);
    replace(&file, b"3", Keep::Secret)?;
    assert_eq!(mode(&file)?, 0o600);
    assert_eq!(std::fs::read_dir(&dir)?.count(), 1, "no temporary is left");
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn writers_under_the_lock_lose_nothing() -> TestResult {
    let dir = folder("lock")?;
    let file = dir.join("lines");
    let write = |writer: u32| -> std::io::Result<()> {
        for n in 0..10 {
            let _one = lock(&file)?;
            let mut text = std::fs::read_to_string(&file).unwrap_or_default();
            text.push_str(&format!("{writer}-{n}\n"));
            replace(&file, text.as_bytes(), Keep::Cache)?;
        }
        Ok(())
    };
    std::thread::scope(|scope| {
        let writers: Vec<_> = (0..8).map(|w| scope.spawn(move || write(w))).collect();
        (writers.into_iter()).try_for_each(|one| {
            one.join()
                .map_err(|_panic| std::io::Error::other("a writer died"))?
        })
    })?;
    assert_eq!(std::fs::read_to_string(&file)?.lines().count(), 80);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
