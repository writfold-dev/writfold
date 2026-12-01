//! `status --set closed --idle AGE [--project P] --note TEXT [--dry-run]`
//! (#246, RFC 2026-11-29-run-records): close, in one reviewed step, the
//! idle runs a single close would close clean. Each run is closed only when
//! the proved `passage::pass` answers `Clean` for it now ([`super::close`]);
//! a run that owes something is skipped and shown with what it owes. The
//! way past is refused in bulk. Without `close_requires` every close is
//! clean (`no_policy_is_declared`), so the verb is not offered. Each run is
//! its own write plan. The selection is `runs --idle`'s (`idle::idle`).
use super::status::{SetStatus, plan};
use super::{atomic, close, one_line};
use crate::Request;
use crate::emit::{Answer, Frame, Output, Row};
use crate::error::{KbError, Result};
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};

/// The request.
#[derive(Clone, Debug)]
pub struct CloseIdle {
    pub age: String,
    pub project: Option<String>,
    pub note: String,
    pub dry_run: bool,
}

pub fn run(ws: &Workspace, request: &Request, c: &CloseIdle, now: i64) -> Result<Output> {
    let Some(repo) = &ws.repo else {
        return Err(KbError::Refused("writes need a KB under Git".into()));
    };
    let state = repo.git_dir.join("writfold");
    let age = crate::verbs::runs::idle_age(&c.age)
        .ok_or_else(|| KbError::Usage("--idle takes an age such as 14d, 12h or 30m".into()))?;
    let note = one_line("--note", &c.note)?;
    match crate::runs::policy::read(&ws.root).map_err(KbError::Refused)? {
        Some(p) if !p.close_requires.is_empty() => {}
        _ => {
            return Err(KbError::Refused(format!(
                "--idle needs close_requires in {}: without a run policy every close is clean, and closing every idle run at once is not offered",
                crate::runs::policy::FILE
            )));
        }
    }
    let tool = GitTool::locate()?;
    let session = Session::open(ws, Some(&tool), false, now)?;
    let found = crate::verbs::runs::idle_runs(&session, age, c.project.as_deref())?;
    let mut answer = Answer::default();
    let (mut closing, mut skipped) = (0, 0);
    for (rec, idle) in &found {
        let decided = close::decide(&session, rec, (false, Some(&note)), &request.cwd);
        let (word, text) = match decided {
            Ok(None) => {
                closing += 1;
                if !c.dry_run {
                    let set = SetStatus {
                        target: rec.id.clone(),
                        state: "closed".into(),
                        by: None,
                        superseded_by: None,
                        note: Some(note.clone()),
                        commit: None,
                        evidence: None,
                        run: None,
                        repo: None,
                        incomplete: false,
                    };
                    let one = plan(&session, &set, &request.cwd)?;
                    atomic::apply(&ws.root, &state, &one.ops, request.probe)?;
                }
                let word = if c.dry_run { "would close" } else { "closed" };
                (word, idle.clone())
            }
            Ok(Some(_)) => {
                skipped += 1;
                ("skip", format!("{idle}; closes only on the record"))
            }
            Err(KbError::Refused(why)) => {
                skipped += 1;
                let owes = why
                    .split_once("owes: ")
                    .map_or(why.as_str(), |(_, rest)| rest)
                    .split("; or close it as unfinished")
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                ("skip", format!("{idle}; owes: {owes}"))
            }
            Err(other) => return Err(other),
        };
        answer.rows.push(Row {
            kind: "run",
            id: rec.id.clone(),
            status: Some(word.into()),
            text,
            path: Some(rec.path.clone()),
            line: Some(1),
            ..Row::default()
        });
    }
    let key = if c.dry_run { "would-close" } else { "closed" };
    answer.counts = vec![("idle", found.len()), (key, closing), ("skipped", skipped)];
    if c.dry_run {
        answer.notes.push("dry run; nothing was written".into());
    } else if closing > 0 {
        answer
            .notes
            .push("written to the work tree; commit it to share it".into());
    }
    let session = Session::open(ws, Some(&tool), false, now)?;
    let frame = Frame {
        verb: "status-set".into(),
        args: vec![format!("idle={}", c.age), format!("dry-run={}", c.dry_run)],
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}
