//! A damaged index costs at most one rebuild, and is said (#1223).
//!
//! An error that says "damaged" (`index::busy::damaged`) can also be a
//! mistake of ours in how a column is read. A rebuild puts a new file in
//! place, which every other process then has to open, and it costs a
//! minute on a large KB: so it is the last step.
//!
//! 1. A verb that only reads is run once more, on the index opened
//!    afresh.
//! 2. If that fails the same way, or the verb may have written, SQLite
//!    checks the file the pointer names. Sound: the error is reported as
//!    it is, with what to do if it repeats, and nothing is rebuilt. One
//!    kind of damage that check passes over: tables that are each sound
//!    and disagree with each other (`index::busy::disagrees`: a row a
//!    match names is missing). For that, the same error from a second
//!    read of the current index is the evidence, and the check is not
//!    asked; not for `index verify` and `index check`, which find such
//!    damage by comparing.
//! 3. Damaged: the index is rebuilt, by one process. Every process that
//!    met the damage comes here; the build lock lets one rebuild, and the
//!    others find the pointer moved and go on (`index::replace_damaged`).
//!    A verb that only reads is run once more and says so; a verb that
//!    may have done part of its work is refused, to be run again; `index
//!    verify` and `index check` fail, as they do on a difference, since
//!    the damage is what they are asked to find. A second such error
//!    names `index rebuild`, and nothing more is rebuilt.
use crate::error::{KbError, Result};
use crate::guard::GuardVerb;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::{Output, Request, Verb, index, read, route::routed};

/// Whether `error` says the stored index file is damaged. A KB outside
/// Git has no stored index: its own is built by every command.
pub(crate) fn damaged(ws: &Workspace, error: &KbError) -> bool {
    ws.repo.is_some() && matches!(error, KbError::Sqlite(e) if index::busy::damaged(e))
}

/// Before a reading command answers from the stored index: its full-text
/// tables and its table of names hold as many rows each, else it is damaged
/// ([`index::busy::uneven`], #1263). `index verify` and `index check` compare
/// for themselves and say where; a hook rebuilds nothing, so it does not look.
pub(crate) fn counted(session: &Session<'_>, verb: &Verb) -> Result<()> {
    let compares = matches!(verb, Verb::IndexVerify | Verb::IndexCheck);
    if session.file.is_some() && !session.ws.hook && !compares {
        index::busy::uneven(&session.conn)?;
    }
    Ok(())
}

/// Whether running the verb once more repeats nothing: it writes no file
/// of the KB and no record.
fn only_reads(verb: &Verb, reads: bool) -> bool {
    reads
        || matches!(
            verb,
            Verb::Check { .. }
                | Verb::Lint {
                    rename: None | Some(false),
                    ..
                }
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
        None => read(ws, request, now, note.map(|why| (why, false))),
    }
}

pub(crate) fn recover(
    ws: &Workspace,
    request: &Request,
    now: i64,
    (first, reads): (KbError, bool),
) -> Result<Output> {
    let Some(repo) = &ws.repo else {
        return Err(first);
    };
    let asks = only_reads(&request.verb, reads);
    let finds = matches!(request.verb, Verb::IndexVerify | Verb::IndexCheck);
    // The file the error is about, unless a rebuild has replaced it since.
    let Some(bad) = index::current(repo)? else {
        return Err(first);
    };
    let mut error = first;
    if asks {
        match once_more(ws, request, now, None) {
            Err(second) if damaged(ws, &second) => error = second,
            done => return done,
        }
    }
    let replaced = index::current(repo)?.as_deref() != Some(bad.as_path());
    if !replaced && checked(asks, finds, &error) && index::sound(repo)? {
        return Err(KbError::Mismatch(format!(
            "{error}. SQLite's check finds the index file sound, so it was not rebuilt: run the \
             command again, and if it says the same, run writfold kb index rebuild and report it"
        )));
    }
    let again = |second: KbError| match damaged(ws, &second) {
        true => KbError::Mismatch(format!(
            "{second}, again after a rebuild: run writfold kb index rebuild, and report it if that does not help"
        )),
        false => second,
    };
    let tool = GitTool::locate()?;
    let rebuilt = index::replace_damaged(ws, &tool.admit()?, &bad).map_err(again)?;
    let why = match rebuilt {
        true => format!("the stored index was damaged ({error}) and has been rebuilt"),
        false => {
            format!("the stored index was damaged ({error}), and another process has rebuilt it")
        }
    };
    // For a verify or a check the damage is the finding: it fails, as on
    // a difference.
    if finds {
        return Err(KbError::Mismatch(why));
    }
    if reads {
        return read(ws, request, now, Some((&why, rebuilt))).map_err(again);
    }
    match asks {
        true => once_more(ws, request, now, Some(&why)).map_err(again),
        false => Err(KbError::Refused(format!(
            "{why}; this command was stopped part way: run it again"
        ))),
    }
}

/// Whether SQLite's check of the file decides if the index is rebuilt.
/// Not when a reading verb met, twice, an error that says tables of the
/// index disagree (`index::busy::disagrees`): that check can pass over
/// it, and then nobody would ever rebuild. `index verify` and `index
/// check` find such damage by comparing, so for them the check decides.
fn checked(asks: bool, finds: bool, error: &KbError) -> bool {
    let disagrees = matches!(error, KbError::Sqlite(e) if index::busy::disagrees(e));
    !(asks && !finds && disagrees)
}

#[cfg(test)]
mod tests {
    use super::{checked, only_reads};
    use crate::Verb;
    use crate::error::KbError;
    use crate::index::busy::missing_row;

    /// `kb check` has a runner of its own and only reads: it is run once
    /// more and never refused. A verb that is not listed is taken to
    /// write.
    #[test]
    fn check_is_run_again_and_an_unlisted_verb_is_not() {
        assert!(only_reads(&Verb::Check { scope: None }, false));
        assert!(only_reads(&Verb::IndexStatus, true));
        assert!(!only_reads(&Verb::IndexStatus, false));
    }

    fn corrupt(code: i32, said: &str) -> KbError {
        KbError::Sqlite(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(code),
            Some(said.into()),
        ))
    }

    /// A row that a match names is missing, from us or from FTS5: the
    /// tables disagree, and each may be sound, so a clean check of the
    /// file must not end the repair of a reading verb. For any other
    /// damage, for a verb that may have written, and for `index verify`
    /// and `index check`, SQLite's check decides.
    #[test]
    fn sqlites_check_does_not_decide_when_a_read_met_tables_that_disagree() {
        use rusqlite::ffi::{SQLITE_CORRUPT, SQLITE_CORRUPT_VTAB};
        let ours = KbError::Sqlite(missing_row("the full-text table"));
        let paths = KbError::Sqlite(missing_row("the table of names"));
        let fts5 = corrupt(
            SQLITE_CORRUPT_VTAB,
            "fts5: missing row 18 from content table",
        );
        let other = corrupt(SQLITE_CORRUPT, "database disk image is malformed");
        for error in [&ours, &paths, &fts5] {
            assert!(!checked(true, false, error), "{error}");
            assert!(checked(false, false, error), "a verb that may have written");
            assert!(checked(true, true, error), "index verify, index check");
        }
        assert!(checked(true, false, &other));
    }
}
