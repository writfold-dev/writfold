//! `status --set closed --idle AGE [--project P] --note TEXT [--dry-run]`
//! (#246, RFC 2026-11-29-run-records): close, in one reviewed step, the
//! idle runs a single close would close clean. Each run is closed only when
//! the proved `passage::pass` answers `Clean` for it now ([`super::close`]);
//! a run that owes something is skipped and shown with what it owes. The
//! way past is refused in bulk. Without `close_requires` every close is
//! clean (`no_policy_is_declared`), so the verb is not offered. Each run is
//! its own write plan. The selection is `runs --idle`'s (`idle::idle`).
use super::close::Verdict;
use super::status::{SetStatus, plan};
use super::{close, one_line};
use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, Output, Row};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use writfold_core::life::Way;

/// The request.
#[derive(Clone, Debug)]
pub struct CloseIdle {
    pub age: String,
    pub project: Option<String>,
    pub note: String,
    pub dry_run: bool,
}

pub fn run(
    ws: &Workspace,
    request: &Place,
    probe: crate::write::Probe,
    c: &CloseIdle,
    now: i64,
) -> Result<Output> {
    let Some(repo) = &ws.repo else {
        return Err(KbError::Refused("writes need a KB under Git".into()));
    };
    let state = repo.git_dir.join("writfold");
    let age = crate::time::age(&c.age)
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
    for (rec, idle, tip) in &found {
        let (word, text) = one(
            &session,
            (&state, request),
            probe,
            (rec, idle, tip.as_deref()),
            (&note, c.dry_run),
        )?;
        match word {
            "skip" => skipped += 1,
            _ => closing += 1,
        }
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

/// One idle run: closed (or would be), or skipped with what it owes.
fn one(
    session: &Session<'_>,
    (state, request): (&std::path::Path, &Place),
    probe: crate::write::Probe,
    (rec, idle, tip): (&crate::index::query::Rec, &String, Option<&str>),
    (note, dry_run): (&str, bool),
) -> Result<(&'static str, String)> {
    match close::decide(session, rec, Way::Either, (false, Some(note)), &request.cwd) {
        Ok(Verdict::Clean) => {
            if !dry_run {
                let set = SetStatus {
                    target: rec.id.clone(),
                    state: "closed".into(),
                    by: None,
                    superseded_by: None,
                    note: Some(note.to_owned()),
                    commit: None,
                    evidence: None,
                    run: None,
                    repo: None,
                    incomplete: false,
                };
                let mut one = plan(session, &set, &request.cwd)?;
                one.ops.insert(
                    0,
                    crate::plan::recheck::epoch_guard(&crate::runs::dir(rec), &rec.id, tip),
                );
                crate::write::apply(session.ws, state, "status", &one.ops, probe)?;
            }
            let word = if dry_run { "would close" } else { "closed" };
            Ok((word, idle.clone()))
        }
        Ok(Verdict::OnRecord(_) | Verdict::Already) => {
            Ok(("skip", format!("{idle}; closes only on the record")))
        }
        Err(KbError::Refused(why)) => {
            let owes = why
                .split_once("owes: ")
                .map_or(why.as_str(), |(_, rest)| rest)
                .split("; or close it as unfinished")
                .next()
                .unwrap_or_default()
                .to_owned();
            Ok(("skip", format!("{idle}; owes: {owes}")))
        }
        Err(other) => Err(other),
    }
}
