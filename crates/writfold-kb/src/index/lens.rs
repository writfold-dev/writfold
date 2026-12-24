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
use super::build::{Input, digest, insert_structure};
use super::place::Place;
use super::{IndexState, Opened, observe, refresh, schema, stat, wait};
use crate::error::Result;
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension};
use std::collections::BTreeSet;
use writfold_runtime::git::GitExecutable;

mod admit;
mod views;

pub use admit::{Admit, admit};

/// How many bytes of changed files a hook derives for its view: 64 MiB,
/// what a refresh holds in memory. Every hook reads and derives them
/// again for as long as the index is behind. Without references and
/// text that costs about 3 ms a MiB whatever is in the files (measured
/// with prose and with files of 70,000 references each, beside other
/// work), so the bound keeps a hook's own work near a fifth of a second.
/// Past it the hook does as it did before.
pub const BYTES: u64 = 64 * 1024 * 1024;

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
/// are. `None` when they are more than a view derives ([`admit`]), or the
/// hook's time ended; `probe` is called with `path` before each.
fn read(
    conn: &Connection,
    ws: &Workspace,
    (paths, members): (&BTreeSet<String>, &BTreeSet<String>),
    (bound, probe): (u64, &dyn Fn(&str)),
) -> Result<Option<Apart>> {
    let mut apart = Apart::default();
    let mut bytes = 0_u64;
    for path in paths {
        probe("path");
        if wait::overdue() {
            return Ok(None);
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
            return Ok(None);
        }
        apart.gone.push(path.clone());
        apart.inputs.extend(fresh);
    }
    Ok(Some(apart))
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

/// The stored index of `ws` behind a view of the KB as this hook observes
/// it, in a read transaction, for a reader whose facts are all `listed`
/// as tested through the view and who derives `bound` bytes of changed
/// files at most ([`BYTES`]); `probe` is called with `path` before each
/// path is read, and with `viewed` when the files that differ are read
/// and the KB is not yet observed again.
///
/// `None` when the reader is not admitted ([`admit`]), or there is nothing
/// to put a view in front of or no need for one: the KB is not under Git, there is no index this build reads, the
/// index is at the KB, Git cannot compare the stored commit with this
/// one, the files that differ are more than `bound`, or the read met an
/// edit in each of its rounds. The caller then opens the index as it did
/// before.
pub fn open(
    ws: &Workspace,
    git: &GitExecutable<'_>,
    (listed, bound): (bool, u64),
    probe: &dyn Fn(&str),
) -> Result<Option<Opened>> {
    let Some(repo) = &ws.repo else {
        return Ok(None);
    };
    if admit(listed, 0, bound) == Admit::Refresh {
        return Ok(None);
    }
    let place = Place::of(repo)?;
    let mut now = super::first_look(ws, repo, git)?;
    // The hook's time bounds each read of Git, and is looked at before
    // each path is read.
    for _ in 0..=ROUNDS {
        let Some(file) = place.current() else {
            return Ok(None);
        };
        let Some(conn) = super::open::ready(&file, ws.hook)? else {
            return Ok(None);
        };
        let Some(base) = refresh::base(&conn)? else {
            return Ok(None);
        };
        if base.pin.digest == now.pin.digest {
            return Ok(None);
        }
        let none = BTreeSet::new();
        let Some((paths, members)) = refresh::to_read((repo, git), &base, &now, &none)? else {
            return Ok(None);
        };
        let seen = stat::take(&ws.root, &paths);
        let Some(mut apart) = read(&conn, ws, (&paths, &members), (bound, probe))? else {
            return Ok(None);
        };
        probe("viewed");
        // What was read is the KB as observed only if the KB is still
        // as observed, and no file was written and put back meanwhile.
        let after = observe(ws, repo, git)?;
        if after.pin.digest != now.pin.digest || !stat::written(&ws.root, &seen).is_empty() {
            now = after;
            continue;
        }
        views::put(&conn, &apart.derived()?, &apart.gone, &now)?;
        conn.execute_batch("BEGIN")?;
        if apart.holds(&conn, &base.pin.digest)? {
            return Ok(Some(Opened {
                conn,
                pin: now.pin,
                state: IndexState::Fresh,
                file: Some(file),
                taken: None,
            }));
        }
        // The index was written since its pin was read. The views go
        // with this connection; look at the index again on a new one.
    }
    Ok(None)
}
