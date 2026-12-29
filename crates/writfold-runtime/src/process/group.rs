//! Single owner for process-group lifecycle and cleanup (#1678):
//! spawn in a dedicated group with a [`Watcher`], end with TERM -> grace ->
//! KILL (including descendants that escaped via `setsid`/`setpgid`), and
//! inspect pipe holders.
use super::Watcher;
use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, kill_process, kill_process_group, waitid,
};
use std::io;
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Default grace period between TERM and KILL when stopping a group.
pub const GRACE: Duration = Duration::from_secs(1);

/// How long output pipes are still drained once the group is gone.
pub const PATIENCE: Duration = Duration::from_secs(2);

/// Spawn `command` in its own process group (`process_group(0)`) with a
/// [`Watcher`] attached. If the watcher cannot start, the group is ended and
/// the child is reaped before returning the error.
pub fn spawn_group(command: &mut Command) -> io::Result<(Child, Pid, Watcher)> {
    command.process_group(0);
    let mut child = command.spawn()?;
    let group = Pid::from_child(&child);
    match Watcher::over(group) {
        Ok(watcher) => Ok((child, group, watcher)),
        Err(why) => {
            kill_family(group);
            #[expect(
                clippy::let_underscore_must_use,
                reason = "reaping after failed watcher"
            )]
            let _ = child.wait();
            Err(why)
        }
    }
}

/// Whether the group leader has exited, without reaping it (so its group ID
/// remains reserved).
pub fn group_over(group: Pid) -> bool {
    let flags = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    waitid(WaitId::Pid(group), flags).is_ok_and(|status| status.is_some())
}

/// Send `signal` to the process group `group`, ignoring `ESRCH`.
pub fn signal_group(group: Pid, signal: Signal) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "group may have no member left"
    )]
    let _ = kill_process_group(group, signal);
}

/// Send `signal` to `group` and every currently known descendant (including
/// any in another group), returning those descendants so callers can still
/// kill them if the leader exits and reparents them before `KILL`.
pub fn signal_family(group: Pid, signal: Signal) -> Vec<Pid> {
    let members = family(group, &[]);
    signal_group(group, signal);
    for &pid in &members {
        signal_pid(pid, signal);
    }
    members
}

/// Send `TERM` to `group` and its known descendants, wait up to `grace` for
/// the leader to exit, then [`kill_family_with`]. The leader must not yet be reaped.
pub fn end_group(group: Pid, grace: Duration) {
    let escaped = signal_family(group, Signal::TERM);
    let asked = Instant::now();
    while asked.elapsed() < grace && !group_over(group) {
        std::thread::sleep(Duration::from_millis(5));
    }
    kill_family_with(group, &escaped);
}

/// Stop and kill `group` and every descendant (including any that created a
/// new process group or session).
pub fn kill_family(group: Pid) {
    kill_family_with(group, &[]);
}

/// Like [`kill_family`], also ensuring previously observed `known`
/// descendants are stopped and killed even if the leader already exited and
/// reparented them. The leader must not yet be reaped.
pub fn kill_family_with(group: Pid, known: &[Pid]) {
    signal_group(group, Signal::STOP);
    let mut found: Vec<Pid> = known.to_vec();
    for &pid in &found {
        signal_pid(pid, Signal::STOP);
    }
    for _ in 0..8 {
        let added: Vec<Pid> = family(group, &found)
            .into_iter()
            .filter(|pid| !found.contains(pid))
            .collect();
        if added.is_empty() {
            break;
        }
        for pid in added {
            signal_pid(pid, Signal::STOP);
            found.push(pid);
        }
    }
    signal_group(group, Signal::KILL);
    for pid in found {
        signal_pid(pid, Signal::KILL);
    }
}

/// Signal one process, ignoring `ESRCH`.
fn signal_pid(pid: Pid, what: Signal) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "process may have already ended"
    )]
    let _ = kill_process(pid, what);
}

/// Convert a positive raw PID; dying processes report `-1`.
fn numbered(raw: i32) -> Option<Pid> {
    Pid::from_raw(raw.max(0))
}

/// All processes in `group`, plus direct children of `group` or `found`.
pub fn family(group: Pid, found: &[Pid]) -> Vec<Pid> {
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let rows: Vec<(Pid, Option<Pid>, Option<Pid>)> = all
        .filter_map(|entry| {
            let id = entry.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
            let mut words = stat.rsplit_once(')')?.1.split_whitespace().skip(1);
            let mut next = || words.next()?.parse().ok().and_then(numbered);
            Some((numbered(id)?, next(), next()))
        })
        .collect();
    let mut members: Vec<Pid> = rows
        .iter()
        .filter(|(pid, _, its)| *its == Some(group) || found.contains(pid))
        .map(|(pid, ..)| *pid)
        .collect();
    let children: Vec<Pid> = rows
        .iter()
        .filter(|(pid, parent, _)| {
            !members.contains(pid) && parent.is_some_and(|parent| members.contains(&parent))
        })
        .map(|(pid, ..)| *pid)
        .collect();
    members.extend(children);
    members
}

/// Processes (other than this one) that still hold open any of `pipes`
/// (resolved `/proc/self/fd/*` targets).
pub fn holders(pipes: &[PathBuf]) -> Vec<u32> {
    let own = std::process::id();
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    all.filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter(|id| *id != own)
        .filter(|id| {
            let open = std::fs::read_dir(format!("/proc/{id}/fd"));
            open.into_iter()
                .flatten()
                .flatten()
                .any(|fd| std::fs::read_link(fd.path()).is_ok_and(|to| pipes.contains(&to)))
        })
        .collect()
}
