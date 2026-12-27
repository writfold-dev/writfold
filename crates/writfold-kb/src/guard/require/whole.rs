//! `sites.whole` (#745, RFC 2026-12-19-sites-whole): the session's marks
//! file read whole and the proved [`writfold_core::census::whole_fact`]
//! over it. Reading the file and the words of the refusal are here; which
//! marks are holes is the census's, and the verdict is the kernel's.
use super::Owed;
use super::saw::Who;
use crate::guard::{census, seen};
use crate::workspace::Workspace;
use std::io::Read as _;
use writfold_core::census::{Session, whole_fact};
use writfold_core::guard::require::Looked;

/// What a session with a hole is told to do.
const NEXT: &str = "next: writfold kb guard selftest, then tell the operator: a new session starts whole (writfold kb checkpoint carries the run)";

pub(super) fn owed(ws: &Workspace, who: &Who) -> Owed {
    let id = crate::workspace::seat::session_id(who.session.as_deref());
    let session = match (&id, who.shell.is_some()) {
        (Some(_), _) => Session::Named,
        (None, true) => Session::Unnamed,
        (None, false) => Session::NoAgent,
    };
    let (looked, text) = id.as_deref().map_or((Looked::No, None), |id| read(ws, id));
    let seen = text
        .as_deref()
        .map(|t| census::read(id.as_deref().unwrap_or(""), t));
    let started = text.as_deref().is_some_and(census::started);
    let holes = seen.as_ref().map_or(0, |s| s.holes.len());
    let (missing, failed) = (
        matches!(looked, Looked::No),
        matches!(looked, Looked::Failed),
    );
    let fact = whole_fact(session, looked, started, holes);
    let why = match (session, (missing, failed)) {
        (Session::NoAgent, _) => {
            "no agent session here (no session, no host marker); not asked".to_owned()
        }
        (Session::Unnamed, _) => format!(
            "no session: the session-start site did not run here ({}, no session named); {NEXT}",
            who.shell.as_deref().unwrap_or_default()
        ),
        (_, (true, _)) => {
            format!("this session left no mark: the session-start site did not run; {NEXT}")
        }
        (_, (_, true)) => "the session's marks could not be read whole".to_owned(),
        (_, _) if !started => {
            format!("this session is not whole: the session-start site left no mark; {NEXT}")
        }
        (_, _) => {
            let list = seen.map(|s| s.holes.join(", ")).unwrap_or_default();
            format!("this session is not whole: no mark for {list}; {NEXT}")
        }
    };
    Owed::of(fact, why)
}

/// The marks file's text; `No` when the session left none, `Failed` when it
/// cannot be read, is cut, or has a torn line.
fn read(ws: &Workspace, id: &str) -> (Looked, Option<String>) {
    let Some(path) = seen::path(ws, id) else {
        return (Looked::Failed, None);
    };
    let file = match crate::files::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Looked::No, None),
        Err(_) => return (Looked::Failed, None),
    };
    let mut text = String::new();
    let got = file.take(census::LIMIT + 1).read_to_string(&mut text);
    let whole = got.is_ok()
        && u64::try_from(text.len()).is_ok_and(|n| n <= census::LIMIT)
        && !census::torn(&text);
    match whole {
        true => (Looked::Read, Some(text)),
        false => (Looked::Failed, None),
    }
}
