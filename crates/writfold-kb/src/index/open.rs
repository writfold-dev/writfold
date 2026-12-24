//! Opening the index for a command: the file the pointer names, as it is
//! or refreshed; or a build, by one process at a time, put in place as a
//! file of its own ([`super::place`], [`super::lock`], #1226).
use super::place::{self, Place};
use super::{
    IndexState, Opened, Snapshot, build, build_file, busy, inputs, listed, lock, observe, refresh,
    schema, unpinned, verify, walk,
};
use crate::error::{KbError, Result};
use crate::workspace::{Repo, Workspace};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::path::{Path, PathBuf};
use std::time::Duration;
use writfold_core::publish::{Publish, derived};
use writfold_runtime::git::GitExecutable;

/// Open the index for the current snapshot: as is, refreshed, or rebuilt
/// (always rebuilt when `force` is set).
pub fn open(ws: &Workspace, git: Option<&GitExecutable<'_>>, force: bool) -> Result<Opened> {
    open_probed(ws, git, force, &|_| {})
}

/// [`open`]; `probe` is called with `opened` once the stored index is
/// open and before it is refreshed (tests put a rebuild in place there),
/// and with `derived` when a refresh has made its changes and not yet
/// committed them (tests read the index there).
pub fn open_probed(
    ws: &Workspace,
    git: Option<&GitExecutable<'_>>,
    force: bool,
    probe: &dyn Fn(&str),
) -> Result<Opened> {
    let (Some(repo), Some(git)) = (&ws.repo, git) else {
        let mut conn = Connection::open_in_memory()?;
        build::build(&mut conn, inputs(&ws.root, walk(&ws.root)?), &[], true)?;
        return Ok(Opened {
            conn,
            pin: unpinned(),
            state: IndexState::Rebuilt,
            file: None,
        });
    };
    let place = Place::of(repo)?;
    for _ in 0..ATTEMPTS {
        if let Some(opened) = attempt(ws, repo, git, (&place, probe), force)? {
            return Ok(opened);
        }
    }
    Err(KbError::Refused(
        "the KB kept changing while the index was refreshed; try again".into(),
    ))
}

/// Observations before an invocation gives up on a moving KB.
const ATTEMPTS: usize = 3;

/// How long a command waits for another process that is building the
/// index before it says who that is: longer than the longest build seen
/// in the field (79 s), shorter than the two minutes most agent shells
/// give a command. `WRITFOLD_KB_BUILD_WAIT_MS` sets another bound.
pub const BUILD_WAIT: Duration = Duration::from_secs(100);

fn build_wait() -> Duration {
    std::env::var("WRITFOLD_KB_BUILD_WAIT_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map_or(BUILD_WAIT, Duration::from_millis)
}

/// What a wait for the build lock ended with.
pub(crate) enum Building {
    /// The lock; `None` on a file system without locks, where the build
    /// goes on without one and sweeps nothing.
    Go(Option<lock::Held>),
    /// The holder put an index in place meanwhile: look again.
    Ready,
}

/// The build lock of `place` for `what`, or the refusal that names who
/// holds it. `ready` ends the wait early ([`lock::acquire`]).
pub(crate) fn building(place: &Place, what: &str, ready: &dyn Fn() -> bool) -> Result<Building> {
    let wait = build_wait();
    match lock::acquire(&place.build_lock(), what, wait, ready)? {
        lock::Wait::Held(held) if held.sure => Ok(Building::Go(Some(held))),
        lock::Wait::Held(_) => Ok(Building::Go(None)),
        lock::Wait::Ready => Ok(Building::Ready),
        lock::Wait::Busy(holder) => Err(KbError::Building {
            holder,
            waited: wait,
        }),
        lock::Wait::ReadOnly => Err(KbError::Refused(format!(
            "there is no index to answer from and {} cannot be written, so none can be built \
             here; run the command once where it can",
            place.dir().display()
        ))),
    }
}

/// A hook found no index it can use. It builds none: it waits
/// [`busy::BRIEF_WAIT`] for a builder, and then says who builds, or that
/// there is no index. `Ok` when the pointer names an index by then.
fn unbuilt(place: &Place, there: &dyn Fn() -> bool) -> Result<()> {
    match lock::watch(&place.build_lock(), busy::BRIEF_WAIT, there) {
        lock::Watched::Ready => Ok(()),
        lock::Watched::Held(holder) => Err(KbError::Building {
            holder,
            waited: busy::BRIEF_WAIT,
        }),
        lock::Watched::Free if there() => Ok(()),
        lock::Watched::Free => Err(KbError::NoIndex {
            again: place.current().is_some(),
        }),
    }
}

/// Whose index is asked for, under which build lock, and the test's seam.
struct Ask<'a> {
    place: &'a Place,
    held: Option<&'a lock::Held>,
    probe: &'a dyn Fn(&str),
}

/// What the stored index gave an attempt.
enum Stored {
    Use(Box<Opened>),
    /// The KB moved while the index was refreshed.
    Moved,
    /// There is none this build can read and refresh.
    Build,
}

/// The index the pointer names, refreshed to `snapshot` when it is behind.
fn stored(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    Ask { place, held, probe }: Ask<'_>,
    snapshot: &Snapshot,
) -> Result<Stored> {
    for _ in 0..place::RESOLVES {
        let Some(file) = place.current() else {
            return Ok(Stored::Build);
        };
        let mut conn = match existing(&file)? {
            Existing::Ready(conn) => conn,
            Existing::Unusable => return Ok(Stored::Build),
            // A rebuild replaced the pointer and unlinked the file between
            // the read of the pointer and the open.
            Existing::Gone => continue,
        };
        probe("opened");
        let opened = |conn, pin, state| {
            Box::new(Opened {
                conn,
                pin,
                state,
                file: Some(file.clone()),
            })
        };
        let outcome = match refresh::refresh(&mut conn, (ws, repo, git), snapshot, probe) {
            Ok(outcome) => outcome,
            // The file was replaced after it was opened: SQLite refuses a
            // write to a file that left its path. Nothing was written.
            Err(KbError::Sqlite(error)) if busy::moved(&error) => continue,
            Err(error) => return Err(error),
        };
        // A write waited briefly; the answer's reads wait as readers do.
        conn.busy_timeout(busy::READ_WAIT)?;
        return Ok(match outcome {
            refresh::Outcome::Current => {
                Stored::Use(opened(conn, snapshot.pin.clone(), IndexState::Fresh))
            }
            refresh::Outcome::Done(n) => {
                if std::env::var_os("WRITFOLD_KB_VERIFY").is_some_and(|v| v == "1") {
                    shadow(ws, repo, git, (&file, held), snapshot)?;
                }
                Stored::Use(opened(conn, snapshot.pin.clone(), IndexState::Refreshed(n)))
            }
            refresh::Outcome::Behind(pin, n) => {
                Stored::Use(opened(conn, pin, IndexState::Behind(n)))
            }
            refresh::Outcome::Moved => Stored::Moved,
            refresh::Outcome::Rebuild => Stored::Build,
        });
    }
    Ok(Stored::Build)
}

/// One observe-derive-recheck round; `None` when the KB moved meanwhile.
fn attempt(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    (place, probe): (&Place, &dyn Fn(&str)),
    force: bool,
) -> Result<Option<Opened>> {
    let mut snapshot = super::first_look(ws, repo, git)?;
    if !force {
        match stored(
            ws,
            repo,
            git,
            Ask {
                place,
                held: None,
                probe,
            },
            &snapshot,
        )? {
            Stored::Use(opened) => return Ok(Some(*opened)),
            Stored::Moved => return Ok(None),
            Stored::Build => {}
        }
    }
    // One process builds; the others wait, and use what it built as soon
    // as the pointer names it.
    let seen = place.current();
    let there = || {
        !force
            && place
                .current()
                .is_some_and(|now| Some(&now) != seen.as_ref())
    };
    if ws.hook && !force {
        return unbuilt(place, &there).map(|()| None);
    }
    let held = match building(place, if force { "rebuild" } else { "build" }, &there)? {
        Building::Go(held) => held,
        // A new observation, and the index the pointer names now.
        Building::Ready => return Ok(None),
    };
    if let Some(held) = &held {
        // Whoever held the lock before may have built what this one needs.
        if held.waited {
            snapshot = observe(ws, repo, git)?;
        }
        if !force {
            match stored(
                ws,
                repo,
                git,
                Ask {
                    place,
                    held: Some(held),
                    probe,
                },
                &snapshot,
            )? {
                Stored::Use(opened) => return Ok(Some(*opened)),
                Stored::Moved => return Ok(None),
                Stored::Build => {}
            }
        }
        place.sweep();
    }
    let built = build(ws, repo, git, place, snapshot)?;
    drop(held);
    Ok(built)
}

/// Build the index of `snapshot` and put it in place; `None` when the KB
/// moved meanwhile. The caller holds the build lock, where there is one.
fn build(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    place: &Place,
    snapshot: Snapshot,
) -> Result<Option<Opened>> {
    let temporary = place.temporary("rebuild");
    let _partial = super::partial::Partial(&temporary);
    build_file(&temporary, inputs(&ws.root, listed(repo, git)?), &snapshot)?;
    let moved = observe(ws, repo, git)?.pin.digest != snapshot.pin.digest;
    if !matches!(derived(moved), Publish::Replace) {
        return Ok(None);
    }
    let file = place.put(&temporary, place::SWAP_WAIT)?;
    Ok(Some(Opened {
        conn: connect(&file)?,
        pin: snapshot.pin,
        state: IndexState::Rebuilt,
        file: Some(file),
    }))
}

/// The index file the pointer names now.
pub fn current(repo: &Repo) -> Result<Option<PathBuf>> {
    Ok(Place::of(repo)?.current())
}

/// Rebuild because the index file `bad` is damaged (#1223), unless
/// another process has replaced it since: `false` then. Every process
/// that met the damage asks for this, and the build lock makes it one
/// rebuild: the others find the pointer moved, while they wait or once
/// they hold the lock.
pub fn replace_damaged(ws: &Workspace, git: &GitExecutable<'_>, bad: &Path) -> Result<bool> {
    let Some(repo) = &ws.repo else {
        return Ok(false);
    };
    let place = Place::of(repo)?;
    let replaced = || place.current().as_deref() != Some(bad);
    let held = match building(&place, "rebuild", &replaced)? {
        Building::Go(held) => held,
        Building::Ready => return Ok(false),
    };
    if replaced() {
        return Ok(false);
    }
    if held.is_some() {
        place.sweep();
    }
    for _ in 0..ATTEMPTS {
        let snapshot = observe(ws, repo, git)?;
        if build(ws, repo, git, &place, snapshot)?.is_some() {
            return Ok(true);
        }
    }
    Err(KbError::Refused(
        "the KB kept changing while the index was rebuilt; try again".into(),
    ))
}

/// A hook's read of the index, within [`busy::BRIEF_WAIT`]. `Ok(None)`
/// when there is no index and nobody is building one: the hook's part is
/// then left out. An index that is busy ([`KbError::Busy`]), being built
/// ([`KbError::Building`]) or unreadable is an error, which the hook says
/// ([`busy::why`]): silence would read as nothing to report.
pub fn peek(repo: &Repo) -> Result<Option<Connection>> {
    let Ok(place) = Place::of(repo) else {
        return Ok(None);
    };
    for _ in 0..place::RESOLVES {
        let Some(file) = place.current() else { break };
        match busy::peek(&file) {
            Ok(conn) => return Ok(Some(conn)),
            // A rebuild replaced it between the pointer and the open.
            Err(_) if !file.exists() => {}
            Err(error) => return Err(error.into()),
        }
    }
    match lock::watch(&place.build_lock(), Duration::ZERO, &|| false) {
        lock::Watched::Held(holder) => Err(KbError::Building {
            holder,
            waited: Duration::ZERO,
        }),
        lock::Watched::Free | lock::Watched::Ready => Ok(None),
    }
}

/// `WRITFOLD_KB_VERIFY=1`: compare every refresh with a rebuild; on a
/// mismatch the rebuild replaces the index and the call fails.
fn shadow(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    (file, held): (&Path, Option<&lock::Held>),
    snapshot: &Snapshot,
) -> Result<()> {
    let report = verify::against_rebuild(ws, repo, git, (file, held), snapshot, (&|| {}, &|| {}))?;
    match (report.replaced, report.first_difference()) {
        (true, Some(difference)) => Err(KbError::Mismatch(format!(
            "refresh differs from a rebuild at {difference}; the index was rebuilt"
        ))),
        _ => Ok(()),
    }
}

/// A read-write connection that waits up to [`busy::READ_WAIT`] for another
/// process's write. A write on it waits [`busy::BRIEF_WAIT`].
pub fn connect(file: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.busy_timeout(busy::READ_WAIT)?;
    Ok(conn)
}

enum Existing {
    Ready(Connection),
    /// No file at this name.
    Gone,
    /// Not an index this build can read.
    Unusable,
}

/// The index at `file` when it was built by this schema and extractor. A
/// busy one is an error, never a reason to rebuild ([`busy`]).
fn existing(file: &Path) -> Result<Existing> {
    let conn = match connect(file) {
        Ok(conn) => conn,
        Err(_) if !file.exists() => return Ok(Existing::Gone),
        Err(error) => return Err(error),
    };
    let read = |key: &str| -> rusqlite::Result<Option<String>> {
        conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
    };
    let matches = || -> rusqlite::Result<bool> {
        Ok(read("schema")?.as_deref() == Some(schema::SCHEMA)
            && read("extractor")?.as_deref() == Some(schema::EXTRACTOR)
            && read("dirty_set")?.is_some())
    };
    match matches() {
        Ok(true) => Ok(Existing::Ready(conn)),
        Ok(false) => Ok(Existing::Unusable),
        Err(error) if busy::unusable(&error) => Ok(Existing::Unusable),
        Err(error) => Err(error.into()),
    }
}

/// SQLite's own check of the index the pointer names (#1223): `false`
/// when it finds the file damaged. With no index there is nothing stored
/// to be damaged. It reads the whole file, about a second for each
/// 100 MiB, so it is asked only once a command has failed twice.
pub fn sound(repo: &Repo) -> Result<bool> {
    let Some(file) = Place::of(repo)?.current() else {
        return Ok(true);
    };
    let conn = match connect(&file) {
        Ok(conn) => conn,
        Err(_) if !file.exists() => return Ok(true),
        Err(error) => return Err(error),
    };
    match conn.query_row("PRAGMA integrity_check(1)", [], |r| r.get::<_, String>(0)) {
        Ok(said) => Ok(said == "ok"),
        Err(error) if busy::damaged(&error) => Ok(false),
        Err(error) => Err(error.into()),
    }
}
