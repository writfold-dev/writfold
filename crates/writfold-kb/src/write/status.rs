//! Request type for `status <id> --set STATE`; executed by
//! [`crate::govern::status`].
use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct SetStatus {
    pub target: String,
    pub state: String,
    pub by: Option<String>,
    pub superseded_by: Option<String>,
    pub note: Option<String>,
    /// `--set applied`: `<repo>@<sha>` of the commit that landed it.
    pub commit: Option<String>,
    /// `--set verified`: a gate receipt of the run, or `gate:<id>`.
    pub evidence: Option<String>,
    /// `--set verified`: the run whose receipts count (else the current run).
    pub run: Option<String>,
    /// `--set verified`: the subject repository (else the working directory).
    pub repo: Option<PathBuf>,
    /// `--set closed --incomplete --note TEXT` (#245): the way past a run
    /// policy's `close_requires`, on the record.
    pub incomplete: bool,
}
