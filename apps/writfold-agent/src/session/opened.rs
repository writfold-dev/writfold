//! A session's journal, opened under its lock, and the engine resumed from
//! it (#470, #849).
use crate::{
    absent::{self, Sitting},
    core_policy::CorePolicy,
    journal,
};
use std::io::{self, Write};
use std::path::Path;
use writfold_core::native::absent::Sat;
use writfold_harness::{drive::Driver, engine::Engine, event::Command, port::Model};
use writfold_harness_view::scene::Scene;
use writfold_kb::guard::ledger;

/// The session's journal, opened and locked, and its engine resumed from
/// it. What moved while the session was closed is said, and the journal
/// says where it stands now.
pub(crate) fn journaled(
    policy: &mut CorePolicy,
    session: &str,
    driver: &mut Driver,
    (model, out, sitting): (&mut dyn Model, &mut impl Write, Sitting),
) -> io::Result<(Engine, Vec<Command>, journal::FileJournal)> {
    let git_dir = (policy.ws.repo.as_ref())
        .map(|repo| repo.git_dir.clone())
        .ok_or_else(|| {
            io::Error::other("the session cannot start: no Git directory to keep its journal in")
        })?;
    let at = journal::path(&git_dir, session);
    if !at.exists() && lost_history(policy, session) {
        return Err(io::Error::other(format!(
            "the session cannot resume: its journal {} is missing, but the session ledger shows it ran; its local history is lost; next: start a new session",
            at.display()
        )));
    }
    let (mut file, read) = journal::FileJournal::open(&at).map_err(|why| {
        let next = match why {
            journal::Refused::Held => "leave it there first, or start a new session",
            journal::Refused::Damaged(..) => "its history is unknown; start a new session",
            journal::Refused::Unreadable(_) => "make it readable, or start a new session",
        };
        let why = format!(
            "session {session} cannot open: {why}; journal {}; next: {next}",
            at.display()
        );
        // With no operator, what cannot be read counts as a person's.
        match sitting.operator() {
            true => io::Error::other(why),
            false => io::Error::other(absent::Refused(why)),
        }
    })?;
    // Decided on what was read under the lock, before anything is written
    // or replayed (#1072).
    let now = policy.stands();
    let rows = read.as_ref().map(|read| &read.rows[..]);
    if sitting.operator() {
        if rows.is_some_and(|rows| absent::sat(rows) == Sat::Program) {
            writeln!(out, "{}", absent::MET)?;
        }
    } else {
        let others = || crate::sessions::others_open(&at, &now.tree);
        if let Err(why) = absent::starts(session, rows, sitting, others) {
            // An empty journal would count as a person's from now on.
            if rows.is_none() {
                std::fs::remove_file(&at)?;
            }
            return Err(io::Error::other(why));
        }
    }
    let then = read.as_ref().and_then(|read| read.stood().cloned());
    let (engine, first) = match read {
        Some(read) => {
            let (engine, first) = resume((&at, read), (&policy.ws, session), driver, (model, out))?;
            policy.recall(&first);
            (engine, first)
        }
        None => {
            let (engine, first) = Engine::new();
            (engine.with_digest(crate::digest::of), first)
        }
    };
    for line in then.map(|then| now.moved(&then)).unwrap_or_default() {
        writeln!(out, "{line}")?;
    }
    file.stand(now).map_err(io::Error::other)?;
    Ok((engine, first, file))
}

/// Whether the session's own ledger shows it did something: then a journal
/// that is not there is lost local history, never a new session.
fn lost_history(policy: &CorePolicy, session: &str) -> bool {
    ledger::path(&policy.ws, session)
        .and_then(|path| std::fs::metadata(path).ok())
        .is_some_and(|meta| meta.len() > 0)
}

/// The engine for a resumed session: the journal's events replayed (#470).
/// Replay carries nothing out. A call journaled as about to run with no
/// return is uncertain and is never run again; a turn the journal left in
/// progress is closed by an interrupt, queued first so the journal records
/// it.
fn resume(
    (at, read): (&Path, journal::Read),
    (ws, session): (&writfold_kb::workspace::Workspace, &str),
    driver: &mut Driver,
    (model, out): (&mut dyn Model, &mut impl Write),
) -> io::Result<(Engine, Vec<Command>)> {
    let calls: Vec<_> = read.intents.iter().map(|(call, ..)| *call).collect();
    let open = writfold_harness::replay::uncertain(&calls, &read.events);
    // Configured as the live session was: the digest is the host's, and
    // everything else it said is in the journal as `Configure` events.
    let (fresh, first) = Engine::new();
    let (engine, commands) = writfold_harness::replay::replay_in(
        fresh.with_digest(crate::digest::of),
        first,
        read.events,
        model,
    );
    writeln!(
        out,
        "resumed {} events from {}",
        engine.applied(),
        at.display()
    )?;
    if read.torn {
        writeln!(
            out,
            "the journal's last line was cut short by a crash and was left out"
        )?;
    }
    let kept = engine.kept_folders();
    if !kept.is_empty() {
        writeln!(
            out,
            "still shown read-only, as approved: {} · /forget N drops an approval (/status lists them)",
            kept.join(" ")
        )?;
    }
    for (call, tool, subject) in read.intents.iter().filter(|(call, ..)| open.contains(call)) {
        let (word, left) = if engine.may_have_changed(*call) {
            ("uncertain", "may have taken effect")
        } else {
            ("stopped", "could not write, only its output is unknown")
        };
        writeln!(
            out,
            "{word}: call {} {tool} {subject} {left}; it is not run again",
            call.0
        )?;
    }
    for done in crate::attempts::reconcile(ws, session, &open) {
        journal::append_reconciled(at, done.call, &done.receipt).map_err(io::Error::other)?;
        writeln!(
            out,
            "reconciled: call {} filed {}; it is not run again",
            done.call.0, done.receipt
        )?;
    }
    for event in writfold_harness::replay::close(&engine) {
        driver.push(event);
    }
    // What is counted as uncertain now is from an earlier sitting (#972).
    driver.push(writfold_harness::event::Event::Uncertain(
        writfold_harness::event::Count::Carried,
    ));
    Ok((engine, commands))
}

/// The scene of what a resume shows again.
pub(super) fn shown(first: Vec<Command>) -> Scene {
    let mut scene = Scene::default();
    for command in first {
        if let Command::Show(view) = command {
            scene.apply(&view);
        }
    }
    scene
}
