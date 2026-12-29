//! One supervised command whose output is kept as bounded tails: the gate
//! runner of `writfold kb gate`, and (with [`run_tailed_input`]) the
//! external checkers of `writfold kb stale`. Unlike [`super::run`], a
//! non-zero exit, a signal or a timeout is a result, not an error, and
//! output beyond the limit drops its oldest bytes instead of failing. The
//! command runs in its own process group with stdin at end of file (or fed
//! the given bytes, then closed); when the leader exits, or
//! the deadline passes (TERM, a grace period, then KILL), the whole group
//! is killed and reaped, so nothing the command started outlives it. A
//! [`super::super::Watcher`] kills the group when this process is gone first.
use super::{OwnedChild, nonblocking, retryable};
use crate::process::{ProcessError, ProcessSupervisor, group};
use rustix::process::Signal;
use std::io::{Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::{ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

/// How long pipes are still read after the group was killed; a descendant
/// that escaped the group may hold them open.
const DRAIN: Duration = Duration::from_secs(2);

/// Between TERM and KILL when the caller asked for the stop: someone waits.
pub(crate) const STOPPING: Duration = Duration::from_secs(1);

/// The last bytes of one stream and how many it wrote in all.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Tail {
    pub bytes: Vec<u8>,
    pub total: u64,
}

/// How the command ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TailedEnd {
    Exited(i32),
    Signaled(i32),
    /// Stopped at the deadline (TERM, then KILL after the grace period).
    TimedOut,
    /// Stopped because the caller asked (#871), the same way.
    Stopped,
}

/// What [`run_tailed`] observed.
#[derive(Clone, Debug)]
pub struct Tailed {
    pub end: TailedEnd,
    pub stdout: Tail,
    pub stderr: Tail,
    pub elapsed: Duration,
}

/// Limits for [`run_tailed`].
#[derive(Clone, Copy, Debug)]
pub struct TailLimits {
    /// Bytes kept from the end of each stream.
    pub tail: usize,
    pub timeout: Duration,
    /// Between TERM and KILL at the deadline.
    pub grace: Duration,
}

/// Run `command` to its end. An error means it could not be started or
/// supervised; the caller must treat that as an unknown outcome.
pub fn run_tailed(
    command: &mut Command,
    limits: TailLimits,
    supervisor: &ProcessSupervisor,
) -> Result<Tailed, ProcessError> {
    run_tailed_input(command, &[], limits, supervisor)
}

/// [`run_tailed`], ended early once `stop` says so: the group gets TERM, and
/// KILL a second later.
pub fn run_tailed_until(
    command: &mut Command,
    limits: TailLimits,
    supervisor: &ProcessSupervisor,
    stop: &dyn Fn() -> bool,
) -> Result<Tailed, ProcessError> {
    supervised(command, &[], limits, supervisor, stop)
}

/// [`run_tailed`], with `input` written to the command's stdin (which is
/// then closed) while its output is read. A command that closes its stdin
/// early simply receives less; that is not an error.
pub fn run_tailed_input(
    command: &mut Command,
    input: &[u8],
    limits: TailLimits,
    supervisor: &ProcessSupervisor,
) -> Result<Tailed, ProcessError> {
    supervised(command, input, limits, supervisor, &|| false)
}

/// Run `command` to its end in a watched process group without requiring a
/// process-wide subreaper ([`ProcessSupervisor`]): feeds `input`, keeps
/// bounded tails up to `limits.tail`, stops on deadline or `stop` via
/// TERM -> grace -> [`group::kill_family`], and drains pipes for at most
/// [`DRAIN`] so leaked pipe holders never hang the caller (#1678).
pub fn run_bounded(
    command: &mut Command,
    input: &[u8],
    limits: TailLimits,
    stop: &dyn Fn() -> bool,
) -> Result<Tailed, ProcessError> {
    let started = Instant::now();
    let deadline = started
        .checked_add(limits.timeout)
        .ok_or(ProcessError::UnsupportedProfile("deadline overflow"))?;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut child, grp, watcher) = group::spawn_group(command)?;
    let mut pipes = Pipes {
        stdin: child.stdin.take(),
        stdout: child.stdout.take(),
        stderr: child.stderr.take(),
    };
    pipes.set_nonblocking()?;
    let mut out = (Tail::default(), Tail::default());
    let mut target = Standalone {
        group: grp,
        escaped: Vec::new(),
    };
    let early = drive_pipes(
        &mut pipes,
        input,
        &mut out,
        (limits, deadline),
        stop,
        &mut target,
    )?;
    group::kill_family_with(grp, &target.escaped);
    drain_bounded(&mut pipes, &mut out, limits.tail)?;
    drop(pipes);
    drop(watcher);
    let status = child.wait().map_err(ProcessError::Cleanup)?;
    finish_tailed(early, status, out, started.elapsed())
}

struct Pipes {
    stdin: Option<ChildStdin>,
    stdout: Option<ChildStdout>,
    stderr: Option<ChildStderr>,
}

impl Pipes {
    fn set_nonblocking(&self) -> Result<(), ProcessError> {
        if let Some(p) = &self.stdin {
            nonblocking(p)?;
        }
        if let Some(p) = &self.stdout {
            nonblocking(p)?;
        }
        if let Some(p) = &self.stderr {
            nonblocking(p)?;
        }
        Ok(())
    }
}

trait Target {
    fn exited(&self) -> Result<bool, ProcessError>;
    fn term(&mut self) -> Result<(), ProcessError>;
    fn kill(&mut self) -> Result<(), ProcessError>;
}

struct Standalone {
    group: rustix::process::Pid,
    escaped: Vec<rustix::process::Pid>,
}

impl Target for Standalone {
    fn exited(&self) -> Result<bool, ProcessError> {
        Ok(group::group_over(self.group))
    }

    fn term(&mut self) -> Result<(), ProcessError> {
        for pid in group::signal_family(self.group, Signal::TERM) {
            if !self.escaped.contains(&pid) {
                self.escaped.push(pid);
            }
        }
        Ok(())
    }

    fn kill(&mut self) -> Result<(), ProcessError> {
        group::kill_family_with(self.group, &self.escaped);
        Ok(())
    }
}

impl Target for OwnedChild<'_> {
    fn exited(&self) -> Result<bool, ProcessError> {
        OwnedChild::exited(self)
    }

    fn term(&mut self) -> Result<(), ProcessError> {
        OwnedChild::signal_group(self, Signal::TERM)
    }

    fn kill(&mut self) -> Result<(), ProcessError> {
        OwnedChild::kill_group(self)
    }
}

fn drive_pipes(
    pipes: &mut Pipes,
    input: &[u8],
    out: &mut (Tail, Tail),
    (limits, deadline): (TailLimits, Instant),
    stop: &dyn Fn() -> bool,
    target: &mut impl Target,
) -> Result<Option<TailedEnd>, ProcessError> {
    let mut sent = 0;
    let mut early = None;
    let mut grace = limits.grace;
    let mut termed: Option<Instant> = None;
    loop {
        let fed = feed_pipe(&mut pipes.stdin, input, &mut sent)?;
        let progressed = pump_pipes(pipes, out, limits.tail)? || fed;
        if target.exited()? {
            return Ok(early);
        }
        let now = Instant::now();
        match termed {
            None if now >= deadline || stop() => {
                early = Some(if now >= deadline {
                    TailedEnd::TimedOut
                } else {
                    grace = grace.min(STOPPING);
                    TailedEnd::Stopped
                });
                target.term()?;
                termed = Some(now);
            }
            Some(at) if now.duration_since(at) >= grace => {
                target.kill()?;
            }
            _ => {}
        }
        if !progressed {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn drain_bounded(
    pipes: &mut Pipes,
    out: &mut (Tail, Tail),
    limit: usize,
) -> Result<(), ProcessError> {
    let until = Instant::now() + DRAIN;
    while (pipes.stdout.is_some() || pipes.stderr.is_some()) && Instant::now() < until {
        if !pump_pipes(pipes, out, limit)? {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    pipes.stdout.take();
    pipes.stderr.take();
    Ok(())
}

fn finish_tailed(
    early: Option<TailedEnd>,
    status: std::process::ExitStatus,
    out: (Tail, Tail),
    elapsed: Duration,
) -> Result<Tailed, ProcessError> {
    let end = match (early, status.code(), status.signal()) {
        (Some(early), _, _) => early,
        (None, Some(code), _) => TailedEnd::Exited(code),
        (None, None, Some(signal)) => TailedEnd::Signaled(signal),
        (None, None, None) => return Err(ProcessError::UnsupportedProfile("exit status")),
    };
    Ok(Tailed {
        end,
        stdout: out.0,
        stderr: out.1,
        elapsed,
    })
}

fn supervised(
    command: &mut Command,
    input: &[u8],
    limits: TailLimits,
    supervisor: &ProcessSupervisor,
    stop: &dyn Fn() -> bool,
) -> Result<Tailed, ProcessError> {
    let started = Instant::now();
    let deadline = started
        .checked_add(limits.timeout)
        .ok_or(ProcessError::UnsupportedProfile("deadline overflow"))?;
    let mut child = OwnedChild::spawn(command, supervisor)?;
    child.watcher = Some(super::super::Watcher::over(child.group)?);
    let mut pipes = Pipes {
        stdin: child.stdin.take(),
        stdout: child.stdout.take(),
        stderr: child.stderr.take(),
    };
    let mut out = (Tail::default(), Tail::default());
    let early = drive_pipes(
        &mut pipes,
        input,
        &mut out,
        (limits, deadline),
        stop,
        &mut child,
    )?;
    child.kill_group()?;
    drain_bounded(&mut pipes, &mut out, limits.tail)?;
    drop(pipes);
    let status = child.finish()?;
    finish_tailed(early, status, out, started.elapsed())
}

/// Write what stdin takes now; close it once everything is written (or
/// the command closed its end). Returns whether anything moved.
fn feed_pipe(
    stdin: &mut Option<ChildStdin>,
    input: &[u8],
    sent: &mut usize,
) -> Result<bool, ProcessError> {
    let Some(pipe) = stdin else {
        return Ok(false);
    };
    if *sent >= input.len() {
        stdin.take();
        return Ok(true);
    }
    match pipe.write(&input[*sent..]) {
        Ok(count) => {
            *sent += count;
            Ok(count > 0)
        }
        Err(error) if retryable(&error) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {
            stdin.take();
            Ok(true)
        }
        Err(error) => Err(error.into()),
    }
}

/// Read what both pipes hold now. Returns whether anything moved.
fn pump_pipes(
    pipes: &mut Pipes,
    out: &mut (Tail, Tail),
    limit: usize,
) -> Result<bool, ProcessError> {
    let a = read_tail(&mut pipes.stdout, &mut out.0, limit)?;
    let b = read_tail(&mut pipes.stderr, &mut out.1, limit)?;
    Ok(a || b)
}

fn read_tail<R: Read>(
    pipe: &mut Option<R>,
    tail: &mut Tail,
    limit: usize,
) -> Result<bool, ProcessError> {
    let mut progressed = false;
    let mut buffer = [0_u8; 65536];
    while let Some(reader) = pipe {
        match reader.read(&mut buffer) {
            Ok(0) => {
                pipe.take();
                progressed = true;
            }
            Ok(count) => {
                progressed = true;
                tail.total = tail.total.saturating_add(count as u64);
                tail.bytes.extend_from_slice(&buffer[..count]);
                if tail.bytes.len() > limit {
                    let excess = tail.bytes.len() - limit;
                    tail.bytes.drain(..excess);
                }
            }
            Err(error) if retryable(&error) => break,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(progressed)
}
