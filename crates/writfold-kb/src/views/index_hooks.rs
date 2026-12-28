//! Test hooks for `index check` and `index verify` taking a [`crate::Request`].
use crate::emit::Answers as _;
use crate::error::Result;
use crate::verbs::index::{check, verify};

/// `index verify` with `meanwhile` run once the live index is copied and
/// `after_build` once the copy is compared with the rebuild: tests
/// interleave a second writer there (#58). The verb runs nothing there.
pub fn index_verify_with(
    request: &crate::Request,
    meanwhile: &dyn Fn(),
    after_build: &dyn Fn(),
) -> Result<crate::emit::Output> {
    let ws = crate::workspace::discover(request.kb.as_deref(), &request.cwd)?;
    let now = request.now.unwrap_or_else(crate::time::now);
    let tool = match &ws.repo {
        Some(_) => Some(crate::workspace::GitTool::locate()?),
        None => None,
    };
    let session = crate::session::Session::open(&ws, tool.as_ref(), false, now)?;
    let answer = verify(&session, (meanwhile, after_build))?;
    let frame = crate::emit::Frame {
        verb: "index-verify".into(),
        args: Vec::new(),
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}

/// [`index_verify_with`] for `index check`: `meanwhile` runs once the
/// live index is copied and before the KB is observed again.
pub fn index_check_with(
    request: &crate::Request,
    meanwhile: &dyn Fn(),
) -> Result<crate::emit::Output> {
    let ws = crate::workspace::discover(request.kb.as_deref(), &request.cwd)?;
    let now = request.now.unwrap_or_else(crate::time::now);
    let tool = match &ws.repo {
        Some(_) => Some(crate::workspace::GitTool::locate()?),
        None => None,
    };
    let session = crate::session::Session::open(&ws, tool.as_ref(), false, now)?;
    let answer = check(&session, meanwhile)?;
    let frame = crate::emit::Frame {
        verb: "index-check".into(),
        args: Vec::new(),
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}
