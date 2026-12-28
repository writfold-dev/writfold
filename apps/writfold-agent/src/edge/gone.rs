//! The end of input (#1178): the terminal hung up, or a signal asks the
//! process to end (#1545). The loop is told to leave, as Ctrl+C twice tells
//! it, so the last journal lines are written and what runs is stopped.
//!
//! crossterm reads a hung-up terminal's end of file for ever, inside a call
//! that does not return, so the reader cannot be asked to see it. A thread
//! of its own waits for the hangup and puts other files in the standard
//! streams' places: the read in flight finds nothing and waits, and what is
//! still written goes nowhere instead of failing.
use super::Input;
use crate::queue::Queue;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
    pipe::{PipeFlags, pipe_with},
    stdio::{dup2_stderr, dup2_stdin, dup2_stdout},
};
use std::{fs::OpenOptions, io, os::fd::OwnedFd, sync::OnceLock};
use writfold_harness::intake::Class;

/// Held open so the pipe in standard input's place never reads as ended.
static NEVER: OnceLock<OwnedFd> = OnceLock::new();

/// Watch for the end of input and send `Quit` to `to` when it comes. Without
/// a watch (no descriptor left) the session runs as before.
pub(super) fn watch(to: Queue<Input>) {
    let Ok((signalled, raise)) = pipe_with(PipeFlags::CLOEXEC) else {
        return;
    };
    // One byte, twice at most: the pipe takes it without waiting.
    crate::signals::at_signal(move || {
        rustix::io::write(&raise, &[1]).unwrap_or_default();
    });
    writfold_runtime::threads::spawn(move || {
        if wait(&signalled).is_err() {
            return;
        }
        if hung_up().unwrap_or(false) {
            // Failing leaves the streams on the dead terminal; leaving
            // still stops the spin.
            drop(detach());
        }
        // A closed queue means the loop has already left.
        let sent = to.send(Class::Lossless, Input::Quit);
        drop(sent);
    });
}

/// Until standard input hangs up or a signal came, with no timer.
fn wait(signalled: &OwnedFd) -> rustix::io::Result<()> {
    let stdin = io::stdin();
    let mut fds = [
        // No events asked: only a hangup or an error is reported.
        PollFd::new(&stdin, PollFlags::empty()),
        PollFd::new(signalled, PollFlags::IN),
    ];
    loop {
        match poll(&mut fds, None) {
            Ok(_) => return Ok(()),
            Err(Errno::INTR) => {}
            Err(error) => return Err(error),
        }
    }
}

fn hung_up() -> rustix::io::Result<bool> {
    let stdin = io::stdin();
    let mut fds = [PollFd::new(&stdin, PollFlags::empty())];
    poll(&mut fds, Some(&Timespec::default()))?;
    let gone = PollFlags::HUP | PollFlags::ERR;
    Ok(fds.iter().any(|fd| fd.revents().intersects(gone)))
}

fn detach() -> io::Result<()> {
    let (read, write) = pipe_with(PipeFlags::CLOEXEC | PipeFlags::NONBLOCK)?;
    // Set once: there is one watch a process.
    drop(NEVER.set(write));
    dup2_stdin(&read)?;
    let null = OpenOptions::new().write(true).open("/dev/null")?;
    dup2_stdout(&null)?;
    dup2_stderr(&null)?;
    Ok(())
}
