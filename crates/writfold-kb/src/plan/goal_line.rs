//! The place of the run's plan as a goal's note carries it (#1650): what
//! `kb resume` prints in its plan line, in one row, read from the plan's
//! files at the moment it is asked for.
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use std::path::Path;

/// `plan: step 3/7, change#1/implement, owes: quality [open]`, and the
/// plan's own next command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Place {
    pub line: String,
    pub next: Option<String>,
}

/// `resume`'s plan row of `id` and `text` as one line.
pub fn line(id: &str, text: &str) -> String {
    match text.match_indices(' ').nth(1) {
        Some((at, _)) if text.starts_with("step ") => {
            let (step, rest) = text.split_at(at);
            format!("plan: {step}, {id},{rest}")
        }
        _ => format!("plan: {id}, {text}"),
    }
}

/// The place of the plan of the run `run`, or of the run current in `cwd`;
/// `None` when there is no run, no plan, or nothing could be read.
pub fn read(ws: &Workspace, cwd: &Path, run: Option<&str>, now: i64) -> Option<Place> {
    let tool = GitTool::locate().ok()?;
    let session = Session::open(ws, Some(&tool), false, now).ok()?;
    let id = match run {
        Some(run) => run.to_owned(),
        None => crate::runs::found_at(&session, cwd)?.id,
    };
    let rec = crate::index::query::record(&session.conn, &id).ok()??;
    let row = super::resume_row(&session, &rec, cwd)?;
    let next = row.more.iter().find(|m| m.label == "next");
    Some(Place {
        line: line(&row.id, &row.text),
        next: next.map(|m| m.text.clone()),
    })
}
