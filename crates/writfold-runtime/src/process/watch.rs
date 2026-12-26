//! A group this process started is killed when this process is gone without
//! having ended it (#1546): `SIGKILL`, a crash, the memory killer. A small
//! shell in a group of its own reads a pipe only this process writes to;
//! the pipe closes when the process does, and the shell kills the group.
//! A sandbox whose wrapper is in that group goes with it.
use rustix::process::Pid;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

const WATCH: &str = r#"read -r _; kill -s KILL -- "-$1""#;

/// Watches one group until dropped. Drop it before the group's leader is
/// reaped, so the number it holds is still that group's.
pub struct Watcher(Child);

impl Watcher {
    pub fn over(group: Pid) -> io::Result<Self> {
        Command::new("/bin/sh")
            .args(["-c", WATCH, "sh"])
            .arg(group.as_raw_nonzero().to_string())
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
