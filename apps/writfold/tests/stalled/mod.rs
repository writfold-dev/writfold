//! A pipe Git waits to open for ever, which the test ends itself (#1272).
//!
//! The hook starts Git in a process group of its own. A hook that exits or
//! is killed while Git waits leaves Git behind, and ending the test's own
//! group does not reach it. So the pipe is opened for writing instead,
//! which lets every Git that waits on it read its end and exit: when the
//! guard is dropped, and by a watcher of its own when the run was stopped
//! and nothing was dropped.
use crate::own_home;
use rustix::fs::{Mode, OFlags};
use rustix::process::{Pid, Signal, kill_process_group};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// Closes what the test's runner left open (a lock's descriptor), then
/// becomes the program named after the script.
const CLOSED: &str = "exec 3>&- 4>&- 5>&- 6>&- 7>&- 8>&- 9>&-; exec \"$0\" \"$@\"";

/// The watcher: after `$0` seconds, open the pipe `$1` if it is still one.
const WATCH: &str = "sleep \"$0\"; [ -p \"$1\" ] && exec timeout 5 sh -c ': >\"$0\"' \"$1\"";

/// `program`, started without the descriptors 3 to 9.
pub fn closed(program: &str) -> Command {
    let mut command = own_home::command("sh");
    command.args(["-c", CLOSED, program]);
    command
}

/// A pipe nobody writes, until this is dropped or its `life` is over.
pub struct Stalled {
    pipe: PathBuf,
    watcher: Child,
}

impl Stalled {
    pub fn new(at: &Path, life: Duration) -> Result<Self, Box<dyn std::error::Error>> {
        let made = own_home::command("mkfifo").arg(at).status()?;
        if !made.success() {
            return Err("mkfifo failed".into());
        }
        let watcher = closed("sh")
            .args(["-c", WATCH, &life.as_secs().to_string()])
            .arg(at)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            pipe: at.to_path_buf(),
            watcher,
        })
    }
}

impl Drop for Stalled {
    fn drop(&mut self) {
        // Refused when nobody waits on the pipe, and then nothing is left.
        drop(rustix::fs::open(
            &self.pipe,
            OFlags::WRONLY | OFlags::NONBLOCK,
            Mode::empty(),
        ));
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best effort: the watcher may be over already"
        )]
        let _ = kill_process_group(Pid::from_child(&self.watcher), Signal::KILL);
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best effort: it is only reaped"
        )]
        let _ = self.watcher.wait();
    }
}
