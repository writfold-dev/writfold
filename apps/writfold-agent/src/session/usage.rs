//! `--prompt /usage` (#961): without a terminal there is no screen, so the
//! rows of the Session tab are printed, from the session's journal where it
//! has one. Nothing is sent to the model.
use super::{Where, journaled};
use crate::{core_policy::CorePolicy, journal, theme::Theme};
use std::io::{self, Write};
use writfold_harness::{drive::Driver, event::Command, port::Model};
use writfold_harness_view::{
    layout::Room,
    markdown::Draw,
    scene::Scene,
    usage::{self, About, Tab},
};

/// The session as its journal has it; an empty one where there is none.
fn scene(at: &Where, model: &mut dyn Model, out: &mut impl Write) -> io::Result<Scene> {
    let policy =
        CorePolicy::open(&at.kb, &at.cwd, &at.session, at.clock).map_err(io::Error::other)?;
    let mut scene = Scene::default();
    let written = (policy.ws.repo.as_ref())
        .is_some_and(|repo| journal::path(&repo.git_dir, &at.session).exists());
    if written {
        let mut driver = Driver::default();
        let (_, first, _) = journaled(&policy, &at.session, &mut driver, (model, out, false))?;
        for command in first {
            if let Command::Show(view) = command {
                scene.apply(&view);
            }
        }
    }
    Ok(scene)
}

pub fn print(
    at: &Where,
    model: &mut dyn Model,
    about: &About,
    out: &mut impl Write,
) -> io::Result<()> {
    let scene = scene(at, model, out)?;
    let theme = Theme::detect();
    let room = Room {
        width: 100,
        measure: theme.measure(),
        draw: Draw::Written,
    };
    let rows = usage::body(Tab::Session, &scene, about, room);
    for line in rows.iter().skip_while(|line| line.text.is_empty()) {
        writeln!(out, "{}", theme.text(line.text.trim_end()))?;
    }
    Ok(())
}
