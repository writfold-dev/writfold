use super::{ProcessError, ProcessLimits, ProcessSupervisor};
use rustix::fd::AsFd;
use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
use std::io::{Read, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(crate) struct Output {
    pub stdout: Vec<u8>,
}

#[path = "tailed.rs"]
pub(super) mod tailed;
pub use tailed::{
    Tail, TailLimits, Tailed, TailedEnd, run_bounded, run_tailed, run_tailed_input,
    run_tailed_until,
};

struct OwnedChild<'a> {
    child: Child,
    group: Pid,
    stdin: Option<ChildStdin>,
    stdout: Option<ChildStdout>,
    stderr: Option<ChildStderr>,
    reaped: bool,
    supervisor: &'a ProcessSupervisor,
    /// For a command whose end this process waits for: see [`super::Watcher`].
    watcher: Option<super::Watcher>,
    /// Descendants observed before `TERM` so reparented processes still die at `KILL`.
    escaped: Vec<Pid>,
}

impl<'a> OwnedChild<'a> {
    fn spawn(
        command: &mut Command,
        supervisor: &'a ProcessSupervisor,
    ) -> Result<Self, ProcessError> {
        supervisor.ensure_current()?;
        command
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn()?;
        let group = Pid::from_child(&child);
        let owned = Self {
            stdin: child.stdin.take(),
            stdout: child.stdout.take(),
            stderr: child.stderr.take(),
            child,
            group,
            reaped: false,
            watcher: None,
            escaped: Vec::new(),
            supervisor,
        };
        if let Some(pipe) = &owned.stdin {
            nonblocking(pipe)?;
        }
        if let Some(pipe) = &owned.stdout {
            nonblocking(pipe)?;
        }
        if let Some(pipe) = &owned.stderr {
            nonblocking(pipe)?;
        }
        Ok(owned)
    }

    fn check_signallable(&self) -> Result<(), ProcessError> {
        if self.reaped {
            return Err(ProcessError::UnsupportedProfile(
                "cannot signal a reaped child",
            ));
        }
        self.exited()?;
        Ok(())
    }

    fn kill_group(&self) -> Result<(), ProcessError> {
        self.check_signallable()?;
        super::group::kill_family_with(self.group, &self.escaped);
        Ok(())
    }

    fn signal_group(&mut self, signal: Signal) -> Result<(), ProcessError> {
        self.check_signallable()?;
        for pid in super::group::signal_family(self.group, signal) {
            if !self.escaped.contains(&pid) {
                self.escaped.push(pid);
            }
        }
        match kill_process_group(self.group, signal) {
            Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(()),
            Err(error) => Err(ProcessError::Cleanup(error.into())),
        }
    }

    fn exited(&self) -> Result<bool, ProcessError> {
        // NOWAIT keeps the group leader's PID reserved until descendant reaping.
        loop {
            match waitid(
                WaitId::Pid(self.group),
                WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
            ) {
                Ok(status) => return Ok(status.is_some()),
                Err(rustix::io::Errno::INTR) => continue,
                Err(error) => return Err(error.into()),
            }
        }
    }

    fn await_exit(&self) -> Result<(), ProcessError> {
        loop {
            match waitid(
                WaitId::Pid(self.group),
                WaitIdOptions::EXITED | WaitIdOptions::NOWAIT,
            ) {
                Ok(Some(_)) => return Ok(()),
                Ok(None) => {
                    return Err(ProcessError::Cleanup(std::io::Error::other(
                        "blocking wait returned no leader",
                    )));
                }
                Err(rustix::io::Errno::INTR) => continue,
                Err(error) => return Err(ProcessError::Cleanup(error.into())),
            }
        }
    }

    fn finish(&mut self) -> Result<std::process::ExitStatus, ProcessError> {
        self.kill_group()?;
        self.stdin.take();
        // EOF only closes pipe ownership. Silent descendants must also be reaped.
        let drained = drain(&mut self.stdout, &mut self.stderr);
        self.await_exit()?;
        self.supervisor.reap_descendants(self.group)?;
        // While the leader is unreaped the group's number is nobody else's.
        self.watcher.take();
        // Reap the reserved leader last; never signal or enumerate this group
        // after its identity can be reused by another process.
        let waited = self.child.wait().map_err(ProcessError::Cleanup);
        self.reaped = waited.is_ok();
        drained?;
        waited
    }
}

impl Drop for OwnedChild<'_> {
    fn drop(&mut self) {
        let mut reported = false;
        while !self.reaped {
            if let Err(error) = self.finish()
                && !self.reaped
            {
                if !reported {
                    // A failed diagnostic must not panic during destruction or
                    // change the requirement to keep owning unquiesced work.
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "diagnostic only; must not panic in Drop"
                    )]
                    let _ = writeln!(
                        std::io::stderr().lock(),
                        "native process cleanup failed; ownership retained: {error}"
                    );
                    reported = true;
                }
                // Cleanup may outlive a request deadline. Returning here
                // would release enclosing leases with live/unreaped work.
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

pub(crate) fn run(
    command: &mut Command,
    input: &[u8],
    budgets: ProcessLimits,
    deadline: Instant,
    cancelled: &AtomicBool,
    supervisor: &ProcessSupervisor,
) -> Result<Output, ProcessError> {
    check_stop(deadline, cancelled)?;
    let mut child = OwnedChild::spawn(command, supervisor)?;
    let result = communicate(&mut child, input, budgets, deadline, cancelled);
    let status = child.finish()?;
    let stdout = reported(result, status)?;
    Ok(Output { stdout })
}

/// What a child's run comes to. One that was stopped from here is
/// reported as why it was stopped, whatever its status then says. One
/// that was let run to its end is reported by its status: `communicate`
/// saw the leader ended before it killed what was left of the group, so
/// a signal in `status` is one that this process did not send (#1442).
fn reported(
    result: Result<(Vec<u8>, Vec<u8>), ProcessError>,
    status: std::process::ExitStatus,
) -> Result<Vec<u8>, ProcessError> {
    let (stdout, stderr) = result?;
    if status.success() {
        return Ok(stdout);
    }
    Err(match status.signal() {
        Some(signal) => ProcessError::Signaled { signal, stderr },
        None => ProcessError::Command {
            status: status.code(),
            stderr,
        },
    })
}

fn communicate(
    child: &mut OwnedChild<'_>,
    input: &[u8],
    budgets: ProcessLimits,
    deadline: Instant,
    cancelled: &AtomicBool,
) -> Result<(Vec<u8>, Vec<u8>), ProcessError> {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut sent = 0;
    let mut exited = false;
    loop {
        check_stop(deadline, cancelled)?;
        if sent == input.len() {
            child.stdin.take();
        }
        let mut progressed = false;
        if let Some(pipe) = &mut child.stdin {
            match pipe.write(&input[sent..]) {
                Ok(0) => return Err(ProcessError::ClosedStdin),
                Ok(count) => {
                    sent += count;
                    progressed = true;
                }
                Err(error) if retryable(&error) => {}
                Err(error) => return Err(error.into()),
            }
        }
        progressed |= read_bounded(
            &mut child.stdout,
            &mut stdout,
            budgets.stdout.get(),
            "stdout",
        )?;
        progressed |= read_bounded(
            &mut child.stderr,
            &mut stderr,
            budgets.stderr.get(),
            "stderr",
        )?;
        if !exited && child.exited()? {
            child.kill_group()?;
            exited = true;
        }
        if exited && child.stdout.is_none() && child.stderr.is_none() {
            return Ok((stdout, stderr));
        }
        // Poll again at once while data moves; back off only when idle, so
        // large outputs are not paced at one buffer per millisecond.
        if !progressed {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

fn nonblocking(pipe: &impl AsFd) -> Result<(), ProcessError> {
    fcntl_setfl(pipe, fcntl_getfl(pipe)? | OFlags::NONBLOCK)?;
    Ok(())
}

/// Read what the pipe holds now, up to `limit` total bytes. Returns whether
/// any bytes (or end of file) were observed.
fn read_bounded<R: Read>(
    pipe: &mut Option<R>,
    bytes: &mut Vec<u8>,
    limit: u64,
    stream: &'static str,
) -> Result<bool, ProcessError> {
    let mut progressed = false;
    while pipe.is_some() {
        if !read_once(pipe, bytes, limit, stream)? {
            break;
        }
        progressed = true;
    }
    Ok(progressed)
}

#[expect(
    clippy::map_err_ignore,
    reason = "TryReserveError is reported as the allocation budget refusal, which names the limit"
)]
fn read_once<R: Read>(
    pipe: &mut Option<R>,
    bytes: &mut Vec<u8>,
    limit: u64,
    stream: &'static str,
) -> Result<bool, ProcessError> {
    let Some(reader) = pipe else {
        return Ok(false);
    };
    let mut buffer = [0_u8; 65536];
    let remaining = limit.saturating_sub(bytes.len() as u64);
    let count = remaining.saturating_add(1).min(buffer.len() as u64) as usize;
    match reader.read(&mut buffer[..count]) {
        Ok(0) => {
            pipe.take();
        }
        Ok(count) => {
            if count as u64 > remaining {
                return Err(ProcessError::Budget { stream, limit });
            }
            let required = bytes.len().checked_add(count).ok_or(ProcessError::Budget {
                stream: "allocation",
                limit,
            })?;
            if required > bytes.capacity() {
                let ceiling = usize::try_from(limit).unwrap_or(usize::MAX);
                let capacity = required
                    .max(bytes.capacity().saturating_mul(2))
                    .min(ceiling);
                bytes
                    .try_reserve_exact(capacity - bytes.len())
                    .map_err(|_| ProcessError::Budget {
                        stream: "allocation",
                        limit,
                    })?;
            }
            bytes.extend_from_slice(&buffer[..count]);
        }
        Err(error) if retryable(&error) => return Ok(false),
        Err(error) => return Err(error.into()),
    }
    Ok(true)
}

fn drain<A: Read, B: Read>(a: &mut Option<A>, b: &mut Option<B>) -> Result<(), ProcessError> {
    let mut failure = None;
    while a.is_some() || b.is_some() {
        if let Err(error) = discard(a) {
            failure = Some(error);
        }
        if let Err(error) = discard(b) {
            failure = Some(error);
        }
        if a.is_some() || b.is_some() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    failure.map_or(Ok(()), |error| Err(ProcessError::Cleanup(error)))
}

fn discard<R: Read>(pipe: &mut Option<R>) -> std::io::Result<()> {
    let Some(reader) = pipe else {
        return Ok(());
    };
    let mut buffer = [0_u8; 8192];
    match reader.read(&mut buffer) {
        Ok(0) => {
            pipe.take();
        }
        Ok(_) => {}
        Err(error) if retryable(&error) => {}
        Err(error) => {
            pipe.take();
            return Err(error);
        }
    }
    Ok(())
}

fn retryable(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
    )
}

pub(crate) fn check_stop(deadline: Instant, cancelled: &AtomicBool) -> Result<(), ProcessError> {
    if cancelled.load(Ordering::Acquire) {
        return Err(ProcessError::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(ProcessError::Deadline);
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
