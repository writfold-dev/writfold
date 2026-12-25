use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProcessError {
    #[error("native process IO failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("unsupported process supervision profile: {0}")]
    UnsupportedProfile(&'static str),
    #[error("native process stdin closed")]
    ClosedStdin,
    #[error("native process {stream} byte budget exceeded (limit {limit})")]
    Budget { stream: &'static str, limit: u64 },
    #[error("native process total deadline elapsed")]
    Deadline,
    #[error("native process operation cancelled")]
    Cancelled,
    #[error("native process failed (status {status:?}); bounded stderr: {stderr:?}")]
    Command {
        status: Option<i32>,
        stderr: Vec<u8>,
    },
    /// The child was ended by a signal that this process did not send:
    /// one it stops itself (a deadline, a cancellation, a byte budget) is
    /// reported as that (#1442).
    #[error(
        "native process ended by signal {signal} ({}); bounded stderr: {stderr:?}",
        signal_name(*signal)
    )]
    Signaled { signal: i32, stderr: Vec<u8> },
    #[error("native process child cleanup failed: {0}")]
    Cleanup(std::io::Error),
}

/// The name of a Linux signal by its number, for a message.
pub fn signal_name(signal: i32) -> &'static str {
    match signal {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        4 => "SIGILL",
        6 => "SIGABRT",
        7 => "SIGBUS",
        8 => "SIGFPE",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        13 => "SIGPIPE",
        14 => "SIGALRM",
        15 => "SIGTERM",
        24 => "SIGXCPU",
        25 => "SIGXFSZ",
        31 => "SIGSYS",
        _ => "a signal without a name here",
    }
}

impl From<rustix::io::Errno> for ProcessError {
    fn from(value: rustix::io::Errno) -> Self {
        Self::Io(value.into())
    }
}
