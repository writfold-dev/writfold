//! A command left running (#989): its process, its output and its end.
//!
//! This is the host's half and decides nothing. Who may start one, which
//! end stands and what is said of it are `native::task`'s. Here: start the
//! command in a process group of its own, keep what it writes, say when it
//! has exited **and** its output is at its end (or that some may be
//! missing), and kill the whole group when told to, or when this process is
//! gone, however it went.
use super::keep::Drained;
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How long an exit waits for the output to end, when something the command
/// left behind holds the pipe open.
pub const PATIENCE: Duration = Duration::from_secs(2);

/// How much of the end of the output a row looks for its last line in.
const SEEN: usize = 2048;

/// Watches this process: its write end closes when this process is gone,
/// and then the watcher kills the group it is in. The command replaces the
/// shell, so the group and its leader are the command's.
const WATCHED: &str = r#"exec 3<&0 </dev/null
(read -r _ <&3; kill -KILL 0) >/dev/null 2>&1 &
exec "$@" 3<&-"#;

/// What a task wrote, standard output and error in the order they came.
#[derive(Default)]
pub struct Log {
    pub drained: Drained,
    pub lines: u64,
    /// The pipe is at its end.
    at_end: bool,
    /// Nothing more is taken: the task was stopped, or its end was said.
    closed: bool,
}

impl Log {
    /// The last line that holds anything, from the end of what was kept.
    pub fn last_line(&self) -> String {
        let tail = self.drained.last.len().saturating_sub(SEEN);
        let bytes: Vec<u8> = self.drained.last.iter().skip(tail).copied().collect();
        let text = String::from_utf8_lossy(&bytes);
        let line = text.lines().rev().find(|line| !line.trim().is_empty());
        line.unwrap_or_default().to_owned()
    }

    /// Nothing more is taken: the task was stopped or has ended.
    pub fn is_closed(&self) -> bool {
        self.closed
    }
}

/// An exit, said once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Exit {
    pub code: i32,
    /// The output was read to its end.
    pub whole: bool,
}

/// One running command.
pub struct Left {
    child: Child,
    group: Pid,
    /// Held, never written: see [`WATCHED`].
    hold: Option<ChildStdin>,
    log: Arc<Mutex<Log>>,
    started: Duration,
    /// When the leader was first seen to have exited.
    exited: Option<Instant>,
    reaped: bool,
}

fn locked(log: &Mutex<Log>) -> MutexGuard<'_, Log> {
    log.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Time that does not jump with the wall clock and counts the time the
/// machine sleeps, so a task's eight hours are eight hours.
pub fn now() -> Duration {
    #[cfg(target_os = "linux")]
    let id = rustix::time::ClockId::Boottime;
    #[cfg(not(target_os = "linux"))]
    let id = rustix::time::ClockId::Monotonic;
    let at = rustix::time::clock_gettime(id);
    Duration::new(
        u64::try_from(at.tv_sec).unwrap_or(0),
        u32::try_from(at.tv_nsec).unwrap_or(0),
    )
}

/// `inner` under the watcher, both streams into `out`.
fn watched(inner: &Command, out: std::io::PipeWriter) -> std::io::Result<Command> {
    let mut command = Command::new("sh");
    command.args(["-c", WATCHED, "sh"]);
    command.arg(inner.get_program()).args(inner.get_args());
    if let Some(dir) = inner.get_current_dir() {
        command.current_dir(dir);
    }
    for (name, value) in inner.get_envs() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(out.try_clone()?)
        .stderr(out);
    Ok(command)
}

fn drain(mut from: std::io::PipeReader, log: &Mutex<Log>) {
    let mut chunk = [0_u8; 8192];
    loop {
        let read = match from.read(&mut chunk) {
            Ok(n) => chunk.get(..n).unwrap_or(&[]),
            Err(why) if why.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => &[],
        };
        let mut log = locked(log);
        if read.is_empty() || log.closed {
            log.at_end = read.is_empty();
            return;
        }
        log.drained.push(read);
        let ends = read.iter().filter(|byte| **byte == b'\n').count();
        log.lines = log
            .lines
            .saturating_add(u64::try_from(ends).unwrap_or(u64::MAX));
    }
}

impl Left {
    /// Start `inner`: its program, arguments, directory and variables.
    pub fn start(inner: &Command) -> std::io::Result<Left> {
        let (from, to) = std::io::pipe()?;
        // The command, which holds the pipe's write ends, is dropped here:
        // after this only the task's processes hold one.
        let mut child = watched(inner, to)?.spawn()?;
        let log = Arc::new(Mutex::new(Log::default()));
        let filled = Arc::clone(&log);
        let left = Left {
            group: Pid::from_child(&child),
            hold: child.stdin.take(),
            child,
            log,
            started: now(),
            exited: None,
            reaped: false,
        };
        std::thread::Builder::new()
            .name("task-output".into())
            .spawn(move || drain(from, &filled))?;
        Ok(left)
    }

    /// What it has written so far.
    pub fn log(&self) -> MutexGuard<'_, Log> {
        locked(&self.log)
    }

    /// How long ago it started, on [`now`]'s clock.
    pub fn age(&self) -> Duration {
        now().saturating_sub(self.started)
    }

    /// Whether the leader has exited. It is not reaped, so its group's
    /// number cannot be another's yet.
    fn over(&self) -> bool {
        let flags = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        waitid(WaitId::Pid(self.group), flags).is_ok_and(|status| status.is_some())
    }

    /// The exit, once: after the leader is gone and its output is at its
    /// end, or `patience` after the leader is gone.
    pub fn poll(&mut self, patience: Duration) -> Option<Exit> {
        if self.reaped || !self.over() {
            return None;
        }
        let since = *self.exited.get_or_insert_with(Instant::now);
        let whole = self.log().at_end;
        if !whole && since.elapsed() < patience {
            return None;
        }
        let status = self.kill()?;
        let signalled = || status.signal().map(|signal| signal.saturating_add(128));
        Some(Exit {
            code: status.code().or_else(signalled).unwrap_or(-1),
            whole: self.log().at_end,
        })
    }

    /// Stop it: what is still in the pipe is dropped, and every process of
    /// its group dies. A contained command's namespace dies with them, so
    /// one that made a group of its own dies too.
    pub fn stop(&mut self) {
        self.log().closed = true;
        self.kill();
    }

    /// Kill the group, then reap its leader.
    fn kill(&mut self) -> Option<std::process::ExitStatus> {
        if self.reaped {
            return None;
        }
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a group with no member left cannot be signalled, and that is the goal"
        )]
        let _ = kill_process_group(self.group, Signal::KILL);
        self.hold = None;
        self.reaped = true;
        let status = self.child.wait().ok();
        self.log().closed = true;
        status
    }
}

/// The session's end: nothing outlives it.
impl Drop for Left {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(test)]
mod tests;
