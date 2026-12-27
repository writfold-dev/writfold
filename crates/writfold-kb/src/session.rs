//! One invocation as kb reads it: the index's session, and what a reader
//! loads on first use and keeps with it.
use crate::error::Result;
use crate::index::lens::Unseen;
use crate::index::session::Session as Read;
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

    /// [`Read::stored`].
    pub(crate) fn stored(
        ws: &'a Workspace,
        tool: &'a GitTool,
        now: i64,
        counted: Option<&crate::index::Counted>,
    ) -> Result<Option<Self>> {
        Ok(Read::stored(ws, tool, now, counted)?.map(Self::around))
    }

    /// [`Read::held`].
    pub fn held(self) -> Result<Option<Self>> {
        Ok(self.read.held()?.map(Self::around))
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

    /// The declarations the passive verdicts read so far could not read:
    /// what is shown from them is incomplete (#68).
    pub(crate) fn verdict_faults(&self) -> &[String] {
        self.view.get().map_or(&[], |view| &view.faults)
    }
}
