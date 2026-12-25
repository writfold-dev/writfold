//! A hook's view of the index at its own observation of the KB (#1285).
//!
//! A hook of the guard that finds the index behind the KB had two ways
//! to an answer: bring the index up to date under the write lock, or
//! wait for a process that does. On a KB that many agents edit both cost
//! seconds, and a rule that asks only whether there is a current run
//! reads one row.
//!
//! The index at a pin is a function of the KB at that pin, and its
//! Phase A rows are keyed by path. So the rows of the KB as it is now
//! are the stored rows without the paths that differ, plus the rows
//! derived from those paths as they are now; and the key tables
//! (`records`, `aliases`, `dups`) are a function of those. The hook
//! observes the KB itself, reads the files that differ, derives them in
//! memory and puts TEMP views of those names in front of the stored
//! tables on its own connection ([`views`]). It takes no write lock,
//! waits for no writer and stores nothing. What it decides from is the KB
//! as the hook observed it after the call began.
//!
//! The view covers `files`, `claims`, `claim_aliases`, `sections`,
//! `citations`, `records`, `aliases`, `dups` and `meta`. Every other
//! table cannot be read through it: a query for one fails, and a fact
//! that needs it is not read, which is never a pass. A hook therefore
//! uses the view only when every fact its rules require is one that was
//! tested through it (`guard::require`).
//!
//! The read is the read of a refresh ([`super::refresh`]): the files are
//! read between two observations of the KB that agree, with the metadata
//! check of #1278, so what is derived is of one moment. The stored pin is
//! read in one transaction before, and read again in the read
//! transaction the decision is made in; a file left out because the
//! index has its bytes is compared again there.
//!
//! A try that ends in an error that can pass is made again, as one that
//! met an edit is, and why there is no view in the end is kept
//! ([`Unseen`], #1441).
use super::build::{Input, digest, insert_structure};
use super::place::Place;
use super::{IndexState, Opened, Snapshot, busy, observe, refresh, schema, stat, wait};
use crate::error::{KbError, Result};
use crate::workspace::{Repo, Workspace};
use rusqlite::{Connection, OptionalExtension};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use writfold_runtime::git::GitExecutable;

mod admit;
mod backoff;
mod borrowed;
mod unseen;
mod views;

pub use admit::{Admit, admit};
pub use unseen::Unseen;

/// How many bytes of changed files a hook derives for its view: 64 MiB,
/// what a refresh holds in memory. Every hook reads and derives them
/// again for as long as the index is behind. Without references and
/// text that costs about 3 ms a MiB whatever is in the files (measured
/// with prose and with files of 70,000 references each, beside other
/// work), so the bound keeps a hook's own work near a fifth of a second.
/// Past it the hook does as it did before.
pub const BYTES: u64 = 64 * 1024 * 1024;

/// [`BYTES`] as a call that was not decided is told it.
const BYTES_SAID: &str = "64 MiB";

/// A seam of [`open`], for tests: called with the name of a step, and
/// an error it returns is an error of that step.
pub type Probe<'a> = &'a dyn Fn(&str) -> Result<()>;

/// How often the hook looks again when its read met an edit or the index
/// was written meanwhile.
const ROUNDS: usize = 5;

/// What a path is now, for the comparison with its row of `files`:
/// `None` when it is no input, else its digest when it could be read.
type AsRead = Option<Option<Vec<u8>>>;

/// The paths that differ between the stored index and the KB.
#[derive(Default)]
struct Apart {
    /// The paths whose stored rows the view leaves out.
    gone: Vec<String>,
    /// Those of them that are inputs now.
    inputs: Vec<Input>,
    /// The paths left as stored: the index had their bytes.
    same: Vec<(String, AsRead)>,
}

/// Whether the stored index has `path` exactly as it is `now`.
fn as_stored(conn: &Connection, path: &str, now: &AsRead) -> Result<bool> {
    let prior: Option<Vec<u8>> = conn
        .prepare_cached("SELECT sha256 FROM main.files WHERE path = ?1")?
        .query_row([path], |r| r.get(0))
        .optional()?;
    Ok(match (now, prior) {
        (None, None) => true,
        (Some(Some(now)), Some(prior)) => *now == prior,
        _ => false,
    })
}

/// Read each of `paths` and keep those the index does not have as they
/// are; the reason when they are more than a view derives ([`admit`]) or
/// the hook's time ended. `probe` is called with `path` before each.
fn read(
    conn: &Connection,
    ws: &Workspace,
    (paths, members): (&BTreeSet<String>, &BTreeSet<String>),
    (bound, probe): (u64, Probe<'_>),
) -> Result<std::result::Result<Apart, Unseen>> {
    let mut apart = Apart::default();
    let mut bytes = 0_u64;
    for path in paths {
        probe("path")?;
        if wait::overdue() {
            return Ok(Err(Unseen::Late));
        }
        let fresh = members
            .contains(path)
            .then(|| super::input(&ws.root, path.clone()))
            .flatten();
        let now: AsRead = fresh
            .as_ref()
            .map(|input| input.bytes.is_ok().then(|| digest(&input.bytes)));
        if as_stored(conn, path, &now)? {
            apart.same.push((path.clone(), now));
            continue;
        }
        let size = fresh.as_ref().and_then(|input| input.bytes.as_ref().ok());
        let size = size.map_or(0, |bytes| u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        bytes = bytes.saturating_add(size);
        if admit(true, bytes, bound) == Admit::Refresh {
            return Ok(Err(Unseen::Large));
        }
        apart.gone.push(path.clone());
        apart.inputs.extend(fresh);
    }
    Ok(Ok(apart))
}

impl Apart {
    /// The rows of the files that are inputs now, in an index of their
    /// own in memory, derived by the code a build uses.
    fn derived(&mut self) -> Result<Connection> {
        let mut rows = Connection::open_in_memory()?;
        rows.execute_batch(&schema::ddl(false))?;
        let tx = rows.transaction()?;
        for input in self.inputs.drain(..) {
            insert_structure(&tx, input)?;
        }
        tx.commit()?;
        Ok(rows)
    }

    /// In the read transaction of the decision: the index is still at
    /// `pin`, and has the paths that were left as stored as they were
    /// read.
    fn holds(&self, conn: &Connection, pin: &str) -> Result<bool> {
        let at: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM main.meta WHERE key = 'pin' AND value = ?1)",
            [pin],
            |row| row.get(0),
        )?;
        if !at {
            return Ok(false);
        }
        for (path, now) in &self.same {
            if !as_stored(conn, path, now)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// What one try for a view came to.
enum Tried {
    View(Opened),
    /// No view, and no other try would give one.
    No(Unseen),
    /// The KB or the index moved meanwhile: try again, from this
    /// observation of the KB.
    Again(Snapshot),
}

/// Whether an error on the way to a view can pass by itself, so that
/// another try is worth making: the index was busy, Git or a read of a
/// file failed, or SQLite failed in a way that says nothing about the
/// file. An index that is damaged or not this build's is not tried
/// again: the caller opens it as before, which deals with that.
fn passes(error: &KbError) -> bool {
    match error {
        KbError::Busy(_)
        | KbError::Git(_)
        | KbError::Process(_)
        | KbError::Fs(_)
        | KbError::Io(_) => true,
        KbError::Sqlite(error) => !busy::unusable(error) && !busy::damaged(error),
        _ => false,
    }
}

/// Why there is no view after `error`. A busy index is a reason of its
/// own: the index says the same when it is opened as before, in the
/// words of a hook and not of a command's wait.
fn failed(error: &KbError) -> Unseen {
    match error {
        KbError::Busy(_) => Unseen::Busy,
        other => Unseen::Failed(other.to_string()),
    }
}

/// One try: observe the KB (or go on from `look`), read the files that
/// differ from the stored index between two observations that agree,
/// begin the read transaction and put the view in front of it.
fn once(
    ws: &Workspace,
    (repo, git): (&Repo, &GitExecutable<'_>),
    look: Option<Snapshot>,
    (bound, probe, until): (u64, Probe<'_>, Instant),
) -> Result<Tried> {
    let unasked = Ok(Tried::No(Unseen::Unasked));
    let place = Place::of(repo)?;
    let Some(file) = place.current() else {
        // A work tree without an index reads a sibling's (#1357), and
        // looks at the KB itself, once.
        return borrowed::once(ws, (repo, git), &place, (bound, probe, until));
    };
    let now = match look {
        Some(now) => now,
        None => observe(ws, repo, git)?,
    };
    probe("index")?;
    let Some(conn) = super::open::ready(&file, ws.hook)? else {
        // A build that ended meanwhile put its file in this one's place:
        // read the pointer again, as a command that opens the index does,
        // and look at the KB again, which the build took its time over.
        if place.current().is_some_and(|other| other != file) {
            return Ok(Tried::Again(observe(ws, repo, git)?));
        }
        return unasked;
    };
    let Some(base) = refresh::base(&conn)? else {
        return unasked;
    };
    if base.pin.digest == now.pin.digest {
        return unasked;
    }
    let none = BTreeSet::new();
    let Some((paths, members)) = refresh::to_read((repo, git), &base, &now, &none)? else {
        return Ok(Tried::No(Unseen::Uncompared));
    };
    let seen = stat::take(&ws.root, &paths);
    let mut apart = match read(&conn, ws, (&paths, &members), (bound, probe))? {
        Ok(apart) => apart,
        Err(why) => return Ok(Tried::No(why)),
    };
    probe("viewed")?;
    // What was read is the KB as observed only if the KB is still as
    // observed, and no file was written and put back meanwhile.
    let after = observe(ws, repo, git)?;
    if after.pin.digest != now.pin.digest || !stat::written(&ws.root, &seen).is_empty() {
        return Ok(Tried::Again(after));
    }
    let rows = apart.derived()?;
    probe("looked")?;
    conn.execute_batch("BEGIN")?;
    probe("begun")?;
    if !apart.holds(&conn, &base.pin.digest)? {
        // The index was written since its pin was read: look at it again
        // on a new connection.
        return Ok(Tried::Again(now));
    }
    // Inside the transaction: the view scans the stored rows too, for the
    // projects no file claims (#1479; `spec/KbHookRead.tla`, PutInTxn).
    views::put(&conn, &rows, &apart.gone, &now)?;
    probe("scanned")?;
    Ok(Tried::View(Opened {
        conn,
        pin: now.pin,
        state: IndexState::Fresh,
        file: Some(file),
        taken: None,
    }))
}

/// The stored index of `ws` behind a view of the KB as this hook observes
/// it, in a read transaction, for a reader whose facts are all `listed`
/// as tested through the view and who derives `bound` bytes of changed
/// files at most ([`BYTES`]); `probe` is called with `path` before each
/// path is read, with `viewed` when the files that differ are read and
/// the KB is not yet observed again, with `looked` when it was and the
/// transaction has not begun, with `begun` when it has, and with
/// `scanned` when the view is made. The names, in this order, are a path
/// of `spec/KbHookReadPath.tla` (#1498).
///
/// No view, and why ([`Unseen`]), when the reader is not admitted
/// ([`admit`]), there is nothing to put a view in front of or no need
/// for one (the KB is not under Git, there is no index this build reads,
/// the index is at the KB), Git cannot compare the stored commit with
/// this one, the files that differ are more than `bound`, the hook's
/// time ended, or each of its tries met an edit, a written index or an
/// error. A try that met one of those three is made again, [`ROUNDS`]
/// times and while the hook has time, when the error is one that can
/// pass ([`passes`]). The caller then opens the index as it did before.
pub fn open(
    ws: &Workspace,
    git: &GitExecutable<'_>,
    (listed, bound): (bool, u64),
    probe: Probe<'_>,
) -> std::result::Result<Opened, Unseen> {
    open_within(ws, git, (listed, bound), probe, borrowed::TIME)
}

/// [`open`] with `time` for a view over a sibling's index, which a test
/// sets so that the machine's speed decides nothing.
#[doc(hidden)]
pub fn open_within(
    ws: &Workspace,
    git: &GitExecutable<'_>,
    (listed, bound): (bool, u64),
    probe: Probe<'_>,
    time: Duration,
) -> std::result::Result<Opened, Unseen> {
    let Some(repo) = &ws.repo else {
        return Err(Unseen::Unasked);
    };
    if admit(listed, 0, bound) == Admit::Refresh {
        return Err(Unseen::Unasked);
    }
    // The hook's time bounds each read of Git, and is looked at before
    // each path is read.
    let until = Instant::now() + time;
    let indexed = Place::of(repo).is_ok_and(|place| place.current().is_some());
    let mut look = indexed
        .then(|| super::first_look(ws, repo, git).ok())
        .flatten();
    let mut last = Unseen::Moving;
    for _ in 0..=ROUNDS {
        match once(ws, (repo, git), look.take(), (bound, probe, until)) {
            Ok(Tried::View(opened)) => return Ok(opened),
            Ok(Tried::No(why)) => return Err(why),
            Ok(Tried::Again(after)) => {
                look = Some(after);
                last = Unseen::Moving;
            }
            Err(error) if passes(&error) && !wait::overdue() => last = failed(&error),
            Err(error) => return Err(failed(&error)),
        }
    }
    Err(last)
}
