//! The processes of one command (#1206): its own process group, watched,
//! and killed whole. The same way as a command left running (#989): the
//! group and its watcher are that module's, to be taken from here by it.
//!
//! A process is the call's when it is in the call's group or descends from
//! one that is. Nothing is looked for by its name.
use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, kill_process, kill_process_group, waitid,
};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

/// How long the output is waited for once the command is gone, when
/// something it left holds a pipe open.
pub const PATIENCE: Duration = Duration::from_secs(2);

/// Watches this process: its write end closes when this process is gone,
/// and then the watcher kills the group it is in. The command replaces the
/// shell, so the group and its leader are the command's.
const WATCHED: &str = r#"exec 3<&0 </dev/null
(read -r _ <&3; kill -KILL 0) >/dev/null 2>&1 &
exec "$@" 3<&-"#;

/// `inner` (its program, arguments, directory and variables) under the
/// watcher, in a group of its own, its output piped. Its standard input is
/// the watcher's: hold it until the command is over.
pub fn watched(inner: &Command) -> Command {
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
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Whether the leader has exited. It is not reaped, so its group's number
/// cannot be another's yet.
pub fn over(group: Pid) -> bool {
    let flags = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    waitid(WaitId::Pid(group), flags).is_ok_and(|status| status.is_some())
}

/// Kill the group and whatever descends from it, a child that made a group
/// of its own too. They are stopped first, so that none is handed to
/// another parent while the rest are looked for. The leader must not have
/// been reaped.
pub fn kill(group: Pid) {
    signal_group(group, Signal::STOP);
    let mut found = Vec::new();
    // Each round finds what was started before its parent stopped.
    for _ in 0..8 {
        let new: Vec<Pid> = (family(group, &found).into_iter())
            .filter(|pid| !found.contains(pid))
            .collect();
        if new.is_empty() {
            break;
        }
        for pid in new {
            signal(pid, Signal::STOP);
            found.push(pid);
        }
    }
    signal_group(group, Signal::KILL);
    for pid in found {
        signal(pid, Signal::KILL);
    }
}

/// A process that already ended cannot be signalled, and that is the goal.
fn signal(pid: Pid, what: Signal) {
    #[expect(clippy::let_underscore_must_use, reason = "it may have ended")]
    let _ = kill_process(pid, what);
}

fn signal_group(group: Pid, what: Signal) {
    #[expect(clippy::let_underscore_must_use, reason = "it may have no member left")]
    let _ = kill_process_group(group, what);
}

/// A process's number: a dying one's parent and group read as -1.
fn numbered(raw: i32) -> Option<Pid> {
    Pid::from_raw(raw.max(0))
}

/// The processes of `group`, and the children of those and of `found`.
fn family(group: Pid, found: &[Pid]) -> Vec<Pid> {
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let rows: Vec<(Pid, Option<Pid>, Option<Pid>)> = all
        .filter_map(|entry| {
            let id = entry.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
            // After the name, which may hold anything: state, parent, group.
            let mut words = stat.rsplit_once(')')?.1.split_whitespace().skip(1);
            let mut next = || words.next()?.parse().ok().and_then(numbered);
            Some((numbered(id)?, next(), next()))
        })
        .collect();
    let mut family: Vec<Pid> = (rows.iter())
        .filter(|(pid, _, its)| *its == Some(group) || found.contains(pid))
        .map(|(pid, ..)| *pid)
        .collect();
    let children: Vec<Pid> = (rows.iter())
        .filter(|(pid, parent, _)| {
            !family.contains(pid) && parent.is_some_and(|parent| family.contains(&parent))
        })
        .map(|(pid, ..)| *pid)
        .collect();
    family.extend(children);
    family
}

/// The processes that still hold the reading end's other side: what to
/// name when a pipe did not end. `pipes` are this process's own.
pub fn holders(pipes: &[std::path::PathBuf]) -> Vec<u32> {
    let own = std::process::id();
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    all.filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter(|id| *id != own)
        .filter(|id| {
            let open = std::fs::read_dir(format!("/proc/{id}/fd"));
            (open.into_iter().flatten().flatten())
                .any(|fd| std::fs::read_link(fd.path()).is_ok_and(|to| pipes.contains(&to)))
        })
        .collect()
}
