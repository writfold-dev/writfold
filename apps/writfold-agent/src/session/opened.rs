//! A session's journal, opened under its lock, and the engine resumed from
//! it (#470, #849).
use crate::theme::Theme;
use crate::{absent, core_policy::CorePolicy, journal};
use std::io::{self, Write};
use std::path::Path;
use writfold_core::native::absent::Sat;
use writfold_harness::{
    drive::Driver,
    engine::Engine,
    event::{Command, Count, Event, View},
    port::Model,
};
use writfold_harness_view::scene::Scene;
use writfold_kb::guard::ledger;

/// Report cut-off multi-file/ref changes read-only on startup without writing (#1736, #1737).
fn recover_open_changes(
    open_changes: Vec<journal::change::OpenChange>,
    policy: &CorePolicy,
    file: &mut journal::FileJournal,
    out: &mut impl Write,
) -> io::Result<Vec<Command>> {
    let git_dir = policy.ws.repo.as_ref().map(|r| r.git_dir.as_path());
    let mut notices = Vec::new();
    for open in open_changes {
        let (text, recovered) = if open.cells.iter().any(|c| c.canonical.starts_with("ref:")) {
            let (_, text, recovered) = journal::change::recover_after(&open, git_dir);
            (text, recovered)
        } else {
            journal::change::recover(&open)
        };
        for cell in recovered {
            match cell.digest {
                Some(bytes) => {
                    policy
                        .seen
                        .recovered_new(cell.agent, &cell.canonical, bytes, cell.whole);
                }
                None => policy.seen.deleted(cell.agent, &cell.canonical),
            }
        }
        crate::theme::write_line(out, &Theme::detect(), &text)?;
        notices.push(Command::Show(View::Notice {
            agent: writfold_harness::id::AgentId::MAIN,
            text,
        }));
        file.close_change(open.call).map_err(io::Error::other)?;
    }
    Ok(notices)
}

fn restore_resumed_goal(
    operator: bool,
    read: Option<&journal::Read>,
    policy: &mut CorePolicy,
    file: &mut journal::FileJournal,
    model: &mut dyn Model,
) -> Option<(writfold_harness_view::goal::Stated, Option<u64>)> {
    if !operator {
        return None;
    }
    let info = read.and_then(journal::Read::goal_with_left);
    match &info {
        Some((stated, left)) => policy.goal.restore_with_left(Some(stated.clone()), *left),
        None => policy.goal.restore(None),
    }
    file.hears(policy.goal.clone());
    model.claims(policy.goal.flag());
    info
}

fn attach_pictures_to_model(
    pictures: &crate::pictures::Pictures,
    file: &journal::FileJournal,
    model: &mut dyn Model,
) {
    pictures.attach_journal(std::sync::Arc::new(file.log()));
    if let Some(openai) = model
        .as_any_mut()
        .and_then(|a| a.downcast_mut::<crate::provider::OpenAi>())
    {
        crate::provider::pictures::set_pictures(openai, pictures.clone());
        crate::provider::withhold::attach_journal(openai, std::sync::Arc::new(file.log()));
    }
}

fn push_recovered_notices(
    model: &mut dyn Model,
    recovered: &crate::pictures::Recovered,
    text_withheld: &[journal::withhold::TextWithheld],
    notices: &mut Vec<Command>,
) {
    if let Some(openai) = model
        .as_any_mut()
        .and_then(|a| a.downcast_mut::<crate::provider::OpenAi>())
    {
        crate::provider::withhold::recover_withheld(openai, text_withheld);
        for (agent, taken) in crate::provider::pictures::recover_pictures(openai, recovered) {
            notices.push(Command::Show(writfold_harness::event::taken_out_view(
                agent, &taken,
            )));
        }
    }
}

/// The session's journal, opened and locked, and its engine resumed from
/// it. What moved while the session was closed is said, and the journal
/// says where it stands now.
pub(crate) fn journaled(
    policy: &mut CorePolicy,
    pictures: &crate::pictures::Pictures,
    session: &str,
    driver: &mut Driver,
    (model, out, operator): (&mut dyn Model, &mut impl Write, bool),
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
            journal::Refused::RequiresContract { .. } => {
                "a newer version wrote this session; upgrade writfold or start a new session"
            }
            journal::Refused::Unreadable(_) => "make it readable, or start a new session",
        };
        let why = format!(
            "session {session} cannot open: {why}; journal {}; next: {next}",
            at.display()
        );
        // With no operator, what cannot be read counts as a person's.
        match operator {
            true => io::Error::other(why),
            false => io::Error::other(absent::Refused(why)),
        }
    })?;
    // Decided on what was read under the lock, before anything is written
    // or replayed (#1072).
    if let Some(read) = &read {
        if !operator {
            absent::goes_on(session, &read.rows).map_err(io::Error::other)?;
        } else if absent::sat(&read.rows) == Sat::Program {
            crate::theme::write_line(out, &Theme::detect(), absent::MET)?;
        }
    }
    // Only an attended session is held: a goal is the operator's, who is
    // there to be asked.
    let resumed_goal = restore_resumed_goal(operator, read.as_ref(), policy, &mut file, model);
    let now = policy.stands();
    let then = read.as_ref().and_then(|read| read.stood().cloned());
    attach_pictures_to_model(pictures, &file, model);
    let (mut engine, first) = match read {
        Some(read) => {
            let open_changes = journal::change::open_changes(&read.rows);
            let text_withheld = read.text_withheld.clone();
            let recovered = pictures.restore_from_journal(
                &read.picture_sent,
                &read.picture_settled,
                &read.picture_left,
            );
            let (engine, first) = resume((&at, read), (&policy.ws, session), driver, (model, out))?;
            policy.recall(&first);
            sync_addresses(policy, &engine);
            // After a resume every agent's view of every file is lost (#1584).
            policy.seen.resumed(&engine.agents());
            let mut notices = recover_open_changes(open_changes, policy, &mut file, out)?;
            push_recovered_notices(model, &recovered, &text_withheld, &mut notices);
            notices.extend(first);
            (engine, notices)
        }
        None => {
            let (engine, first) = Engine::new();
            (engine.with_digest(crate::digest::of), first)
        }
    };
    policy.seen.attach_journal(file.log());
    if let Some((stated, left)) = resumed_goal {
        let check = crate::goal::check_id(&stated);
        engine.restore_goal(check, stated.granted(), stated.stop_bound(), left);
    }
    for line in then.map(|then| now.moved(&then)).unwrap_or_default() {
        crate::theme::write_line(out, &Theme::detect(), &line)?;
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

/// What the ledger settles of the `open` calls at a resume, told to the
/// journal and said: a call whose gate filed its receipt (#456), and one
/// whose attempt the operator recorded as failed, an answer that reached
/// the ledger and not the journal before a kill (#1542). With what the
/// journal held already, for the view: none of them counts as uncertain,
/// whenever it is closed.
fn settle(
    (at, ws, session): (&Path, &writfold_kb::workspace::Workspace, &str),
    open: &[writfold_harness::id::CallId],
    (mut settled, mut given_up): (
        Vec<(writfold_harness::id::CallId, String)>,
        Vec<writfold_harness::id::CallId>,
    ),
    out: &mut impl Write,
) -> io::Result<Vec<Command>> {
    for done in crate::attempts::reconcile(ws, session, open) {
        journal::append_reconciled(at, done.call, &done.receipt).map_err(io::Error::other)?;
        writeln!(
            out,
            "reconciled: call {} filed {}; it is not run again",
            done.call.0, done.receipt
        )?;
        settled.push((done.call, done.receipt));
    }
    for call in crate::attempts::abandoned(ws, session, open) {
        journal::append_abandoned(at, call).map_err(io::Error::other)?;
        writeln!(
            out,
            "abandoned: call {} had its attempt recorded as failed; it is not run again",
            call.0
        )?;
        given_up.push(call);
    }
    let filed = (settled.into_iter()).map(|(call, receipt)| View::Reconciled { call, receipt });
    let failed = (given_up.into_iter()).map(View::Abandoned);
    Ok(filed.chain(failed).map(Command::Show).collect())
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
    // A call an earlier resume reconciled is not asked about again (#1539).
    let open = read.uncertain();
    let (settled, given_up) = (read.settled(), read.given_up());
    // What the model has been told already, once for each call (#1541).
    let told: Vec<_> = (read.events.iter())
        .filter_map(|event| match event {
            Event::Uncertain(Count::Filed { call, .. }) => Some(*call),
            _ => None,
        })
        .collect();
    let cleared = read.cleared.clone();
    // Configured as the live session was: the digest is the host's, and
    // everything else it said is in the journal as `Configure` events.
    let (fresh, first) = Engine::new();
    let (engine, mut commands) = writfold_harness::replay::replay_in(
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
    if engine.mode_shown().network {
        writeln!(
            out,
            "network still on for this session, as approved · /forget N drops an approval (/status lists them)"
        )?;
    }
    let asking = |agent| engine.phase(agent) == Some(writfold_harness::turn::Phase::Model);
    if engine.agents().into_iter().any(asking) {
        writeln!(
            out,
            "a request was out when the session stopped; it may have been charged, and its answer is lost"
        )?;
    }
    let left_open = |(call, ..): &&(_, _, _)| open.contains(call) && !cleared.contains(call);
    for (call, tool, subject) in read.intents.iter().filter(left_open) {
        write_left_open(out, &engine, *call, tool, subject)?;
    }
    let settled = settle((at, ws, session), &open, (settled, given_up), out)?;
    let looked = cleared.into_iter().map(View::Cleared);
    commands.extend(looked.map(Command::Show));
    for event in writfold_harness::replay::close(&engine) {
        driver.push(event);
    }
    tell_filed(driver, &read.intents, &settled, &told);
    commands.extend(settled);
    // What is counted as uncertain now is from an earlier sitting (#972).
    driver.push(Event::Uncertain(Count::Carried));
    Ok((engine, commands))
}

/// Report one call journaled as in-flight with no return when resuming.
fn write_left_open(
    out: &mut impl Write,
    engine: &Engine,
    call: writfold_harness::id::CallId,
    tool: &str,
    subject: &str,
) -> io::Result<()> {
    if tool == "compose" {
        return writeln!(
            out,
            "a script was cut off: nothing was changed (call {} compose {subject}); it is not run again",
            call.0
        );
    }
    let (word, left) = if engine.may_have_changed(call) {
        ("uncertain", "may have taken effect")
    } else {
        ("stopped", "could not write, only its output is unknown")
    };
    writeln!(
        out,
        "{word}: call {} {tool} {subject} {left}; it is not run again",
        call.0
    )
}

/// Sync every replayed agent's host-assigned address into `policy` (#1838).
fn sync_addresses(policy: &mut CorePolicy, engine: &Engine) {
    for agent in engine.agents() {
        if let Some(address) = writfold_harness::engine::address_of(engine, agent) {
            writfold_harness::port::Policy::addressed(
                policy,
                agent,
                writfold_harness::engine::parent_of(engine, agent),
                address,
            );
        }
    }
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

/// Tell the model of each call found to have filed its receipt that it has
/// not been told of (#1541). After the rows that close the calls as
/// interrupted: what was found about one is new, and follows them.
fn tell_filed(
    driver: &mut Driver,
    intents: &[(writfold_harness::id::CallId, String, String)],
    settled: &[Command],
    told: &[writfold_harness::id::CallId],
) {
    for command in settled {
        if let Command::Show(View::Reconciled { call, receipt }) = command
            && !told.contains(call)
        {
            let what = (intents.iter())
                .find(|(made, ..)| made == call)
                .map_or_else(String::new, |(_, tool, subject)| {
                    format!("{tool} {subject}")
                });
            driver.push(Event::Uncertain(Count::Filed {
                call: *call,
                what,
                receipt: receipt.clone(),
            }));
        }
    }
}
