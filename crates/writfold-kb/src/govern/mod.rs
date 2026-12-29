//! Governed writes (`status --set`, `checkpoint`, `observe`, `status --set
//! closed --idle`) and vocabulary lifecycle/receipt checks that consult runs,
//! gates, plans, and guard rules above the pure `kb` layer.
pub mod close;
pub mod close_idle;
pub mod decide;
pub mod gated;
pub mod lifecycle;
pub mod observe;
pub mod reopen;
pub mod sidecar;
pub mod status;
pub mod vocab_next;
pub mod vocab_since;
mod vocab_since_receipts;

use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, Output};
use crate::error::{KbError, Result};
use crate::index::{IndexState, query, wait};
use crate::place::Place;
use crate::runs::checkpoint;
use crate::session::Session;
use crate::vocab::row::record_row;
use crate::workspace::{GitTool, Workspace};
use crate::write::{self, Probe, Write};

/// Plan, apply and answer one write.
pub fn execute(
    ws: &Workspace,
    request: &Place,
    probe: Probe,
    write: &Write,
    now: i64,
) -> Result<Output> {
    let _one = wait::Writing::begin();
    let tool = GitTool::locate()?;
    if let Write::CiteMake(make) = write {
        return write::cite::make(ws, &tool, request, make, now);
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
    let (plan, worktree) = {
        let session = Session::open(ws, Some(&tool), false, now)?;
        match write {
            Write::Checkpoint(c) => checkpoint::plan_with_worktree(&session, c, &request.cwd)?,
            Write::FromDraft(f) => {
                let c = write::run::from_draft(&session, &state, f)?;
                checkpoint::plan_with_worktree(&session, &c, &request.cwd)?
            }
            Write::SetStatus(s) => (status::plan(&session, s, &request.cwd)?, None),
            Write::Observe(o) => (observe::plan(&session, o)?, None),
            other => (write::plan_kb(&session, other)?, None),
        }
    };
    write::apply(ws, &state, plan.verb, &plan.ops, probe)?;
    if let Some(id) = &plan.current {
        crate::workspace::seat::make_current(&state, &ws.seat, id)?;
        if let Some(wt) = &worktree {
            crate::workspace::seat::set_run_worktree(&state, id, wt)?;
        }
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
    answer.notes.extend(write::unshown(&session, &plan.ops));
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
