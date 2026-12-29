//! Owned Linux subprocess groups shared by native Git readers.
mod error;
mod runner;
mod supervisor;
mod watch;

pub use error::{ProcessError, signal_name};
pub use runner::{
    Tail, TailLimits, Tailed, TailedEnd, run_tailed, run_tailed_input, run_tailed_until,
};
pub(crate) use runner::{check_stop, run};
pub use supervisor::ProcessSupervisor;
pub use watch::Watcher;
use writfold_domain::ByteCount;

/// Spawn a detached background child in its own process group with stdio
/// closed (`/dev/null`), returning its PID immediately without waiting.
pub fn spawn_detached(
    exe: &std::path::Path,
    args: &[&str],
    cwd: &std::path::Path,
) -> std::io::Result<u32> {
    use std::os::unix::process::CommandExt as _;
    use std::process::{Command, Stdio};
    let child = Command::new(exe)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(child.id())
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ProcessLimits {
    stdout: ByteCount,
    stderr: ByteCount,
}

impl ProcessLimits {
    pub(crate) fn new(stdout: ByteCount, stderr: ByteCount) -> Self {
        Self { stdout, stderr }
    }
}
