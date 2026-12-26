//! A group this process started is ended when this process is gone without
//! having ended it (#1546): `SIGKILL`, a crash, the memory killer. A small
//! shell in a group of its own reads a pipe only this process writes to;
//! the pipe closes when the process does, and the shell ends the group as a
//! stop does: TERM, so that Git removes its lock files and a command can
//! clean up, then KILL for what is left. A sandbox whose wrapper is in that
//! group goes with it. A process killed between the command's start and its
//! watcher's leaves the command running.
use rustix::process::Pid;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

/// `$1` is the group, `$2` the looks, 50 ms apart, before the KILL, which is
/// sent only to a group the last look still found. With no `sleep` on `PATH`
/// the KILL follows at once: the time to clean up is lost, nothing outlives.
const WATCH: &str = r#"read -r _
kill -s TERM -- "-$1" || exit 0
n=0
while [ "$n" -lt "$2" ] && kill -s 0 -- "-$1"; do sleep 0.05; n=$((n + 1)); done
kill -s 0 -- "-$1" && kill -s KILL -- "-$1""#;

/// Watches one group until dropped. Drop it before the group's leader is
/// reaped, so the number it holds is still that group's.
pub struct Watcher(Child);

impl Watcher {
    pub fn over(group: Pid) -> io::Result<Self> {
        Command::new("/bin/sh")
            .args(["-c", WATCH, "sh"])
            .arg(group.as_raw_nonzero().to_string())
            .arg((super::runner::tailed::STOPPING.as_millis() / 50).to_string())
            .current_dir("/")
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(Watcher)
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // Killed before `wait`, which closes the pipe the shell reads. One
        // that has ended already cannot be signalled, and that is the goal.
        #[expect(clippy::let_underscore_must_use, reason = "it may have ended")]
        let _ = self.0.kill();
        #[expect(clippy::let_underscore_must_use, reason = "it may be reaped")]
        let _ = self.0.wait();
    }
}
