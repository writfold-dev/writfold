use super::*;
use crate::wake::{Bell, channel};
use std::{
    fs,
    sync::mpsc::RecvTimeoutError,
    time::{Duration, Instant},
};
use writfold_runtime::testdir::Dir;

/// Longer than the thread needs, shorter than its slow look.
const SOON: Duration = Duration::from_secs(10);

/// A plan's first folder and each event in it are told, and the thread ends
/// when the watch is dropped.
#[test]
fn a_new_file_is_told_and_the_thread_ends_with_its_watch() -> std::io::Result<()> {
    let run = Dir::new("plan-told")?;
    let (stop, held) = rustix::pipe::pipe()?;
    let (post, moved) = channel(&Bell::default());
    let thread = follow(&run.join("plan"), stop, post);
    // A file beside the folder is no event of the plan.
    fs::write(run.join("note.md"), "")?;
    let quiet = moved.recv_timeout(Duration::from_millis(1_500));
    assert_eq!(quiet, Err(RecvTimeoutError::Timeout));
    let plan = run.join("plan");
    fs::create_dir(&plan)?;
    for name in ["1.json", "2.json"] {
        fs::write(plan.join(name), "{}")?;
        assert_eq!(moved.recv_timeout(SOON), Ok(()), "{name}");
    }
    drop(held);
    assert!(thread.is_some_and(|thread| thread.join().is_ok()));
    Ok(())
}

/// On Linux the system tells it: nobody waits for a look by the clock.
#[cfg(target_os = "linux")]
#[test]
fn a_change_is_told_without_a_look_by_the_clock() -> std::io::Result<()> {
    let run = Dir::new("plan-linux")?;
    let plan = run.join("plan");
    fs::create_dir(&plan)?;
    let told = told::new();
    assert!(
        told.as_ref()
            .is_some_and(|told| told::watch(told, &run.join("plan")))
    );
    let (stop, _held) = rustix::pipe::pipe()?;
    let (post, moved) = channel(&Bell::default());
    drop(follow(&run.join("plan"), stop, post));
    std::thread::sleep(Duration::from_millis(200));
    let at = Instant::now();
    fs::write(plan.join("1.json"), "{}")?;
    assert_eq!(moved.recv_timeout(SOON), Ok(()));
    let slow = Duration::from_secs(TOLD_S.unsigned_abs());
    assert!(at.elapsed() < slow);
    Ok(())
}
