//! A hook's view of the index at its own observation of the KB (#1285).
//!
//! A hook of the guard that finds the index behind the KB reads the
//! stored index and, in front of it, the rows of the files that differ,
//! derived in memory: it takes no write lock and stores nothing. What
//! decides whether that is right is equality: after random edits, and
//! without a refresh, every table of the view holds the rows that a
//! build of the KB as it is holds. A table the view does not cover
//! cannot be read through it.
//!
//! The seams of `index::lens::open`: `path` before each path is read,
//! `viewed` when the files that differ are read and the KB is not yet
//! observed again, `looked` before the read transaction, `begun` in it
//! and `scanned` when the view is made.
mod support;

use rusqlite::Connection;
use rusqlite::types::Value;
use std::cell::{Cell, RefCell};
use std::time::Duration;
use support::edits::{Rng, asset, keyed, step, write};
use support::index::built;
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::index::lens::{Probe, Unseen};
use writfold_kb::index::schema::CANONICAL;
use writfold_kb::index::wait::Whole;
use writfold_kb::index::{self, Opened};

/// A view, or why there is none.
type Sight = Result<Opened, Unseen>;
use writfold_kb::workspace::{GitTool, discover};

const LONG: Duration = Duration::from_secs(60);

/// The tables of the view, and those it does not answer for.
const COVERED: [&str; 8] = [
    "files",
    "claims",
    "claim_aliases",
    "records",
    "aliases",
    "dups",
    "sections",
    "citations",
];
const SHUT: [&str; 6] = ["refs", "edges", "fts", "names", "tri", "cite_checks"];
const META: &str =
    "SELECT key, value FROM meta WHERE key IN ('pin', 'head', 'dirty', 'dirty_set') ORDER BY key";

/// The view of a hook of the guard, when there is one.
fn view(w: &World, probe: &dyn Fn(&str)) -> TestResult<Option<Opened>> {
    view_within(w, LONG, probe)
}

/// The view of a hook of the guard that has `time` for its work.
fn view_within(w: &World, time: Duration, probe: &dyn Fn(&str)) -> TestResult<Option<Opened>> {
    let seam = |step: &str| {
        probe(step);
        Ok(())
    };
    match sight(w, time, &seam)? {
        Ok(opened) => Ok(Some(opened)),
        Err(Unseen::Failed(error)) => Err(error.into()),
        Err(_) => Ok(None),
    }
}

/// What a hook of the guard with `time` for its work gets for a view.
fn sight(w: &World, time: Duration, probe: Probe<'_>) -> TestResult<Sight> {
    let mut ws = discover(Some(&w.kb), &w.base)?;
    ws.hook = true;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let hook = Whole::begin(Some(time));
    let sight = index::lens::open(&ws, &git, (true, index::lens::BYTES), probe);
    drop(hook);
    Ok(sight)
}

/// A build of the KB as it is, in a file of its own.
fn rebuilt(w: &World) -> TestResult<Connection> {
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let repo = ws.repo.as_ref().ok_or("the KB is under Git")?;
    let snapshot = index::observe(&ws, repo, &git)?;
    let file = w.base.join("rebuilt.sqlite");
    let inputs = index::inputs(&ws.root, index::listed(repo, &git)?);
    index::build_file(&file, inputs, &snapshot)?;
    Ok(Connection::open(file)?)
}

fn rows(conn: &Connection, select: &str) -> TestResult<Vec<Vec<Value>>> {
    let mut statement = conn.prepare(select)?;
    let width = statement.column_count();
    let mut read = statement.query([])?;
    let mut found = Vec::new();
    while let Some(row) = read.next()? {
        let values: rusqlite::Result<Vec<Value>> = (0..width).map(|c| row.get(c)).collect();
        found.push(values?);
    }
    Ok(found)
}

/// The pin the stored index names.
fn stored(w: &World) -> TestResult<String> {
    let conn = Connection::open(w.index()?)?;
    Ok(conn.query_row("SELECT value FROM meta WHERE key = 'pin'", [], |r| r.get(0))?)
}

/// Every table of the view against a build of the KB as it is.
fn equal(w: &World, opened: &Opened, said: &str) -> TestResult {
    let rebuilt = rebuilt(w)?;
    for (table, select, _) in CANONICAL {
        if COVERED.contains(&table) {
            let (through, built) = (rows(&opened.conn, select)?, rows(&rebuilt, select)?);
            if through != built {
                let at = through.iter().zip(&built).position(|(a, b)| a != b);
                let at = at.unwrap_or(through.len().min(built.len()));
                return Err(format!(
                    "{said}: {table} differs at row {at}: the view has {:?}, a build has {:?}",
                    through.get(at),
                    built.get(at)
                )
                .into());
            }
        }
    }
    assert_eq!(rows(&opened.conn, META)?, rows(&rebuilt, META)?, "{said}");
    let pin: String =
        rebuilt.query_row("SELECT value FROM meta WHERE key = 'pin'", [], |r| r.get(0))?;
    assert_eq!(opened.pin.digest, pin, "{said}");
    Ok(())
}

#[test]
fn the_view_equals_a_build_across_random_edit_sequences() -> TestResult {
    let (mut viewed, mut behind_by_many) = (0_usize, 0_usize);
    for seed in 1..=4u64 {
        let w = world(&[])?;
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        w.run(&w.request(Verb::IndexStatus))?;
        let (mut history, mut since) = (Vec::new(), 0_usize);
        for n in 0..36 {
            history.push(match rng.below(2) {
                0 => step(&w, &mut rng, n)?,
                _ => keyed(&w, &mut rng, n)?,
            });
            since += 1;
            let said = format!("seed {seed} after {history:?}");
            let before = stored(&w)?;
            match view(&w, &|_| {})? {
                Some(opened) => {
                    equal(&w, &opened, &said)?;
                    viewed += 1;
                    behind_by_many += usize::from(since > 1);
                }
                // No view only when the index is at the KB.
                None => equal(&w, &plain(&w)?, &said)?,
            }
            assert_eq!(stored(&w)?, before, "{said}: the view stored something");
            // Now and then a command brings the index up to the KB.
            if rng.below(4) == 0 {
                w.run(&w.request(Verb::IndexStatus))?;
                since = 0;
            }
        }
    }
    assert!(viewed > 80, "only {viewed} views");
    assert!(
        behind_by_many > 40,
        "only {behind_by_many} views over more than one step"
    );
    Ok(())
}

/// The stored index as it is, with no view: equal to a build only when
/// it is at the KB.
fn plain(w: &World) -> TestResult<Opened> {
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let repo = ws.repo.as_ref().ok_or("the KB is under Git")?;
    let snapshot = index::observe(&ws, repo, &git)?;
    Ok(Opened {
        conn: Connection::open(w.index()?)?,
        pin: snapshot.pin,
        state: index::IndexState::Fresh,
        file: None,
        taken: None,
    })
}

/// A table the view does not answer for cannot be read through it, by
/// its name or through a query that joins it; the stored tables behind
/// it can still be named with their schema, which no reader does.
#[test]
fn a_table_outside_the_view_cannot_be_read_through_it() -> TestResult {
    let (w, _file, _place) = built()?;
    write(&w.kb, "notes/outside.md", "# Outside\n\nharbor-api\n")?;
    let opened = view(&w, &|_| {})?.ok_or("no view")?;
    for table in SHUT {
        let read = opened
            .conn
            .prepare(&format!("SELECT count(*) FROM {table}"));
        let said = read.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(said.contains("no hook's view covers"), "{table}: {said}");
    }
    let joined = "SELECT count(*) FROM records r JOIN edges e ON e.src = r.id";
    assert!(opened.conn.prepare(joined).is_err());
    let count = |sql: &str| opened.conn.query_row(sql, [], |r| r.get::<_, i64>(0));
    let (through, behind) = (
        count("SELECT count(*) FROM files")?,
        count("SELECT count(*) FROM main.files")?,
    );
    assert_eq!(through, behind + 1, "the new file is in the view only");
    Ok(())
}

/// The cases of the key tables that a random sequence may not reach: a
/// later claimant of an ID gives no alias, and a project that a file
/// claims without a title has its README's heading.
#[test]
fn a_later_claimant_gives_no_alias_and_a_claimed_project_has_its_readmes_heading() -> TestResult {
    let (w, _file, _place) = built()?;
    let status = "---\nphase: build\nowner: team-quay\n---\n\nNo heading here.\n";
    for (path, text) in [
        (
            "inventory/assets/gen-asset-1.json",
            &*asset(1, "first-only"),
        ),
        ("inventory/assets/zz-second-1.json", &*asset(1, "dup-only")),
        ("pier0/README.md", "# Pier Zero\n\nA project.\n"),
        ("pier0/STATUS.md", status),
    ] {
        write(&w.kb, path, text)?;
    }
    let opened = view(&w, &|_| {})?.ok_or("no view")?;
    equal(&w, &opened, "the keys")?;
    let found = |sql: &str| rows(&opened.conn, sql).map(|rows| rows.len());
    assert_eq!(
        found("SELECT 1 FROM aliases WHERE alias = 'first-only'")?,
        1
    );
    assert_eq!(found("SELECT 1 FROM aliases WHERE alias = 'dup-only'")?, 0);
    assert_eq!(
        found("SELECT 1 FROM dups WHERE path LIKE '%zz-second-1.json'")?,
        1
    );
    let titled = "SELECT 1 FROM records WHERE id = 'project:pier0' AND title = 'Pier Zero' AND path = 'pier0/STATUS.md'";
    assert_eq!(found(titled)?, 1);
    Ok(())
}

/// The view is made of the files as they were between two observations
/// that agree: an edit during the read makes the hook read again, a
/// file written and put back during the read does too, and so does a
/// file that was not there when the hook looked first.
#[test]
fn a_read_that_met_an_edit_is_done_again() -> TestResult {
    let first = "# During\n\nThe word is firstword, as it was first.\n";
    let meets: [(&str, &[(&str, &str)]); 3] = [
        (
            "an edit",
            &[("notes/during.md", "# During\n\nmiddleword\n")],
        ),
        (
            "an edit put back",
            &[
                ("notes/during.md", "# During\n\nmiddleword\n"),
                ("notes/during.md", first),
            ],
        ),
        ("a new file", &[("notes/new.md", "# New\n\nharbor-db\n")]),
    ];
    for (met, writes) in meets {
        let (w, _file, _place) = built()?;
        write(&w.kb, "notes/during.md", first)?;
        let (seams, failed) = (Cell::new(0_usize), RefCell::new(Vec::new()));
        let opened = view(&w, &|step| {
            seams.set(seams.get() + usize::from(step == "viewed"));
            if step == "viewed" && seams.get() == 1 {
                for (path, text) in writes {
                    let wrote = write(&w.kb, path, text);
                    failed
                        .borrow_mut()
                        .extend(wrote.err().map(|e| e.to_string()));
                }
            }
        })?;
        assert_eq!(*failed.borrow(), Vec::<String>::new());
        assert_eq!(seams.get(), 2, "{met}");
        equal(&w, &opened.ok_or("no view")?, met)?;
    }
    Ok(())
}

/// The index is written while the hook reads the files: the hook looks
/// at it again, finds it at the KB, and needs no view.
#[test]
fn an_index_written_meanwhile_is_looked_at_again() -> TestResult {
    let (w, _file, _place) = built()?;
    write(&w.kb, "notes/meanwhile.md", "# Meanwhile\n\nharbor-api\n")?;
    let (seams, failed) = (Cell::new(0_usize), RefCell::new(Vec::new()));
    let opened = view(&w, &|step| {
        if step != "viewed" {
            return;
        }
        seams.set(seams.get() + 1);
        let refreshed = w.run(&w.request(Verb::IndexStatus));
        failed
            .borrow_mut()
            .extend(refreshed.err().map(|e| e.to_string()));
    })?;
    assert_eq!(*failed.borrow(), Vec::<String>::new());
    assert_eq!(seams.get(), 1);
    assert!(opened.is_none(), "a view in front of an index at the KB");
    equal(&w, &plain(&w)?, "the index as stored")
}

/// More bytes of changed files than the bound are not derived for a
/// view, and a reader with a fact that was not tested through the view
/// gets none.
#[test]
fn a_change_of_more_than_the_bound_or_an_unlisted_reader_gets_no_view() -> TestResult {
    let (w, _file, _place) = built()?;
    let (small, more) = ("# Small\n\nharbor-api\n", "# More\n\nharbor-db\n");
    write(&w.kb, "notes/small.md", small)?;
    write(&w.kb, "notes/more.md", more)?;
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let bytes = u64::try_from(small.len() + more.len())?;
    let hook = Whole::begin(Some(LONG));
    let open = |listed, bound| index::lens::open(&ws, &git, (listed, bound), &|_| Ok(()));
    assert!(open(true, bytes).is_ok(), "at the bound");
    let past = open(true, bytes - 1);
    assert!(matches!(past, Err(Unseen::Large)), "past the bound");
    let unlisted = open(false, bytes);
    assert!(matches!(unlisted, Err(Unseen::Unasked)), "unlisted");
    drop(hook);
    assert_eq!(index::lens::BYTES, 64 * 1024 * 1024);
    Ok(())
}

/// A path the hook left as stored, because the index had its bytes, is
/// compared again in the read transaction of the decision: an index that
/// has it otherwise by then, at the same pin, makes the hook read again.
#[test]
fn a_file_left_as_stored_is_compared_again_in_the_read_transaction() -> TestResult {
    let (w, _file, _place) = built()?;
    // Not committed, and in the index: a path a hook reads and leaves.
    write(&w.kb, "notes/one.md", "# One\n\nharbor-api\n")?;
    w.run(&w.request(Verb::IndexStatus))?;
    write(&w.kb, "notes/two.md", "# Two\n\nharbor-db\n")?;
    let (seams, failed) = (Cell::new(0_usize), RefCell::new(Vec::new()));
    let opened = view(&w, &|step| {
        seams.set(seams.get() + usize::from(step == "viewed"));
        if step == "viewed" && seams.get() == 1 {
            let other = "UPDATE files SET sha256 = x'00' WHERE path = 'notes/one.md'";
            let wrote = w.index().and_then(|file| {
                let changed = Connection::open(file)?.execute(other, [])?;
                (changed == 1).then_some(()).ok_or("no such row".into())
            });
            failed
                .borrow_mut()
                .extend(wrote.err().map(|e| e.to_string()));
        }
    })?;
    assert_eq!(*failed.borrow(), Vec::<String>::new());
    assert_eq!(seams.get(), 2);
    equal(&w, &opened.ok_or("no view")?, "after the index changed")
}

/// A hook whose time ends while it reads the paths gets no view.
#[test]
fn a_hook_out_of_time_gets_no_view() -> TestResult {
    let (w, _file, _place) = built()?;
    write(&w.kb, "notes/late.md", "# Late\n\nharbor-api\n")?;
    let short = Duration::from_secs(4);
    let late = sight(&w, short, &|step| {
        if step == "path" {
            std::thread::sleep(short);
        }
        Ok(())
    })?;
    assert_eq!(late.err(), Some(Unseen::Late), "the read went on");
    Ok(())
}

/// The index leaves the pin the difference was taken from and comes back
/// to it while the view is put in place. What the view made from the stored
/// rows, the record of a project no file claims, is of the rows at that pin.
#[test]
fn a_view_is_made_from_the_rows_at_the_pin_it_checks() -> TestResult {
    let w = world(&[])?;
    let status = w.kb.join("harbor/STATUS.md");
    let readme = w.kb.join("quay/README.md");
    std::fs::create_dir_all(w.kb.join("quay"))?;
    std::fs::write(&readme, "# Quay\n")?;
    support::git(&w.kb, &["add", "-A"])?;
    support::git(&w.kb, &["commit", "-qm", "quay"])?;
    support::indexed(&w)?;
    let base = std::fs::read_to_string(&status)?;
    let edited = format!("{base}\nBehind the index.\n");
    std::fs::write(&status, &edited)?;
    let refresh = || {
        let made = w.run(&w.request(Verb::IndexStatus));
        assert!(made.is_ok_and(|(_, exit)| exit == 0));
    };
    let (rounds, armed) = (Cell::new(0), Cell::new(false));
    let seam = |step: &str| {
        // The index moves on after the last look at the KB ...
        if step == "looked" {
            rounds.set(rounds.get() + 1);
            armed.set(rounds.get() == 1);
            if armed.get() {
                assert!(std::fs::write(&readme, "# Elsewhere\n").is_ok());
                refresh();
            }
        }
        // ... and is back at its pin before the transaction reads it.
        if step == "scanned" && armed.replace(false) {
            assert!(std::fs::write(&readme, "# Quay\n").is_ok());
            assert!(std::fs::write(&status, &base).is_ok());
            refresh();
            assert!(std::fs::write(&status, &edited).is_ok());
        }
    };
    match view(&w, &seam)? {
        Some(opened) => equal(&w, &opened, "the index left its pin and came back"),
        // The check found the index gone from its pin, and at the KB: the
        // hook opens it as it is.
        None => {
            let pin = "SELECT value FROM meta WHERE key = 'pin'";
            let now: String = rebuilt(&w)?.query_row(pin, [], |r| r.get(0))?;
            assert_eq!(stored(&w)?, now);
            Ok(())
        }
    }
}

/// The seams one view passes are a path of the model: the list is
/// `ViewPath` of `spec/KbHookReadPath.tla`, and a probe of the model
/// reaches a round of exactly these (`KbHookReadPath.probe-ViewPath.cfg`,
/// #1498). The model reads the files that differ in one step.
#[test]
fn the_seams_of_a_view_are_a_path_of_the_model() -> TestResult {
    let model = concat!(env!("CARGO_MANIFEST_DIR"), "/../../spec/KbHookReadPath.tla");
    let model = std::fs::read_to_string(model)?;
    let list = (model.lines())
        .find_map(|line| line.strip_prefix("ViewPath == <<"))
        .ok_or("the model names no ViewPath")?;
    let path: Vec<&str> = (list.trim_end_matches(">>").split(','))
        .map(|name| name.trim().trim_matches('"'))
        .collect();
    let w = world(&[])?;
    support::indexed(&w)?;
    let status = w.kb.join("harbor/STATUS.md");
    let base = std::fs::read_to_string(&status)?;
    std::fs::write(&status, format!("{base}\nBehind the index.\n"))?;
    let seen = RefCell::new(Vec::new());
    let opened = view(&w, &|step| {
        let mut seen = seen.borrow_mut();
        if !(step == "path" && seen.last().is_some_and(|last| last == "path")) {
            seen.push(step.to_owned());
        }
    })?;
    assert!(opened.is_some(), "no view");
    assert_eq!(*seen.borrow(), path);
    Ok(())
}
