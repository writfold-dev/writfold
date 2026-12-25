use super::*;
use crate::process::ProcessSupervisor;
use std::cell::Cell;
use std::error::Error;
use std::process::Command;
use std::time::Duration;
use writfold_domain::ByteCount;

/// A real child that ends itself with SIGBUS, as Git does on a file cut
/// short under it; `rest` is what happens before its end is looked at.
fn ended_by_a_signal(
    supervisor: &ProcessSupervisor,
    rest: impl FnOnce(),
) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "kill -s BUS $$"]);
    let limits = ProcessLimits::new(ByteCount::new(4096)?, ByteCount::new(4096)?);
    let long = Instant::now() + Duration::from_secs(30);
    let output = process::run(
        &mut command,
        &[],
        limits,
        long,
        &AtomicBool::new(false),
        supervisor,
    );
    rest();
    Ok(output
        .map(|output| output.stdout)
        .map_err(|error| named(&["status"], error))?)
}

#[test]
fn a_signal_after_the_time_is_up_is_the_error_and_nothing_is_started_again()
-> Result<(), Box<dyn Error>> {
    let supervisor = ProcessSupervisor::enable()?;
    let starts = Cell::new(0_u32);
    let start = |rest: &dyn Fn()| {
        starts.set(starts.get() + 1);
        ended_by_a_signal(&supervisor, rest).map_err(|error| match error.downcast() {
            Ok(git) => *git,
            Err(_) => GitError::Malformed("the test's child did not start"),
        })
    };
    // In time: the second start is made, and its error stands.
    let deadline = Instant::now() + Duration::from_secs(30);
    let found = twice(deadline, || start(&|| ()));
    assert!(
        matches!(&found, Err(GitError::Signaled { command, signal: 7, .. }) if command == "status"),
        "{found:?}"
    );
    assert_eq!(starts.get(), 2);
    // The first child's end is looked at only after the time is up: its
    // error stands, and there is no second start.
    starts.set(0);
    let deadline = Instant::now() + Duration::from_millis(20);
    let late = || std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
    let found = twice(deadline, || start(&late));
    assert!(
        matches!(&found, Err(GitError::Signaled { command, signal: 7, .. }) if command == "status"),
        "{found:?}"
    );
    assert_eq!(starts.get(), 1);
    Ok(())
}
