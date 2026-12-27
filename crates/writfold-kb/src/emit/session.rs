//! What a session answers: its rows read at the pin, then paged and
//! rendered. The session is the index's and the answer's form is kb's, so
//! the session is given the two methods here.
use super::{Answer, Frame, Output, Scope};
use crate::error::Result;
use crate::index::IndexState;
use crate::index::{self, query};
use crate::session::Session;

pub trait Answers {
    /// A refresh can replace the shared index's facts in place after open.
    /// Read its pin first in one deferred transaction, keeping that snapshot
    /// through the last query (including the trailer), not for the session.
    fn pinned_answer(&self, read: impl FnOnce() -> Result<Answer>) -> Result<Answer>;

    /// Page and render an answer against this snapshot.
    fn emit(&self, answer: &Answer, frame: &Frame) -> Result<Output>;
}

impl Answers for Session<'_> {
    fn pinned_answer(&self, read: impl FnOnce() -> Result<Answer>) -> Result<Answer> {
        // Non-Git and --at indexes are private in-memory builds without a stored pin.
        // A session that holds its read transaction has checked its pin in it.
        if self.file.is_none() || !self.conn.is_autocommit() {
            return read();
        }
        let tx = self.conn.unchecked_transaction()?;
        let pin_matches = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM meta WHERE key = 'pin' AND value = ?1)",
            [&self.pin.digest],
            |row| row.get::<_, bool>(0),
        );
        // A busy index is said as one, not as a pin that moved.
        let pin_matches = match pin_matches {
            Err(error) if index::busy::is_busy(&error) => return Err(error.into()),
            other => other,
        };
        if !matches!(pin_matches, Ok(true)) {
            return Ok(Answer {
                partial: true,
                unknown: Some("index-pin-unavailable"),
                notes: vec![
                    "the index pin changed or could not be verified; retry the command".into(),
                ],
                pinned_scope: Some((0, 0, 0)),
                ..Answer::default()
            });
        }
        let mut answer = read()?;
        answer.pinned_scope = Some(query::scope(&tx)?);
        tx.commit()?;
        Ok(answer)
    }

    fn emit(&self, answer: &Answer, frame: &Frame) -> Result<Output> {
        // An answer that read verdicts through a view with an unreadable
        // declaration says so and is partial (#68).
        let faulted;
        let answer = match self.verdict_faults() {
            [] => answer,
            faults => {
                let mut copy = answer.clone();
                copy.partial = true;
                copy.notes.extend(faults.iter().cloned());
                faulted = copy;
                &faulted
            }
        };
        let written = self.ws.written();
        let made;
        let answer = match written.is_empty() {
            true => answer,
            false => {
                let mut copy = answer.clone();
                copy.made = true;
                if matches!(self.index, IndexState::Behind(_)) {
                    copy.notes.push(format!(
                        "the write was made ({}); the index is behind and a later command brings it up to date",
                        written.join(", ")
                    ));
                }
                copy.notes.extend(taken(&self.ws.trace()));
                made = copy;
                &made
            }
        };
        let (examined, total, unreadable) = match answer.pinned_scope {
            Some(scope) => scope,
            None => query::scope(&self.conn)?,
        };
        let scope = Scope {
            pin: &self.pin,
            index: self.index,
            examined,
            total,
            unreadable,
        };
        super::emit(answer, frame, &scope)
    }
}

/// What a write into a run it was not given says: which pointer chose the run
/// (#1718). A caller without a session or a work tree of its own reads the
/// shared pointer, which the last caller on the clone set.
fn taken(trace: &crate::workspace::Trace) -> Option<String> {
    let (run, level) = trace.chose.as_ref()?;
    let under = format!("runs/{run}/");
    if !trace.written.iter().any(|path| path.starts_with(&under)) {
        return None;
    }
    let shared = match *level {
        "shared" => ", which any caller on this clone sets",
        _ => "",
    };
    Some(format!(
        "no --run: run {run} was selected by the {level} pointer{shared}"
    ))
}
