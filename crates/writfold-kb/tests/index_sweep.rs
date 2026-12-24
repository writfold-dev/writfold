//! What a sweep beside the index takes and what it leaves (#1226,
//! `index::sweep`): by locks where this version can ask the kernel, by
//! seven days without a write where it cannot.
mod support;

use std::path::Path;
use std::time::Duration;
use support::TestResult;
use support::index::{built, current, dir, index_files, journal, rebuilt};

/// Nothing has written `path` for eight days.
fn aged(path: &Path) -> TestResult {
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(8 * 24 * 3600);
    std::fs::File::options()
        .write(true)
        .open(path)?
        .set_modified(long_ago)?;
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
    aged(&fixed)?;
    place.sweep();
    assert!(
        !fixed.exists(),
        "an index nobody has written for a week is swept"
    );
    assert_eq!(current(&w)?, new);
    Ok(())
}

/// The temporaries of versions before the pointer, which nobody else
/// removes once every process has updated, and the files of a process
/// that holds no build lock (a check): left while they may be in use,
/// taken when nothing has written them for seven days. The journal of an
/// index file that is gone is taken; the journal of one that is there is
/// its writer's.
#[test]
fn what_this_version_does_not_own_goes_after_seven_days() -> TestResult {
    let (w, file, place) = built()?;
    let d = dir(&w);
    let mut theirs = vec![place.scratch("copy")];
    for old in ["rebuild", "verify", "copy", "shape", "check"] {
        theirs.push(d.join(format!(".kb-{old}-4194999-3.tmp")));
        theirs.push(d.join(format!(".kb-{old}-4194999-3.tmp-journal")));
    }
    for path in &theirs {
        std::fs::write(path, "in use, for all this version knows")?;
    }
    let gone = file.with_file_name(
        (file.file_name().ok_or("name")?.to_string_lossy()).replace(".sqlite", "0.sqlite"),
    );
    assert!(!gone.exists());
    let orphan = journal(&gone);
    std::fs::write(&orphan, "the journal of an index file that is gone")?;
    let live = journal(&file);
    std::fs::write(&live, "")?;
    place.sweep();
    for path in &theirs {
        assert!(path.exists(), "{} was taken while new", path.display());
    }
    assert!(!orphan.exists(), "the journal of a file that is gone stays");
    assert!(live.exists(), "the journal of the current index was taken");
    std::fs::remove_file(&live)?;
    for path in &theirs {
        aged(path)?;
    }
    place.sweep();
    for path in &theirs {
        assert!(!path.exists(), "{} stays for ever", path.display());
    }
    assert_eq!(current(&w)?, file);
    assert_eq!(index_files(&w)?.len(), 1);
    Ok(())
}
