//! Tracked-file writes (M3): `checkpoint`, `record ticket|decision|link`,
//! `status --set` and `cite make`.
//! Each verb first plans its writes from the index at the current
//! snapshot (validating IDs, vocabularies and
//! targets, refusing conflicts with exit 3), then applies them through
//! the atomic protocol in [`atomic`], then answers from the index at the
//! new snapshot. Files are written in the shapes the KB already uses, so
//! the earlier prototype keeps accepting them. Where the KB says so,
//! each write is committed ([`commit`], #1724); else the work tree is left
//! dirty and committing is the user's (or agent's) step.
pub mod artifact;
pub mod asset;
pub mod atomic;
pub mod cite;
pub mod close;
pub mod close_idle;
pub mod commit;
pub mod conclude;
pub mod decide;
pub mod gated;
pub mod investigation;
pub mod json;
pub mod json_edit;
pub mod lifecycle;
pub mod link;
pub mod observe;
pub mod record;
pub mod reopen;
pub mod run;
pub mod sidecar;
pub mod snapshot;
pub mod span;
pub mod status;

use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, Output};
use crate::error::{KbError, Result};
use crate::index::IndexState;
use crate::index::wait;
use crate::session::Session;
use crate::vocab::row::record_row;
use crate::workspace::{GitTool, Workspace};
use crate::{index::query, place::Place};
use std::path::Path;
use std::sync::Arc;

/// A named point in the write protocol, after which a fault test may stop
/// the process.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Locked,
    TempWritten,
    TempSynced,
    Rechecked,
    Published,
    DirSynced,
    Unlocked,
    /// The steps of a commit, after [`Step::COMMIT`].
    Noted,
    Built,
    Indexed,
    Committed,
}

impl Step {
    pub const ALL: [Step; 7] = [
        Step::Locked,
        Step::TempWritten,
        Step::TempSynced,
        Step::Rechecked,
        Step::Published,
        Step::DirSynced,
        Step::Unlocked,
    ];

    /// The steps of a commit, in order: only a KB that commits reaches
    /// them.
    pub const COMMIT: [Step; 4] = [Step::Noted, Step::Built, Step::Indexed, Step::Committed];

    pub fn name(self) -> &'static str {
        match self {
            Step::Locked => "locked",
            Step::TempWritten => "temp-written",
            Step::TempSynced => "temp-synced",
            Step::Rechecked => "rechecked",
            Step::Published => "published",
            Step::DirSynced => "dir-synced",
            Step::Unlocked => "unlocked",
            Step::Noted => "noted",
            Step::Built => "built",
            Step::Indexed => "indexed",
            Step::Committed => "committed",
        }
    }
}

/// Called after each step; production passes [`no_probe`].
pub type Probe = fn(Step);

pub fn no_probe(_: Step) {}

impl Op {
    /// The file or directory the op writes; a check writes none.
    pub fn path(&self) -> Option<&str> {
        match self {
            Op::Create { path, .. } | Op::Replace { path, .. } | Op::CreateDir { path, .. } => {
                Some(path)
            }
            Op::Check(_) | Op::AbsentPrefix { .. } => None,
        }
    }
}

/// One planned change to the KB, with paths relative to the root.
#[derive(Clone, Debug)]
pub enum Op {
    /// A new file; refused if the path exists.
    Create { path: String, bytes: Vec<u8> },
    /// Replace a file whose current bytes still have this SHA-256 (hex).
    Replace {
        path: String,
        expected: String,
        bytes: Vec<u8>,
    },
    /// A new directory holding these files (a name ending in `/` is an
    /// empty subdirectory), staged and renamed into place.
    CreateDir {
        path: String,
        files: Vec<(String, Vec<u8>)>,
    },
    /// Refuse when the caller's [`Check`] does: run under the write lock,
    /// in its place among the ops, before any byte is written.
    Check(Check),
    /// Refuse when an entry of `dir` starts with `prefix`.
    AbsentPrefix {
        dir: String,
        prefix: String,
        what: String,
    },
}

impl Op {
    /// The path this op writes, when it writes one.
    fn written(&self) -> Option<&str> {
        match self {
            Self::Create { path, .. }
            | Self::Replace { path, .. }
            | Self::CreateDir { path, .. } => Some(path),
            Self::Check(_) | Self::AbsentPrefix { .. } => None,
        }
    }
}

/// What a caller looks at again under the write lock, given the KB root:
/// the protocol runs it and knows nothing of what it reads. A check only
/// reads: every op is checked before any is published, and a check that
/// wrote would be a write outside the protocol. The type cannot hold a
/// closure to that, so whoever makes one does.
#[derive(Clone)]
pub struct Check(Arc<Look>);

type Look = dyn Fn(&Path) -> Result<()> + Send + Sync;

impl Check {
    pub fn new(check: impl Fn(&Path) -> Result<()> + Send + Sync + 'static) -> Self {
        Self(Arc::new(check))
    }

    pub(super) fn run(&self, root: &Path) -> Result<()> {
        (self.0)(root)
    }
}

impl std::fmt::Debug for Check {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.write_str("Check")
    }
}

/// What a write verb will do, and what it shows afterwards.
pub struct Plan {
    pub ops: Vec<Op>,
    /// The record (or run) to show from the index after the write.
    pub show: Option<String>,
    pub notes: Vec<String>,
    /// The run to make current for the seat ([`seat`]).
    pub current: Option<String>,
    pub verb: &'static str,
    pub args: Vec<String>,
}

/// A write verb with its arguments.
#[derive(Clone, Debug)]
pub enum Write {
    Checkpoint(run::Checkpoint),
    /// `checkpoint --from-draft`: confirm a hook's local draft.
    FromDraft(run::FromDraft),
    Ticket(record::Ticket),
    Decision(record::Decision),
    Link(record::Link),
    /// `record asset`: a new asset record (#277).
    Asset(asset::Asset),
    /// `record investigation`: a new, open investigation.
    Investigation(investigation::Investigation),
    SetStatus(status::SetStatus),
    CiteMake(cite::CiteMake),
    /// `observe`: one look at an outside source, in a run.
    Observe(observe::Observe),
    /// `status --set closed --idle AGE` (#246): the idle runs that close clean.
    CloseIdle(close_idle::CloseIdle),
}

impl Workspace {
    /// Carry out a write and remember that it was made: a made write is
    /// exit 0 whatever the index can say of it afterwards (#1720).
    pub fn apply(&self, state: &Path, verb: &str, ops: &[Op], probe: Probe) -> Result<()> {
        commit::apply(self, state, verb, ops, probe)?;
        let paths = ops.iter().filter_map(Op::path).map(str::to_owned);
        self.trace().written.extend(paths);
        Ok(())
    }
}

/// Plan, apply and answer one write.
pub fn execute(
    ws: &Workspace,
    request: &Place,
    probe: crate::write::Probe,
    write: &Write,
    now: i64,
) -> Result<Output> {
    let _one = wait::Writing::begin();
    let tool = GitTool::locate()?;
    if let Write::CiteMake(make) = write {
        return cite::make(ws, &tool, request, make, now);
    }
    if let Write::CloseIdle(c) = write {
        return close_idle::run(ws, request, probe, c, now);
    }
    let Some(repo) = &ws.repo else {
        return Err(KbError::Refused(
            "writes need a KB under Git (this one would be unpinned)".into(),
        ));
    };
    let state = repo.git_dir.join("writfold");
    let plan = {
        let session = Session::open(ws, Some(&tool), false, now)?;
        match write {
            Write::Checkpoint(c) => run::plan(&session, c, &request.cwd)?,
            Write::FromDraft(f) => {
                let checkpoint = run::from_draft(&session, &state, f)?;
                run::plan(&session, &checkpoint, &request.cwd)?
            }
            Write::Ticket(t) => record::ticket(&session, t)?,
            Write::Decision(d) => record::decision(&session, d)?,
            Write::Link(l) => record::link(&session, l)?,
            Write::Asset(a) => asset::plan(&session, a)?,
            Write::Investigation(i) => investigation::plan(&session, i)?,
            Write::SetStatus(s) => status::plan(&session, s, &request.cwd)?,
            Write::Observe(o) => observe::plan(&session, o)?,
            Write::CiteMake(_) | Write::CloseIdle(_) => {
                return Err(KbError::Usage("unreachable".into()));
            }
        }
    };
    ws.apply(&state, plan.verb, &plan.ops, probe)?;
    if let Some(id) = &plan.current {
        crate::workspace::seat::make_current(&state, &ws.seat, id)?;
    }
    let mut notes = plan.notes.clone();
    if let Write::FromDraft(f) = write {
        crate::draft::remove(&state, &f.session)?;
        notes.push(format!("draft {} confirmed and removed", f.session));
    }
    let session = Session::open(ws, Some(&tool), false, now)?;
    // No judgment is asked of these writes: one that was made is exit 0.
    let mut answer = Answer {
        notes,
        expected: (!plan.ops.is_empty()).then_some(true),
        ..Answer::default()
    };
    // An index that is behind would show what the write replaced: the files
    // written are named instead.
    let behind = matches!(session.index, IndexState::Behind(_));
    if let Some(id) = plan.show.as_ref().filter(|_| !behind) {
        match query::record(&session.conn, id)? {
            Some(rec) if rec.kind == "run" => {
                answer.rows.extend(crate::runs::rows(&session, &rec)?)
            }
            Some(rec) => answer.rows.push(record_row(&session, &rec)),
            None => answer
                .notes
                .push(format!("{id} was written but is not in the index")),
        }
    }
    answer.notes.extend(unshown(&session, &plan.ops));
    if !plan.ops.is_empty() {
        answer
            .notes
            .push("written to the work tree; commit it to share it".into());
    }
    let frame = Frame {
        verb: plan.verb.to_owned(),
        args: plan.args,
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}

/// While the index is behind no row can show what was written: the files
/// are named instead.
fn unshown(session: &Session<'_>, ops: &[Op]) -> Vec<String> {
    if !matches!(session.index, IndexState::Behind(_)) {
        return Vec::new();
    }
    let said = |path| format!("wrote {path}; the index is busy and does not show it yet");
    ops.iter().filter_map(Op::written).map(said).collect()
}

/// A new file or directory name for a log entry: `<UTC compact time>-<6
/// hex>`, the hex from the time, the process, `salt` and the clock's
/// nanoseconds, so two clones (or two writers) never pick the same name.
pub fn unique(now: i64, salt: &str) -> String {
    use sha2::{Digest, Sha256};
    let stamp = crate::time::stamp(now);
    let compact: String = stamp.chars().filter(|c| *c != '-' && *c != ':').collect();
    let mut hash = Sha256::new();
    hash.update(format!("{stamp}\0{}\0{salt}", std::process::id()).as_bytes());
    hash.update(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
            .to_le_bytes(),
    );
    let hex = crate::hex::hex(&hash.finalize());
    format!("{compact}-{}", hex.get(..6).unwrap_or(&hex))
}

/// `[a, b]`, the list form of front matter.
pub fn list(items: &[String]) -> String {
    format!("[{}]", items.join(", "))
}

/// Lower case, runs of other characters as one `-`, trimmed; `item` when
/// nothing is left.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-');
    if out.is_empty() {
        "item".into()
    } else {
        out.to_owned()
    }
}

pub use writfold_sources::defs::is_slug;

/// A single-line, non-empty value.
pub fn one_line(flag: &str, text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.contains(['\n', '\r']) {
        return Err(KbError::Usage(format!("{flag} needs one non-empty line")));
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{is_slug, slug};

    #[test]
    fn slugs() {
        assert_eq!(slug("  Fix the Flush, now! "), "fix-the-flush-now");
        assert_eq!(slug("ÉÉ"), "item");
        assert!(is_slug("harbor-api") && !is_slug("Harbor") && !is_slug("a-"));
    }
}
