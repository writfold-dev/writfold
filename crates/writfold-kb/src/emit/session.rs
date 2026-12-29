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
        let committed;
        let commits = self.ws.trace().commits.clone();
        let answer = match commits.is_empty() {
            true => answer,
            false => {
                let mut copy = answer.clone();
                // Nobody commits by hand what Writfold commits.
                copy.notes
                    .retain(|note| !note.to_lowercase().ends_with("commit it to share it"));
                copy.notes.extend(commits);
                committed = copy;
                &committed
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
                made = copy;
                &made
            }
        };
        let synced = apply_sync_trailer(self.ws, self.now, answer);
        let answer = synced.as_ref().unwrap_or(answer);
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
        let mut output = super::emit(answer, frame, &scope)?;
        // On stderr, so that no form of the answer changes (#1718).
        if let Some(said) = taken(&self.ws.trace()) {
            output.drawn = Some(output.drawn.unwrap_or_default() + &said);
        }
        Ok(output)
    }
}

fn apply_sync_trailer(
    ws: &crate::workspace::Workspace,
    now: i64,
    answer: &Answer,
) -> Option<Answer> {
    let committed_count = ws
        .trace()
        .commits
        .iter()
        .filter(|l| l.starts_with("committed "))
        .count();
    if committed_count > 0 {
        crate::workspace::sync_state::note_commits(ws, committed_count, now);
    }
    if answer.words.iter().any(|(k, _)| *k == "sync") {
        return None;
    }
    let sync_words = crate::workspace::sync_state::trailer_words(ws, now);
    let sync_notes = crate::workspace::sync_state::trailer_notes(ws);
    if sync_words.is_empty() && sync_notes.is_empty() {
        return None;
    }
    let mut copy = answer.clone();
    copy.words.extend(sync_words);
    for note in sync_notes {
        if !copy.notes.contains(&note) {
            copy.notes.push(note);
        }
    }
    Some(copy)
}

/// What a write says when the run it takes came from the shared pointer
/// (#1718): a caller without a session or a work tree of its own reads it,
/// and the last caller on the clone set it.
fn taken(trace: &crate::workspace::Trace) -> Option<String> {
    let (run, level) = trace.chose.as_ref()?;
    if *level != "shared" || trace.written.is_empty() {
        return None;
    }
    Some(format!(
        "writfold kb: note: no --run: run {run} was selected by the shared pointer, which any caller on this clone sets; to write elsewhere pass --run ID, or give this caller a current run of its own with WRITFOLD_SESSION\n"
    ))
}
