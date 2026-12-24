//! The index's files under kills and under two processes at once (#1226,
//! `index::place`, `index::lock`): a swap killed after any of its steps
//! leaves an index that answers and equals a rebuild; whether a file has
//! an owner is asked of the kernel, never of a process id; one process at
//! a time builds, and the others wait within a bound and use what it built.
mod support;

use rusqlite::Connection;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use support::TestResult;
use support::index::{
    built, current, dir, index_files, integrity, leftovers, mid_write, pointer, rebuilt, status,
    verify,
};
use writfold_kb::Verb;
use writfold_kb::index::lock::{self, Wait};
use writfold_kb::index::place::Place;

const CHILD: &str = "WRITFOLD_KB_PLACE_CHILD";
const STEP: &str = "WRITFOLD_KB_PLACE_STEP";
const STEPS: [&str; 5] = ["built", "named", "written", "pointed", "unlinked"];

/// The child: one swap that aborts after a step. Does nothing unless the
/// parent set the environment.
#[test]
fn child() -> TestResult {
    let Ok(file) = std::env::var(CHILD) else {
        return Ok(());
    };
    let file = PathBuf::from(file);
    let place = Place::beside(&file).ok_or("an index file name")?;
    let temporary = rebuilt(&place, &file)?;
    let stop = std::env::var(STEP)?;
    place.put_probed(&temporary, Duration::from_millis(50), &|step| {
        if step == stop {
            std::process::abort();
        }
    })?;
    Ok(())
}

/// A swap killed after each of its steps: the next command answers from
/// an index that equals a rebuild, and the next build leaves one index
/// file and nothing else.
#[test]
fn a_swap_killed_at_any_step_leaves_an_index_that_answers() -> TestResult {
    for step in STEPS {
        let (w, file, _place) = built()?;
        let status_of_child = Command::new(std::env::current_exe()?)
            .args(["--exact", "child", "--nocapture", "--test-threads", "1"])
            .env(CHILD, &file)
            .env(STEP, step)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        assert!(
            !status_of_child.success(),
            "the swap at {step} did not stop"
        );
        let pointed = matches!(step, "pointed" | "unlinked");
        assert_eq!(current(&w)? != file, pointed, "{step}: the pointer");
        assert!(current(&w)?.is_file(), "{step}: the pointer names a file");
        let (text, exit) = status(&w)?;
        assert_eq!(exit, 0, "{step}: {text}");
        assert!(text.contains("[fresh]"), "{step}: {text}");
        let (text, exit) = verify(&w)?;
        assert_eq!(exit, 0, "{step}: {text}");
        // The verify held the build lock, so it swept what the kill left.
        assert_eq!(leftovers(&w)?, Vec::<String>::new(), "{step}");
        assert_eq!(index_files(&w)?.len(), 1, "{step}");
    }
    Ok(())
}

/// Without the build lock (a file system that has none) two first builds
/// are not serial: no pointer, so no file whose lock to take. Each names
/// its own whole file; the pointer ends on one; the other stays whole for
/// whoever opened it, and a sweep removes it once nobody holds its lock.
#[test]
fn two_first_builds_without_the_build_lock_leave_a_pointer_and_a_whole_orphan() -> TestResult {
    for second_points_last in [true, false] {
        let (w, file, place) = built()?;
        let (one, two) = (rebuilt(&place, &file)?, rebuilt(&place, &file)?);
        std::fs::remove_file(pointer(&w)?)?;
        std::fs::remove_file(&file)?;
        let (first, second) = match second_points_last {
            true => {
                let first = place.install(None, &one)?;
                (first, place.install(None, &two)?)
            }
            false => {
                // The second names and points while the first has its
                // name and has not pointed yet.
                let second = std::cell::RefCell::new(None);
                let first = place.install_probed(None, &one, &|step| {
                    if step == "named" {
                        *second.borrow_mut() = Some(place.install(None, &two));
                    }
                })?;
                (first, second.into_inner().ok_or("the second ran")??)
            }
        };
        let (pointed, orphan) = match second_points_last {
            true => (&second, &first),
            false => (&first, &second),
        };
        assert_eq!(&current(&w)?, pointed);
        for whole in [&first, &second] {
            assert_eq!(integrity(&Connection::open(whole)?)?, "ok");
        }
        // A process that opened the orphan holds its write lock: kept.
        let user = mid_write(orphan)?;
        place.sweep();
        assert!(orphan.exists(), "a file somebody writes is not swept");
        user.execute_batch("ROLLBACK")?;
        drop(user);
        place.sweep();
        assert!(!orphan.exists() && pointed.exists());
        assert_eq!(index_files(&w)?.len(), 1);
        let (text, exit) = status(&w)?;
        assert_eq!(exit, 0, "{text}");
    }
    Ok(())
}

/// What a sweep takes: the temporaries of this design, and index files of
/// this build that no pointer names and nobody locks. It leaves the files
/// of versions before the pointer, and a build that is being put in place
/// (its builder holds its write lock from before it has its name).
#[test]
fn a_sweep_goes_by_locks_and_takes_no_file_that_has_an_owner() -> TestResult {
    let (w, file, place) = built()?;
    let d = dir(&w);
    let dead = d.join(".kb-tmp-rebuild-4194999-7.tmp");
    std::fs::write(&dead, "left by a killed build")?;
    let old_version = d.join(".kb-rebuild-4194999-7.tmp");
    std::fs::write(
        &old_version,
        "an older version's, perhaps alive in a sandbox",
    )?;
    let root = file.file_name().ok_or("name")?.to_string_lossy()[..21].to_owned();
    let fixed = d.join(format!("{root}.sqlite"));
    std::fs::copy(&file, &fixed)?;
    // A build in the middle of being put in place, seen by a sweep.
    let temporary = rebuilt(&place, &file)?;
    let seen = std::cell::Cell::new(false);
    let new = place.put_probed(&temporary, Duration::from_millis(50), &|step| {
        if step == "named" {
            let before = index_files(&w).unwrap_or_default();
            place.sweep();
            seen.set(index_files(&w).unwrap_or_default() == before && before.len() == 3);
        }
    })?;
    assert!(
        seen.get(),
        "the sweep took a file that was being put in place"
    );
    assert_eq!(current(&w)?, new);
    assert!(!dead.exists(), "a temporary of this design is swept");
    assert!(
        old_version.exists(),
        "an older version's temporary is left to it"
    );
    assert!(fixed.exists(), "an older version's index in use is left");
    // Nothing has written it for more than seven days: it goes.
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(8 * 24 * 3600);
    std::fs::File::options()
        .write(true)
        .open(&fixed)?
        .set_modified(long_ago)?;
    place.sweep();
    assert!(
        !fixed.exists(),
        "an index nobody has written for a week is swept"
    );
    assert_eq!(current(&w)?, new);
    Ok(())
}

/// One builder at a time: a command that needs a build waits for the
/// process that is building, and uses what that one built as soon as the
/// pointer names it.
#[test]
fn a_second_builder_waits_and_uses_what_the_first_built() -> TestResult {
    let (w, file, place) = built()?;
    let Wait::Held(held) = lock::acquire(&place.build_lock(), "build", Duration::ZERO, &|| false)?
    else {
        return Err("the build lock is free".into());
    };
    let temporary = rebuilt(&place, &file)?;
    std::fs::remove_file(pointer(&w)?)?;
    std::fs::remove_file(&file)?;
    let (text, exit, new) = std::thread::scope(|scope| -> TestResult<_> {
        let waiter = scope.spawn(|| status(&w).map_err(|e| e.to_string()));
        std::thread::sleep(Duration::from_millis(400));
        assert!(!waiter.is_finished(), "the command did not wait");
        assert_eq!(
            index_files(&w)?.len(),
            0,
            "the waiter built beside the builder"
        );
        let new = place.install(None, &temporary)?;
        // The index is there: the waiter answers while the lock is still
        // held, and does not queue behind whoever builds next.
        let (text, exit) = waiter.join().map_err(|_| "the waiter panicked")??;
        drop(held);
        Ok((text, exit, new))
    })?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("[fresh]"), "{text}");
    assert_eq!(current(&w)?, new);
    assert_eq!(index_files(&w)?.len(), 1, "one build for two processes");
    Ok(())
}

const WAITER: &str = "WRITFOLD_KB_PLACE_WAITER";

/// The child of the next test: one command with a short wait.
#[test]
fn waiter() -> TestResult {
    let Ok(kb) = std::env::var(WAITER) else {
        return Ok(());
    };
    let request = writfold_kb::Request {
        verb: Verb::IndexStatus,
        kb: Some(PathBuf::from(&kb)),
        cwd: PathBuf::from(&kb),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(support::NOW),
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    };
    match writfold_kb::run(&request) {
        Ok(output) => println!("answered: {}", output.text),
        Err(error) => println!("error: {error}"),
    }
    Ok(())
}

/// Past the bound the command is refused and says who builds; a builder
/// that is killed leaves the lock free.
#[test]
fn a_wait_for_the_builder_is_bounded_and_names_it() -> TestResult {
    let (w, file, place) = built()?;
    std::fs::remove_file(pointer(&w)?)?;
    std::fs::remove_file(&file)?;
    let run = || -> TestResult<String> {
        let output = Command::new(std::env::current_exe()?)
            .args(["--exact", "waiter", "--nocapture", "--test-threads", "1"])
            .env(WAITER, &w.kb)
            .env("WRITFOLD_KB_BUILD_WAIT_MS", "150")
            .output()?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    };
    {
        let Wait::Held(_held) =
            lock::acquire(&place.build_lock(), "rebuild", Duration::ZERO, &|| false)?
        else {
            return Err("the build lock is free".into());
        };
        let said = run()?;
        let me = format!("pid {} (rebuild, ", std::process::id());
        assert!(
            said.contains("error: refused: another process is building the index")
                && said.contains(&me)
                && said.contains("Run the command again"),
            "{said}"
        );
        assert_eq!(
            index_files(&w)?.len(),
            0,
            "the refused command built nothing"
        );
    }
    // The holder is gone (here: dropped; a kill closes the file as well).
    let said = run()?;
    assert!(
        said.contains("answered:") && said.contains("[rebuilt]"),
        "{said}"
    );
    assert_eq!(index_files(&w)?.len(), 1);
    Ok(())
}

/// Without the build lock two rebuilds may both be finished at once. The
/// second waits for the write lock of the file the first is replacing,
/// then finds the pointer moved and replaces the first one's file: one
/// file is left, and it is the second's.
#[test]
fn two_rebuilds_without_the_build_lock_replace_one_after_the_other() -> TestResult {
    let (w, file, place) = built()?;
    let (one, two) = (rebuilt(&place, &file)?, rebuilt(&place, &file)?);
    let (first, second) = std::thread::scope(|scope| -> TestResult<_> {
        let second = std::cell::RefCell::new(None);
        // The first holds the write lock of the current file here.
        let first = place.put_probed(&one, Duration::from_millis(50), &|step| {
            if step == "built" {
                let waiter = scope.spawn(|| {
                    place
                        .put(&two, Duration::from_secs(20))
                        .map_err(|e| e.to_string())
                });
                std::thread::sleep(Duration::from_millis(300));
                *second.borrow_mut() = Some(waiter);
            }
        })?;
        let second = second.into_inner().ok_or("the second ran")?;
        Ok((first, second.join().map_err(|_| "the second panicked")??))
    })?;
    assert_eq!(current(&w)?, second);
    assert!(!first.exists() && !file.exists());
    assert_eq!(index_files(&w)?.len(), 1, "one file is left");
    assert_eq!(leftovers(&w)?, Vec::<String>::new());
    Ok(())
}
