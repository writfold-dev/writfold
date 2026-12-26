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
