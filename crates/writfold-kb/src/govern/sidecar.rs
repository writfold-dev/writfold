//! A run's state change (`status RUN --set open|closed`): decided along law
//! T's edge ([`writfold_core::runs::way`] and [`writfold_core::life::change`],
//! #270, by [`super::close`] and [`super::reopen`]), then written once as a
//! create-new record under `runs/<run>/state/<UTC>-<6hex>.json` (#1776),
//! never rewriting `writfold-run.json` or `manifest.json`. A close covers
//! every file it saw (`saw`); closing a `[closed] !unseen:<n>` run again
//! writes a new close over the unseen records.
use super::close::{self, Verdict};
use super::reopen;
use crate::error::{KbError, Result};
use crate::index::query::Rec;
use crate::runs::{self, SIDECAR, state::ChangeTo};
use crate::session::Session;
use crate::write::status::SetStatus;
use crate::write::{Op, one_line};
use std::path::Path;
use writfold_core::runs::{State as RunState, fold::FoldState};

/// The ops (none when the run already has the state) and notes of
/// `status RUN --set open|closed`.
pub fn plan(
    session: &Session<'_>,
    rec: &Rec,
    s: &SetStatus,
    cwd: &Path,
) -> Result<(Vec<Op>, Vec<String>)> {
    let state = one_line("--set", &s.state)?;
    if !matches!(state.as_str(), "open" | "closed") {
        return Err(KbError::Usage("a run is open or closed".into()));
    }
    let note = s
        .note
        .as_deref()
        .map(|n| one_line("--note", n))
        .transpose()?;
    if s.incomplete && state != "closed" {
        return Err(KbError::Usage("--incomplete goes with --set closed".into()));
    }
    if runs::unreadable(session, rec) {
        return Err(KbError::Refused(format!(
            "run {} has a {SIDECAR} that cannot be read, so its state is unknown; mend or remove it",
            rec.id
        )));
    }
    let folded = runs::folded(session, rec);
    let current_word = runs::state(session, rec);
    let mut way = writfold_core::runs::way(runs::classify(&current_word), runs::classify(&state));
    // Closing a run that is `[closed] !unseen:<n>` is a real forward close
    // covering the records earlier closes did not see (#1776).
    if state == "closed" && matches!(folded.state, FoldState::ClosedUnseen(_)) {
        way = writfold_core::runs::way(RunState::Open, RunState::Closed);
    }
    let already = || Ok((Vec::new(), vec![format!("already {state}")]));
    if state == "closed" {
        let note = note.as_deref();
        let (verdict, guard) = close::guarded(session, rec, way, (s.incomplete, note), cwd)?;
        return match verdict {
            Verdict::Already => already(),
            Verdict::Clean => closing(session, rec, (note, None), cwd, guard),
            Verdict::OnRecord(over) => closing(session, rec, (note, Some(&over)), cwd, None),
        };
    }
    if reopen::decide(session, rec, way, note.as_deref())? == Verdict::Already {
        return already();
    }
    let by = s.by.as_deref().map(|b| one_line("--by", b)).transpose()?;
    let to = ChangeTo::Open {
        note: note.as_deref().unwrap_or_default(),
        by: by.as_deref(),
    };
    let mut ops = Vec::new();
    if let Some(key) = key_of(session, rec) {
        ops.push(crate::runs::key::free_except(&key, Some(&rec.id)));
    }
    ops.push(runs::state::write_op(session, rec, &to)?);
    Ok((ops, Vec::new()))
}

fn closing(
    session: &Session<'_>,
    rec: &Rec,
    (note, over): (Option<&str>, Option<&[String]>),
    cwd: &Path,
    guard: Option<Op>,
) -> Result<(Vec<Op>, Vec<String>)> {
    let notes = crate::plan::closing_notes(session, rec, note.is_some(), cwd);
    let op = runs::state::write_op(session, rec, &ChangeTo::Closed { note, over })?;
    Ok((guard.into_iter().chain([op]).collect(), notes))
}

/// The run's key, when its sidecar carries one.
fn key_of(session: &Session<'_>, rec: &Rec) -> Option<String> {
    let (_, map) = runs::sidecar(session, rec)?;
    Some(map.get("key")?.as_str()?.to_owned())
}
