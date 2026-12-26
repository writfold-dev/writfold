//! A failed write removes its temporary file or staged directory; a crash
//! (a probe that unwinds) still leaves them, as the module documents.
use super::{apply, digest, temporary_with};
use crate::write::{Op, Step, no_probe};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::ThreadId;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

type Action = Box<dyn Fn() + Send>;

/// What the probe does at a step, once, for the thread that asked: a probe
/// is a plain function, so the actions wait here, keyed by thread.
static HOOKS: Mutex<Vec<(ThreadId, Step, Action)>> = Mutex::new(Vec::new());

fn probe(step: Step) {
    let me = std::thread::current().id();
    let found = {
        let Ok(mut hooks) = HOOKS.lock() else { return };
        let at = hooks
            .iter()
            .position(|(who, at, _)| *who == me && *at == step);
        at.map(|at| hooks.remove(at))
    };
    if let Some((_, _, act)) = found {
        act();
    }
}

fn on(step: Step, act: impl Fn() + Send + 'static) {
    if let Ok(mut hooks) = HOOKS.lock() {
        let me = std::thread::current().id();
        hooks.retain(|(who, _, _)| *who != me);
        hooks.push((me, step, Box::new(act)));
    }
}

fn names(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut found: Vec<String> = std::fs::read_dir(dir)?
        .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()?;
    found.sort();
    Ok(found)
}

fn setup() -> std::io::Result<(Dir, PathBuf, PathBuf)> {
    let kb = Dir::new("atomic")?;
    let (root, state) = (kb.path().join("kb"), kb.path().join("state"));
    std::fs::create_dir(&root)?;
    Ok((kb, root, state))
}

#[test]
fn a_temporary_file_that_cannot_be_filled_is_removed() -> TestResult {
    let dir = Dir::new("atomic-fill")?;
    let failed = temporary_with(dir.path(), no_probe, |file| {
        use std::io::Write;
        file.write_all(b"part")?;
        Err(std::io::Error::other("disk full"))
    });
    assert!(failed.is_err());
    assert!(names(dir.path())?.is_empty());
    Ok(())
}

#[test]
fn a_replace_whose_rename_fails_or_conflicts_leaves_no_temporary() -> TestResult {
    let (_kb, root, state) = setup()?;
    std::fs::write(root.join("a.md"), "old")?;
    let op = |bytes: &str| Op::Replace {
        path: "a.md".into(),
        expected: digest(b"old"),
        bytes: bytes.as_bytes().to_vec(),
    };
    // The target becomes a non-empty directory after the re-check, so the
    // rename over it fails.
    let target = root.join("a.md");
    on(Step::Rechecked, move || {
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::create_dir_all(target.join("inside"));
    });
    assert!(apply(&root, &state, &[op("new")], probe).is_err());
    assert_eq!(names(&root)?, ["a.md"]);

    // The bytes changed between the first read and the re-check.
    std::fs::remove_dir_all(root.join("a.md"))?;
    std::fs::write(root.join("a.md"), "old")?;
    let target = root.join("a.md");
    on(Step::TempWritten, move || {
        let _ = std::fs::write(&target, "other");
    });
    assert!(apply(&root, &state, &[op("new")], probe).is_err());
    assert_eq!(names(&root)?, ["a.md"]);
    Ok(())
}

#[test]
fn a_staged_directory_is_removed_when_filling_or_publishing_fails() -> TestResult {
    let (_kb, root, state) = setup()?;
    // "x" is a file, so staging "x/y" fails after "x" was written.
    let broken = Op::CreateDir {
        path: "dir".into(),
        files: vec![("x".into(), b"1".to_vec()), ("x/y".into(), b"2".to_vec())],
    };
    assert!(apply(&root, &state, &[broken], no_probe).is_err());
    assert!(names(&state.join("staging"))?.is_empty());
    assert!(names(&root)?.is_empty());

    // Someone else takes the name between the staging and the publish.
    let target = root.join("dir");
    on(Step::TempSynced, move || {
        let _ = std::fs::create_dir(&target);
    });
    let fine = Op::CreateDir {
        path: "dir".into(),
        files: vec![("x".into(), b"1".to_vec())],
    };
    assert!(apply(&root, &state, &[fine], probe).is_err());
    assert!(names(&state.join("staging"))?.is_empty());
    assert_eq!(names(&root)?, ["dir"]);
    assert!(names(&root.join("dir"))?.is_empty());
    Ok(())
}

#[test]
fn a_crash_still_leaves_its_temporary_file_as_documented() -> TestResult {
    let (_kb, root, state) = setup()?;
    on(Step::TempWritten, || {
        std::panic::resume_unwind(Box::new("crash"))
    });
    let create = Op::Create {
        path: "n.md".into(),
        bytes: b"x".to_vec(),
    };
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = apply(&root, &state, &[create], probe);
    }));
    assert!(caught.is_err());
    let left = names(&root)?;
    assert!(left.len() == 1 && left[0].starts_with('.') && left[0].ends_with(".tmp"));
    Ok(())
}

/// A handed-in check runs under the write lock and before any byte is
/// written: its refusal leaves nothing of the ops before it either.
#[test]
fn a_check_runs_under_the_lock_and_before_any_write() -> TestResult {
    let (_kb, root, state) = setup()?;
    let held = state.clone();
    let refusing = Op::Check(crate::write::Check::new(move |_| {
        assert!(super::Lock::within(&held, std::time::Duration::ZERO).is_err());
        Err(crate::error::KbError::Refused("no longer so".into()))
    }));
    let new = Op::Create {
        path: "new".into(),
        bytes: b"new".to_vec(),
    };
    assert!(apply(&root, &state, &[new, refusing], no_probe).is_err());
    assert_eq!(names(&root)?, Vec::<String>::new());
    Ok(())
}
