//! `--prompt /usage` (#961): without a terminal there is no screen, so the
//! rows of the Session tab are printed, from the session's journal where it
//! has one, and nothing else. Nothing is sent to the model, and nothing is
//! written to the session.
use super::Where;
use crate::{absent::Refused, journal, theme::Theme};
use std::io::{self, Write};
use writfold_harness::{engine::Engine, event::Command, port::Model, replay};
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::{
    scene::Scene,
    usage::{self, About, Tab},
};

/// The session as its journal has it; an empty one where there is none.
///
/// This is a reading and no sitting: whoever sat at the session, the
/// journal is read and not opened, so nothing is locked, written or
/// reconciled, nothing runs and no approval is in force.
fn scene(at: &Where, model: &mut dyn Model) -> io::Result<(Scene, journal::time::Durations)> {
    let id = writfold_kb::seat::session_id(Some(&at.session))
        .ok_or_else(|| io::Error::other(format!("{:?} is not a session ID", at.session)))?;
    let ws = writfold_kb::workspace::discover(Some(&at.kb), &at.cwd).map_err(io::Error::other)?;
    let mut scene = Scene::default();
    let Some(repo) = ws.repo else {
        return Ok((scene, journal::time::Durations::default()));
    };
    let path = journal::path(&repo.git_dir, &id);
    // Why a line does not parse may quote it: only its number is said.
    let read = journal::view(&path).map_err(|why| {
        io::Error::other(Refused(format!(
            "session {id} cannot be read: {why}; journal {}",
            path.display()
        )))
    })?;
    let mut durations = journal::time::Durations::default();
    if let Some(read) = read {
        durations = journal::time::durations(&read);
        let (fresh, first) = Engine::new();
        let engine = fresh.with_digest(crate::digest::of);
        let (_, commands) = replay::replay_in(engine, first, read.events, model);
        for command in commands {
            if let Command::Show(view) = command {
                scene.apply(&view);
            }
        }
    }
    Ok((scene, durations))
}

pub fn print(
    at: &Where,
    model: &mut dyn Model,
    about: &About,
    out: &mut impl Write,
) -> io::Result<()> {
    let (scene, durations) = scene(at, model)?;
    let theme = Theme::detect();
    let room = Room {
        width: 100,
        measure: theme.measure(),
        draw: Draw::Written,
    };
    let rows = usage::body(Tab::Session, &scene, about, room);
    for line in rows.iter().skip_while(|line| line.text.is_empty()) {
        crate::theme::write_line(out, &theme, line.text.trim_end())?;
    }
    if let Some(session_s) = durations.session_s {
        let mut line = format!("  duration: {}", journal::time::format_duration(session_s));
        if let Some(req_s) = durations.requests_s {
            line.push_str(&format!(
                " ({} across {} timed requests)",
                journal::time::format_duration(req_s),
                durations.timed_requests
            ));
        }
        crate::theme::write_line(out, &theme, &line)?;
    }
    Ok(())
}
