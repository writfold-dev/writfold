use writfold_runtime::fs::FsError;
use writfold_runtime::git::GitError;
use writfold_runtime::process::ProcessError;

/// Why a KB verb could not answer. `Refused` (exit 3) is a typed refusal the
/// caller can act on; every other variant is an error (exit 1).
#[derive(Debug, thiserror::Error)]
pub enum KbError {
    #[error("{0}")]
    Usage(String),
    /// A usage fault a host that writes the author itself acts on: it asks
    /// again without `--by` (#1714).
    #[error("--by goes with --note")]
    ByWithoutNote,
    #[error("refused: {0}")]
    Refused(String),
    /// A committing KB refused bytes that look like a secret (#1824): exit 2.
    #[error("refused: {0}")]
    Secret(String),
    #[error("{0}")]
    NoKb(String),
    /// A file a person or an agent wrote does not parse or check: every
    /// fault, with the text it was found in. Shown as the first fault's
    /// compact line; the application renders the whole report.
    #[error("refused: {}", writfold_sources::defs::why(.0))]
    Definition(Box<writfold_sources::diag::Report>),
    #[error("refused: {0}")]
    Cursor(#[from] crate::cursor::CursorError),
    #[error("filesystem: {0}")]
    Io(#[from] std::io::Error),
    #[error("index: {0}")]
    Sqlite(rusqlite::Error),
    /// A check, verify or rebuild ran out of space ([`crate::index`]): where.
    #[error(
        "index: database or disk is full in {0}. Free space there and run the command again; \
         the index was left as it is"
    )]
    Full(String),
    /// Another process's write outlasted the wait ([`crate::index::busy`]).
    #[error(
        "index: busy: another process is writing it, and {} ms of waiting did not see the end. \
         The index was left as it is. Run the command again; if it stays busy, look for a \
         writfold process that does not finish",
        .0.as_millis()
    )]
    Busy(std::time::Duration),
    /// Another process's build of the index outlasted the wait
    /// ([`crate::index::lock`]): who builds, and how long this one waited.
    #[error(
        "index: being built by another process: {holder}, and {} of waiting did not see the \
         end. Run the command again; it uses the index once that one is done",
        crate::time::span(*.waited)
    )]
    Building {
        holder: String,
        waited: std::time::Duration,
    },
    /// A hook found no index it can read. A hook builds none: a build can
    /// take longer than a hook may. `again` when there is an index and it
    /// has to be built again: this version cannot read it, or a refresh
    /// cannot bring it to the KB's state.
    #[error(
        "index: {}, and a hook builds none: `writfold kb brief` {}",
        if *again { "the one there is has to be built again" } else { "there is none yet for this version" },
        takes.map_or_else(|| "builds it".to_owned(), takes_over)
    )]
    NoIndex {
        again: bool,
        /// The bytes of another work tree's index that the command would
        /// take over instead of building (#1357).
        takes: Option<u64>,
    },
    /// A hook of the guard did not get the index up to date in its time
    /// (#1272): `changed` files differ from it, and `kept` says what kept
    /// it behind. Nothing was stored. A command answers from such an
    /// index and says so; a rule of the guard must not decide from it.
    #[error(
        "index: {changed} files behind the KB, {}: `writfold kb brief` brings it up to date",
        .kept.said()
    )]
    FarBehind { changed: usize, kept: KeptBehind },
    #[error("git: {0}")]
    Git(#[from] GitError),
    #[error("git: {0}")]
    Process(#[from] ProcessError),
    #[error("git: {0}")]
    Fs(#[from] FsError),
    #[error("index: {0}")]
    Mismatch(String),
    #[error("limit: {0}")]
    Quantity(#[from] writfold_domain::QuantityError),
}

/// What kept the index behind the KB for all of a hook's time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeptBehind {
    /// The refresh itself: too many files changed.
    Slow,
    /// The changed files have more references than a hook derives.
    Many,
    /// Another process, which was writing the index.
    Busy,
    /// The KB, which changed again during each refresh.
    Moving,
}

impl KeptBehind {
    /// The words after `N files behind`.
    pub fn said(self) -> &'static str {
        match self {
            Self::Slow => "more than a hook brings up to date in its time",
            Self::Many => "with more references in the changed files than a hook derives",
            Self::Busy => "and another process was writing the index for all of the hook's time",
            Self::Moving => "and the KB changed again during each refresh the hook had time for",
        }
    }
}

impl From<writfold_sources::CodecError> for KbError {
    fn from(e: writfold_sources::CodecError) -> Self {
        Self::Usage(e.message().to_owned())
    }
}

impl KbError {
    /// 3 for a refusal, 2 for a secret refusal (#1824), 1 for anything else.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Refused(_) | Self::Cursor(_) | Self::Definition(_) => 3,
            Self::Secret(_) => 2,
            _ => 1,
        }
    }
}

pub type Result<T> = std::result::Result<T, KbError>;

/// The bytes a takeover handles in a second, roughly: what its time is
/// told from.
const BYTES_PER_SECOND: u64 = 100 * 1000 * 1000;

/// What a takeover of an index of `bytes` does and how long it takes, as
/// the words after `writfold kb brief` or "that command".
pub fn takes_over(bytes: u64) -> String {
    format!(
        "takes over another work tree's index ({} MB) instead of building one, in about {} s",
        bytes / 1_000_000,
        bytes.div_ceil(BYTES_PER_SECOND).max(1)
    )
}
