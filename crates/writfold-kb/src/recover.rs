//! A damaged index costs at most one rebuild, and is said (#1223).
//!
//! An error that says "damaged" (`index::busy::damaged`) can also be a
//! file that a rebuild has since replaced, or a mistake of ours in how a
//! column is read. A rebuild puts a new file in place, which every other
//! process then has to open, and it costs a minute on a large KB: so it
//! is the last step, taken only when SQLite's own check of the current
//! index says the file is damaged.
//!
//! 1. A verb that only reads is run once more, on the index opened
//!    afresh.
//! 2. If that fails the same way, or the verb may have written, SQLite
//!    checks the file the pointer names. Sound: the error is reported as
//!    it is, with what to do if it repeats, and nothing is rebuilt.
//! 3. Damaged: the index is rebuilt. A verb that only reads is run once
//!    more and says so; a verb that may have done part of its work is
//!    refused, to be run again; `index verify` fails, as it does on a
//!    difference, since the damage is what it is asked to find. A second
//!    such error names `index rebuild`.
use crate::error::{KbError, Result};
use crate::guard::GuardVerb;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::{Output, Request, Verb, index, read, routed};

/// Whether `error` says the stored index file is damaged. A KB outside
/// Git has no stored index: its own is built by every command.
pub(crate) fn damaged(ws: &Workspace, error: &KbError) -> bool {
    ws.repo.is_some() && matches!(error, KbError::Sqlite(e) if index::busy::damaged(e))
}

/// Whether running the verb once more repeats nothing: it writes no file
/// of the KB and no record.
fn only_reads(verb: &Verb, reads: bool) -> bool {
    reads
        || matches!(
            verb,
            Verb::Check { .. }
                | Verb::Lint { .. }
                | Verb::At { .. }
                | Verb::Guard(GuardVerb::Status | GuardVerb::Ways | GuardVerb::Log { .. })
        )
}

fn once_more(ws: &Workspace, request: &Request, now: i64, note: Option<&str>) -> Result<Output> {
    match routed(ws, request, now) {
        Some(done) => done.map(|mut output| {
            // A verb with a runner of its own has no notes: stderr says it.
            if let Some(note) = note {
                let said = format!("writfold kb: note: {note}\n");
                output.drawn = Some(output.drawn.unwrap_or_default() + &said);
            }
            output
        }),
        None => read(ws, request, now, note),
    }
}

pub(crate) fn recover(
    ws: &Workspace,
    request: &Request,
    now: i64,
    (first, reads): (KbError, bool),
) -> Result<Output> {
    let asks = only_reads(&request.verb, reads);
    let mut error = first;
    if asks {
        match once_more(ws, request, now, None) {
            Err(second) if damaged(ws, &second) => error = second,
            done => return done,
        }
    }
    let Some(repo) = &ws.repo else {
        return Err(error);
    };
    if index::sound(repo)? {
        return Err(KbError::Mismatch(format!(
            "{error}. SQLite's check finds the index file sound, so it was not rebuilt: run the \
             command again, and if it says the same, run writfold kb index rebuild and report it"
        )));
    }
    let why = format!("the stored index was damaged ({error}) and has been rebuilt");
    let again = |second: KbError| match damaged(ws, &second) {
        true => KbError::Mismatch(format!(
            "{second}, again after a rebuild: run writfold kb index rebuild, and report it if that does not help"
        )),
        false => second,
    };
    if reads && !matches!(request.verb, Verb::IndexVerify | Verb::IndexCheck) {
        // The rebuild is this command's own open: its trailer says rebuilt.
        return read(ws, request, now, Some(&why)).map_err(again);
    }
    let tool = GitTool::locate()?;
    drop(Session::open(ws, Some(&tool), true, now).map_err(again)?);
    // For a verify or a check the damage is the finding: it fails, as on
    // a difference.
    if matches!(request.verb, Verb::IndexVerify | Verb::IndexCheck) {
        return Err(KbError::Mismatch(why));
    }
    match asks {
        true => once_more(ws, request, now, Some(&why)).map_err(again),
        false => Err(KbError::Refused(format!(
            "{why}; this command was stopped part way: run it again"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::only_reads;
    use crate::Verb;

    /// `kb check` has a runner of its own and only reads: it is run once
    /// more and never refused. A verb that is not listed is taken to
    /// write.
    #[test]
    fn check_is_run_again_and_an_unlisted_verb_is_not() {
        assert!(only_reads(&Verb::Check { scope: None }, false));
        assert!(only_reads(&Verb::IndexStatus, true));
        assert!(!only_reads(&Verb::IndexStatus, false));
    }
}
