//! One invocation: the located KB, its admitted Git, and the index opened
//! at the observed snapshot.
use crate::emit::{self, Answer, Frame, Output, Scope};
use crate::error::{KbError, Result};
use crate::index::{self, IndexState, Pin, query};
use crate::workspace::{GitTool, Workspace};
use rusqlite::Connection;
use std::path::PathBuf;
use writfold_runtime::git::GitExecutable;

pub struct Session<'a> {
    pub ws: &'a Workspace,
    pub git: Option<GitExecutable<'a>>,
    pub conn: Connection,
    pub pin: Pin,
    pub index: IndexState,
    pub file: Option<PathBuf>,
    /// The work tree whose index this session's opening took over (#1357).
    pub taken: Option<PathBuf>,
    /// The commit an `--at` answer is as of (#43); `None` for today's KB.
    pub at: Option<String>,
    /// The repository and commit an `--at` answer reads history from
    /// (#31); `None` for today's KB, which reads it from `HEAD`.
    pub origin: Option<(crate::workspace::Repo, String)>,
    /// Seconds since the epoch, for `ttl` checks.
    pub now: i64,
    /// What readers show for a citation, loaded on first use (#35).
    view: std::cell::OnceCell<crate::stale::effective::View>,
    /// The KB's vocabulary, read on first use; `None` when none is
    /// declared (one `stat` of `.writfold/vocabulary`).
    vocab: std::cell::OnceCell<Option<crate::vocab::Vocabulary>>,
    /// The asset and relationship records as one typed snapshot (#357),
    /// read on first use: what `vocab check`, `find --where` and every
    /// row's `vocab=` flag read alike.
    snapshot: std::cell::OnceCell<crate::vocab::snapshot::Snapshot>,
}

impl<'a> Session<'a> {
    /// Admit Git (when the KB is under Git) and open the index, rebuilding
    /// it when the snapshot moved or `rebuild` is set.
    pub fn open(
        ws: &'a Workspace,
        tool: Option<&'a GitTool>,
        rebuild: bool,
        now: i64,
    ) -> Result<Self> {
        let git = match (&ws.repo, tool) {
            (Some(_), Some(tool)) => Some(tool.admit()?),
            (Some(_), None) => {
                return Err(KbError::Usage(
                    "the KB is under Git but no git executable was supplied".into(),
                ));
            }
            (None, _) => None,
        };
        let opened = index::open(ws, git.as_ref(), rebuild)?;
        Ok(Self {
            ws,
            git,
            conn: opened.conn,
            pin: opened.pin,
            index: opened.state,
            file: opened.file,
            taken: opened.taken,
            at: None,
            origin: None,
            now,
            view: std::cell::OnceCell::new(),
            vocab: std::cell::OnceCell::new(),
            snapshot: std::cell::OnceCell::new(),
        })
    }

    /// A refresh can replace the shared index's facts in place after open.
    /// Read its pin first in one deferred transaction, keeping that snapshot
    /// through the last query (including the trailer), not for the session.
    pub(crate) fn pinned_answer(&self, read: impl FnOnce() -> Result<Answer>) -> Result<Answer> {
        // Non-Git and --at indexes are private in-memory builds without a stored pin.
        if self.file.is_none() {
            return read();
        }
        let tx = self.conn.unchecked_transaction()?;
        let pin_matches = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM meta WHERE key = 'pin' AND value = ?1)",
            [&self.pin.digest],
            |row| row.get::<_, bool>(0),
        );
        // A busy index is said as one, not as a pin that moved.
        let pin_matches = match pin_matches {
            Err(error) if index::busy::is_busy(&error) => return Err(error.into()),
            other => other,
        };
        if !matches!(pin_matches, Ok(true)) {
            return Ok(Answer {
                partial: true,
                unknown: Some("index-pin-unavailable"),
                notes: vec![
                    "the index pin changed or could not be verified; retry the command".into(),
                ],
                pinned_scope: Some((0, 0, 0)),
                ..Answer::default()
            });
        }
        let mut answer = read()?;
        answer.pinned_scope = Some(query::scope(&tx)?);
        tx.commit()?;
        Ok(answer)
    }

    /// The vocabulary the KB declares, or `None` (nothing is judged).
    pub fn vocabulary(&self) -> Option<&crate::vocab::Vocabulary> {
        self.vocab
            .get_or_init(|| crate::vocab::load(&self.ws.root))
            .as_ref()
    }

    /// The typed snapshot of the asset and relationship records at this
    /// session's index (#357).
    pub fn snapshot(&self) -> &crate::vocab::snapshot::Snapshot {
        self.snapshot
            .get_or_init(|| crate::vocab::snapshot::Snapshot::load(&self.conn, &self.index))
    }

    /// The verdict a reader shows for `cite`, as the gates see it
    /// ([`crate::stale::effective`]); `None` when nothing observed it.
    pub fn shown(
        &self,
        cite: &crate::stale::Cite,
    ) -> Result<Option<crate::stale::effective::Shown>> {
        // Law A as of a commit (`Calculus.asOf_elsewhere_unknown`, #43): a
        // verdict is shown only when judged at the commit asked about. The
        // cached checks and the committed receipts were judged against
        // other snapshots, so an `--at` answer shows none.
        if self.at.is_some() {
            return Ok(None);
        }
        let view = (self.view).get_or_init(|| crate::stale::effective::View::load(&self.ws.root));
        view.shown(&self.conn, self.now, cite)
    }

    /// Whether the passive verdicts read so far used incomplete declarations.
    pub(crate) fn verdict_faulted(&self) -> bool {
        self.view.get().is_some_and(|view| !view.faults.is_empty())
    }

    /// The current text of a KB file (the snapshot the pin names).
    pub fn text(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.ws.root.join(path)).ok()
    }

    /// Lines `first..=last` (one-based) of a KB file.
    pub fn lines(&self, path: &str, first: u32, last: u32) -> Vec<String> {
        let skip = usize::try_from(first.saturating_sub(1)).unwrap_or(usize::MAX);
        let take = usize::try_from(last.saturating_sub(first).saturating_add(1)).unwrap_or(0);
        self.text(path)
            .map(|text| {
                text.lines()
                    .skip(skip)
                    .take(take)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Page and render an answer against this snapshot.
    pub fn emit(&self, answer: &Answer, frame: &Frame) -> Result<Output> {
        // An answer that read verdicts through a view with an unreadable
        // declaration says so and is partial (#68).
        let faulted;
        let answer = match self.view.get().filter(|v| !v.faults.is_empty()) {
            None => answer,
            Some(view) => {
                let mut copy = answer.clone();
                copy.partial = true;
                copy.notes.extend(view.faults.iter().cloned());
                faulted = copy;
                &faulted
            }
        };
        let (examined, total, unreadable) = match answer.pinned_scope {
            Some(scope) => scope,
            None => query::scope(&self.conn)?,
        };
        let scope = Scope {
            pin: &self.pin,
            index: self.index,
            examined,
            total,
            unreadable,
        };
        emit::emit(answer, frame, &scope)
    }
}
