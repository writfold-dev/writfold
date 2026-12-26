//! One invocation as kb reads it: the index's session, and what a reader
//! loads on first use and keeps with it.
use crate::emit::{self, Answer, Frame, Output, Scope};
use crate::error::Result;
use crate::index::lens::Unseen;
use crate::index::session::Session as Read;
use crate::index::{self, query};
use crate::workspace::{GitTool, Workspace};
use std::ops::{Deref, DerefMut};

pub struct Session<'a> {
    read: Read<'a>,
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

impl<'a> Deref for Session<'a> {
    type Target = Read<'a>;

    fn deref(&self) -> &Read<'a> {
        &self.read
    }
}

impl DerefMut for Session<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.read
    }
}

impl<'a> Session<'a> {
    fn around(read: Read<'a>) -> Self {
        Self {
            read,
            view: std::cell::OnceCell::new(),
            vocab: std::cell::OnceCell::new(),
            snapshot: std::cell::OnceCell::new(),
        }
    }

    /// [`Read::open`].
    pub fn open(
        ws: &'a Workspace,
        tool: Option<&'a GitTool>,
        rebuild: bool,
        now: i64,
    ) -> Result<Self> {
        Read::open(ws, tool, rebuild, now).map(Self::around)
    }

    /// [`Read::through_view`].
    pub fn through_view(
        ws: &'a Workspace,
        tool: &'a GitTool,
        now: i64,
        listed: bool,
    ) -> std::result::Result<Self, Unseen> {
        Read::through_view(ws, tool, now, listed).map(Self::around)
    }

    /// [`Read::for_decision`].
    pub fn for_decision(ws: &'a Workspace, tool: &'a GitTool, now: i64) -> Result<Self> {
        Read::for_decision(ws, tool, now).map(Self::around)
    }

    /// [`Read::held`].
    pub fn held(self) -> Result<Option<Self>> {
        Ok(self.read.held()?.map(Self::around))
    }

    /// A refresh can replace the shared index's facts in place after open.
    /// Read its pin first in one deferred transaction, keeping that snapshot
    /// through the last query (including the trailer), not for the session.
    pub(crate) fn pinned_answer(&self, read: impl FnOnce() -> Result<Answer>) -> Result<Answer> {
        // Non-Git and --at indexes are private in-memory builds without a stored pin.
        // A session that holds its read transaction has checked its pin in it.
        if self.file.is_none() || !self.conn.is_autocommit() {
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
