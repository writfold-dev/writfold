//! The index's part of one invocation: the located KB, its admitted Git,
//! and the index opened at the observed snapshot. What a reader of it loads
//! and keeps is [`crate::session::Session`], around this.
use crate::error::{KbError, Result};
use crate::index::lens::Unseen;
use crate::index::{self, IndexState, Pin};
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

    /// The KB over the stored index as it is, for a screen (#1654): no
    /// refresh and no write. `None` when there is no index to read.
    pub(crate) fn stored(
        ws: &'a Workspace,
        tool: &'a GitTool,
        now: i64,
        counted: Option<&index::Counted>,
    ) -> Result<Option<Self>> {
        let Some(repo) = &ws.repo else {
            return Ok(None);
        };
        let git = tool.admit()?;
        let Some(opened) = index::stored(ws, repo, &git, counted)? else {
            return Ok(None);
        };
        Self::over(ws, Some(git), opened, now).held()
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

    /// The current text of a KB file (the snapshot the pin names). None for
    /// a Markdown record Git left unmerged: none of it is a record's text.
    pub fn text(&self, path: &str) -> Option<String> {
        let text = writfold_runtime::fs::read_file_to_string(&self.ws.root.join(path)).ok()?;
        let unmerged = path.ends_with(".md") && crate::parse::unmerged(&text).is_some();
        (!unmerged).then_some(text)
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
}
