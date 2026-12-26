//! One invocation: the located KB, its admitted Git, and the index opened
//! at the observed snapshot.
use crate::emit::{self, Answer, Frame, Output, Scope};
use crate::error::{KbError, Result};
use crate::index::lens::Unseen;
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
        Ok(Self::over(ws, git, opened, now))
    }

    /// A session over an index that is open.
    fn over(
        ws: &'a Workspace,
        git: Option<GitExecutable<'a>>,
        opened: index::Opened,
        now: i64,
    ) -> Self {
        Self {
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
        }
    }

    /// A session for one decision of the guard's rules that reads the
    /// stored index behind a view of the KB as this hook observes it
    /// ([`index::lens`], #1285): no write lock is taken and nothing is
    /// stored. The view is put in place inside the read transaction in which
    /// the stored pin is read again, so the facts of the decision are of
    /// one state as in [`Self::for_decision`]. When there is no
    /// such view, why ([`Unseen`], #1441); the caller then opens the
    /// index as before. Only the tables the view covers can be read
    /// through it, so `listed` says whether every fact the decision
    /// reads was tested through it.
    pub fn through_view(
        ws: &'a Workspace,
        tool: &'a GitTool,
        now: i64,
        listed: bool,
    ) -> std::result::Result<Self, Unseen> {
        if ws.repo.is_none() {
            return Err(Unseen::Unasked);
        }
        let git = (tool.admit()).map_err(|error| Unseen::Failed(error.to_string()))?;
        let opened = index::lens::open(ws, &git, (listed, index::lens::BYTES), &|_| Ok(()))?;
        Ok(Self::over(ws, Some(git), opened, now))
    }

    /// Open the KB for one decision of the guard (#1272): the facts of
    /// the decision are all read in one read transaction, begun here and
    /// held for as long as the session lives, in which the index has the
    /// pin that the opening accepted. So no rule reads two states of the
    /// index, and none reads a state that was not checked: another
    /// process's refresh can commit between two reads of a session that
    /// holds no transaction, and between the opening and the first read.
    ///
    /// An index that was written again between its opening and this
    /// transaction is opened again: by a hook until its time for work is
    /// over, by a command three times.
    pub fn for_decision(ws: &'a Workspace, tool: &'a GitTool, now: i64) -> Result<Self> {
        let mut busy = None;
        for tries in 1_usize.. {
            match Self::open(ws, Some(tool), false, now)?.held() {
                Ok(Some(session)) => return Ok(session),
                Ok(None) => {}
                Err(error @ KbError::Busy(_)) => busy = Some(error),
                Err(error) => return Err(error),
            }
            let over = match index::wait::work_left() {
                Some(left) => left.is_zero(),
                None => tries >= 3,
            };
            if over {
                break;
            }
        }
        Err(busy.unwrap_or_else(|| {
            KbError::Refused(
                "the index was written again each time it was opened; run the command again".into(),
            )
        }))
    }

    /// Begin the read transaction of [`Self::for_decision`]: `None` when
    /// the index no longer has the pin this session was opened at.
    pub fn held(self) -> Result<Option<Self>> {
        // Non-Git and --at indexes are private in-memory builds.
        if self.file.is_none() {
            return Ok(Some(self));
        }
        self.conn.execute_batch("BEGIN")?;
        let same: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM meta WHERE key = 'pin' AND value = ?1)",
            [&self.pin.digest],
            |row| row.get(0),
        )?;
        Ok(same.then_some(self))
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

    /// The current text of a KB file (the snapshot the pin names).
    pub fn text(&self, path: &str) -> Option<String> {
        writfold_runtime::fs::read_file_to_string(&self.ws.root.join(path)).ok()
    }

    /// The text of a KB file a write adds to: none when there is no file. One
    /// that is there and cannot be read is said, not taken for absent.
    pub fn to_add_to(&self, path: &str) -> Result<Option<String>> {
        match crate::files::text(self.ws.root.join(path)) {
            Ok(text) => Ok(Some(text)),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(why) => Err(KbError::Refused(format!("{path} cannot be read: {why}"))),
        }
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
