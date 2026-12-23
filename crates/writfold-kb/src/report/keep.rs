//! Keeping a draft: redacted, stored, counted. The verb and the harness's
//! tool both come through here; nothing here sends.
use super::record::Record;
use super::store::Drafts;
use super::verb::{CAP, Draft, made};
use super::{known, settings};
use crate::error::{KbError, Result};
use crate::proposal;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use std::path::Path;
use writfold_core::native::report::State;

/// What keeping a draft came to.
#[derive(Clone, Debug)]
pub struct Kept {
    pub record: Record,
    /// A new draft, not another sighting of one.
    pub fresh: bool,
}

/// Redacts `draft` and stores it, or counts a sighting of its fault. Nothing
/// is sent. `cwd` is where the session works, for what redaction knows.
pub fn keep(
    session: &Session<'_>,
    cwd: &Path,
    drafts: &Drafts,
    draft: &Draft,
    now: i64,
) -> Result<Kept> {
    settings::drafting_allowed(&session.ws.root)?;
    let mut known = known::gather(session, cwd, draft.home.as_deref())?;
    known.names.extend(draft.login.clone());
    known.home.clone_from(&draft.home);
    known.secrets.clone_from(&draft.secrets);
    let new = made(draft, &known, now)?;
    let _held = drafts.lock()?;
    if let Some(mut old) = drafts.load(&new.id)? {
        old.seen.extend(new.seen);
        drafts.save(&old)?;
        return Ok(Kept {
            record: old,
            fresh: false,
        });
    }
    let label = draft.session.as_deref();
    let made = (drafts.all().iter())
        // What the host drafted is not the model's five.
        .filter(|r| r.by == "agent")
        .filter(|r| r.seen.first().and_then(|s| s.session.as_deref()) == label)
        .count();
    if made >= CAP {
        return Err(KbError::Refused(format!(
            "this session has drafted {CAP} reports, the most it may; tell the operator, who reads them with `writfold kb reports`"
        )));
    }
    drafts.save(&new)?;
    Ok(Kept {
        record: new,
        fresh: true,
    })
}

/// [`keep`] for a caller that has only the KB's place: the harness's tool.
pub fn keep_in(kb: &Path, cwd: &Path, draft: &Draft, now: i64) -> Result<Kept> {
    let ws = crate::workspace::discover(Some(kb), cwd)?;
    let tool = GitTool::locate()?;
    let session = Session::open(&ws, Some(&tool), false, now)?;
    keep(&session, cwd, &drafts_of(&ws)?, draft, now)
}

/// How many drafts of this KB wait for the operator; none where there are no
/// drafts or they cannot be read.
#[must_use]
pub fn waiting(kb: &Path, cwd: &Path) -> usize {
    let drafts = crate::workspace::discover(Some(kb), cwd).and_then(|ws| drafts_of(&ws));
    drafts.map_or(0, |drafts| {
        let all = drafts.all().into_iter();
        all.filter(|r| matches!(r.state, State::Draft)).count()
    })
}

/// The drafts of the KB at `kb`, for the harness's list and box.
pub fn drafts_at(kb: &Path, cwd: &Path) -> Result<Drafts> {
    drafts_of(&crate::workspace::discover(Some(kb), cwd)?)
}

pub(super) fn drafts_of(ws: &Workspace) -> Result<Drafts> {
    let state = proposal::state_of(ws).ok_or_else(|| {
        KbError::Refused(
            "reports need a KB under Git (the drafts live in its Git directory)".into(),
        )
    })?;
    Ok(Drafts::new(&state))
}
