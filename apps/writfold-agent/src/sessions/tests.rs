//! The list of earlier sessions: whose they are, in what order, and which
//! of them cannot be opened.
use super::*;
use crate::journal::FileJournal;
use std::time::Duration;
use writfold_harness::{port::Journal, turn::Ended};

type TestResult = Result<(), String>;

fn text(why: impl std::fmt::Display) -> String {
    why.to_string()
}

/// A folder of journals for the work tree `/w`.
fn folder(name: &str) -> Result<(writfold_runtime::testdir::Dir, Folder), String> {
    let dir = writfold_runtime::testdir::Dir::new(name).map_err(text)?;
    let folder = Folder {
        git_dir: dir.to_path_buf(),
        tree: "/w".into(),
    };
    Ok((dir, folder))
}

/// Write session `id` of `tree`, last written `at` seconds after the epoch.
fn write(
    folder: &Folder,
    (id, tree, at): (&str, &str, u64),
    events: &[Event],
) -> Result<FileJournal, String> {
    let path = folder.path(id);
    let (mut journal, _) = FileJournal::open(&path).map_err(text)?;
    journal.stand(Stood {
        tree: tree.into(),
        run: format!("run-of-{id}"),
        ..Stood::default()
    })?;
    for event in events {
        journal.applied(event)?;
    }
    let file = std::fs::File::open(&path).map_err(text)?;
    file.set_modified(UNIX_EPOCH + Duration::from_secs(at))
        .map_err(text)?;
    Ok(journal)
}

fn prompt(words: &str) -> Event {
    Event::Prompt {
        agent: AgentId::MAIN,
        text: words.into(),
        blocks: Vec::new(),
    }
}

fn end(how: Option<Ended>) -> Event {
    Event::SessionEnd { how }
}

#[test]
fn the_list_is_this_trees_sessions_the_last_written_first() -> TestResult {
    let (_dir, folder) = folder("sessions-list")?;
    let settled = Some(Ended::Settled);
    write(
        &folder,
        ("old", "/w", 100),
        &[prompt("first"), end(settled)],
    )?;
    write(&folder, ("other", "/elsewhere", 900), &[prompt("not ours")])?;
    write(&folder, ("empty", "/w", 800), &[end(None)])?;
    write(
        &folder,
        ("cut", "/w", 300),
        &[prompt("a"), end(settled), prompt("b")],
    )?;
    // Opened again and left without a turn: it ended as it had.
    write(
        &folder,
        ("again", "/w", 200),
        &[prompt("OPENAI_API_KEY=x"), end(settled), end(None)],
    )?;
    write(&folder, ("own", "/w", 999), &[prompt("me")])?;
    let held = write(&folder, ("held", "/w", 700), &[prompt("busy")])?;
    write(&folder, ("bad", "/w", 600), &[prompt("x")])?;
    let mut bytes = std::fs::read(folder.path("bad")).map_err(text)?;
    bytes.extend_from_slice(b"{broken\n{}\n");
    std::fs::write(folder.path("bad"), bytes).map_err(text)?;
    let (found, older) = folder.list("own");
    let mut rows: Vec<_> = (found.iter())
        .map(|row| {
            let first = row.first.as_deref().unwrap_or("-");
            let end = row.off.as_deref().unwrap_or(&row.end);
            (row.id.as_str(), row.prompts, first, end)
        })
        .collect();
    // Written just now, so it is the newest of them.
    assert_eq!(rows.remove(0).3, "the journal is damaged at line 3");
    assert_eq!(
        rows,
        [
            ("held", 0, "-", "open in another terminal"),
            ("cut", 2, "a", "interrupted"),
            ("again", 1, "(hidden: looks like a secret)", "settled"),
            ("old", 1, "first", "settled"),
        ]
    );
    assert_eq!(older, 0);
    assert_eq!(
        folder.latest(true),
        Some(("own".into(), "run-of-own".into()))
    );
    drop(held);
    assert_eq!(folder.check("held"), Ok("run-of-held".into()));
    Ok(())
}

#[test]
fn a_session_that_cannot_be_opened_says_why() -> TestResult {
    let (_dir, folder) = folder("sessions-check")?;
    let _held = write(&folder, ("held", "/w", 1), &[prompt("x")])?;
    write(&folder, ("theirs", "/elsewhere", 1), &[prompt("x")])?;
    std::fs::write(folder.path("bad"), "{broken\n").map_err(text)?;
    for (id, want) in [
        ("held", "session held cannot open: open in another terminal"),
        (
            "theirs",
            "session theirs cannot open: it is of the work tree /elsewhere",
        ),
        (
            "bad",
            "session bad cannot open: the journal is damaged at line 1",
        ),
        ("nope", "no session nope in this work tree"),
        ("../x", "no session ../x in this work tree"),
    ] {
        assert_eq!(folder.check(id), Err(want.to_owned()));
    }
    assert_eq!(folder.latest(true), None);
    Ok(())
}

#[test]
fn only_the_newest_are_listed_and_the_rest_are_counted() -> TestResult {
    let (_dir, folder) = folder("sessions-many")?;
    for at in 0..MOST as u64 + 3 {
        write(&folder, (&format!("s{at}"), "/w", at), &[prompt("x")])?;
    }
    let (found, older) = folder.list("none");
    assert_eq!((found.len(), older), (MOST, 3));
    assert_eq!(found.first().map(|row| row.id.as_str()), Some("s52"));
    // `date` gives `01 Jan 00:00`, or the time in UTC, saying so.
    assert!(found.iter().all(|row| row.when.len() >= 12), "{found:?}");
    Ok(())
}

/// A sitting's own mark: whether an operator was there.
fn sitting(operator: bool) -> Event {
    Event::Configure(Box::new(writfold_harness::event::Setup {
        standings: Default::default(),
        own_trees: false,
        former_addresses: false,
        no_operator: !operator,
        requests: None,
        compact: None,
    }))
}

/// What a program that asks to go on with `id` is told, if it may not.
fn refusal(folder: &Folder, id: &str) -> Result<Option<String>, String> {
    let read = crate::journal::read(&folder.path(id))?.ok_or("no journal")?;
    Ok(crate::absent::goes_on(id, &read.rows)
        .err()
        .map(|why| why.0))
}

#[test]
fn a_program_goes_on_only_with_a_session_no_person_sat_at() -> TestResult {
    let (_dir, folder) = folder("sessions-absent")?;
    let program = [sitting(false), prompt("review"), end(None)];
    write(&folder, ("program", "/w", 100), &program)?;
    let person = [sitting(true), prompt("mine"), end(None)];
    write(&folder, ("person", "/w", 200), &person)?;
    // Opened at a terminal afterwards, and left without a word.
    let taken = [sitting(false), prompt("review"), sitting(true)];
    write(&folder, ("taken", "/w", 300), &taken)?;
    // From before a sitting said who it was, and one that says nothing.
    write(
        &folder,
        ("old", "/w", 50),
        &[prompt("then"), sitting(false)],
    )?;
    write(&folder, ("silent", "/w", 60), &[])?;
    assert_eq!(refusal(&folder, "program")?, None);
    for id in ["person", "taken", "old", "silent"] {
        let why = refusal(&folder, id)?.ok_or(format!("{id} goes on"))?;
        assert_eq!(
            why,
            format!(
                "session {id} was opened at a terminal; a sitting with no operator \
                 continues only its own sessions; next: start a new one"
            )
        );
    }
    // A bare resume stays on its side, whatever was written last.
    let last = |operator| folder.latest(operator).map(|(id, _)| id);
    assert_eq!(last(true), Some("taken".into()));
    assert_eq!(last(false), Some("program".into()));
    let (rows, _) = folder.list("none");
    let marked: Vec<&str> = (rows.iter())
        .filter(|row| row.program)
        .map(|row| row.id.as_str())
        .collect();
    assert_eq!(marked, ["program"]);
    Ok(())
}

/// The intent of call `id`, as a session journals it before the call runs.
fn intent(journal: &mut FileJournal, id: u64) -> TestResult {
    use writfold_harness::tool::{Allowed, Call, Kind};
    let call = Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: writfold_harness::id::CallId(id),
        agent: AgentId::MAIN,
        tool: "kb".into(),
        kind: Kind::Kb,
        subject: "gate run quick".into(),
        args: String::new(),
    };
    journal.intent(&call, &Allowed::host(Vec::new()))
}

#[test]
fn a_call_a_resume_reconciled_is_not_counted_as_uncertain_and_one_it_did_not_is() -> TestResult {
    let (_dir, folder) = folder("sessions-reconciled")?;
    // Killed between an intent and its return; a resume reconciled the call.
    let mut settled = write(&folder, ("settled", "/w", 200), &[prompt("run the gate")])?;
    intent(&mut settled, 7)?;
    drop(settled);
    journal::append_reconciled(
        &folder.path("settled"),
        writfold_harness::id::CallId(7),
        "runs/r/gates/quick-1.json",
    )?;
    // Two calls were cut; the resume could settle one of them.
    let mut half = write(&folder, ("half", "/w", 100), &[prompt("run both")])?;
    intent(&mut half, 7)?;
    intent(&mut half, 8)?;
    drop(half);
    journal::append_reconciled(
        &folder.path("half"),
        writfold_harness::id::CallId(7),
        "runs/r/gates/quick-1.json",
    )?;
    let (found, _) = folder.list("none");
    let mut ends: Vec<_> = (found.iter())
        .map(|row| (row.id.as_str(), row.end.as_str()))
        .collect();
    ends.sort_unstable();
    assert_eq!(
        ends,
        [("half", "1 uncertain call"), ("settled", "interrupted")]
    );
    Ok(())
}

/// A session whose last turn ran out of requests is listed so, and one that
/// went on after it is not (#1581).
#[test]
fn a_session_out_of_requests_is_listed_so() -> TestResult {
    use writfold_harness::port::Journal as _;
    let (_dir, folder) = folder("sessions-allowance")?;
    let cut = Some(Ended::Interrupted);
    let mut out = write(&folder, ("out", "/w", 200), &[prompt("go")])?;
    out.out_of_requests(100)?;
    out.applied(&end(cut))?;
    let mut on = write(&folder, ("on", "/w", 100), &[prompt("go")])?;
    on.out_of_requests(100)?;
    on.applied(&prompt("go on"))?;
    on.applied(&end(Some(Ended::Settled)))?;
    drop((out, on));
    let (found, _) = folder.list("own");
    let mut ends: Vec<(&str, &str)> = (found.iter())
        .map(|row| (row.id.as_str(), row.end.as_str()))
        .collect();
    ends.sort_unstable();
    assert_eq!(ends, [("on", "settled"), ("out", "out of requests")]);
    Ok(())
}

/// A session whose open goal ran out of requests is listed as `held · out of requests` (#1604).
#[test]
fn an_open_goal_out_of_requests_is_listed_as_held() -> TestResult {
    use writfold_harness::port::Journal as _;
    let (_dir, folder) = folder("sessions-goal-held")?;
    let mut g = write(&folder, ("goalout", "/w", 300), &[prompt("go")])?;
    let stated = writfold_harness_view::goal::Stated {
        words: "all tests pass".into(),
        until: Some("cargo test".into()),
        requests: 10,
        stops: 8,
        ..writfold_harness_view::goal::Stated::default()
    };
    g.log().goal(&crate::goal::Happened::Set {
        stated,
        starts: false,
    })?;
    g.log().goal(&crate::goal::Happened::Left(0))?;
    g.applied(&end(Some(Ended::Settled)))?;
    drop(g);
    let (found, _) = folder.list("own");
    assert_eq!(
        found.first().map(|r| (r.id.as_str(), r.end.as_str())),
        Some(("goalout", "held · out of requests"))
    );
    Ok(())
}
