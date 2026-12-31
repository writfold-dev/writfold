//! Driven sitting inbox wiring and main loop helper (#1082).
use super::{
    DrivenLimits, Where, attach, close, code, compact_marks, configure_capped, exposed, footer,
    instruct, journaled, refreshed, resume_work, shown, tool_set, turn,
};
use crate::{core_policy::CorePolicy, inbox::SittingInbox, journal, theme::Theme, tools};
use std::io::{self, Write};
use std::sync::Arc;
use writfold_core::native::absent as core_absent;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, View},
    id::AgentId,
    port::Model,
    turn::Ended,
};
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::{live::Composer, scene::Scene};

pub(super) fn one_prompt(
    at: &Where,
    prompt: String,
    model: &mut dyn Model,
    limits: DrivenLimits,
    out: &mut impl Write,
) -> io::Result<(u8, CorePolicy)> {
    let mut policy =
        CorePolicy::open(&at.kb, &at.cwd, &at.session, at.clock).map_err(io::Error::other)?;
    policy.run = Some(at.run.clone());
    let set = tools::SharedTools::new(tool_set(at, &mut policy));
    let mut driver = Driver::default();
    let (mut engine, first, mut file) = journaled(
        &mut policy,
        &set.read.pictures,
        &at.session,
        &mut driver,
        (&mut *model, out, false),
    )?;
    attach(&set.kb, &at.run).map_err(io::Error::other)?;
    let mut inbox = open_inbox(
        &policy,
        &at.session,
        engine.applied(),
        &file,
        Arc::clone(&set.run.stops),
        &limits,
    )?;
    let sig_wake = inbox.wake_handle();
    crate::signals::at_signal(move || sig_wake());
    crate::faults::watch(crate::faults::Place::of(at));
    let marks = compact_marks(&*model);
    configure_capped(
        &mut driver,
        at,
        &set,
        (true, engine.applied() > 0),
        marks,
        limits.requests,
    )?;
    resume_work(&engine, &mut driver, &set, at);
    let theme = Theme::detect();
    for line in refreshed(at).into_iter().chain(exposed(at, &engine)) {
        crate::theme::write_line(out, &theme, &line)?;
    }
    let mut scene = shown(first);
    instruct(at, &engine, &mut driver, (&mut *model, &mut policy));
    if let Some(cap) = limits.requests {
        let base = turn(at).0.unwrap_or(writfold_harness::engine::ROOT_FUEL);
        model.allowance(cap.max(1).min(base));
    }
    (policy.names).declare(crate::profiles::tell((&at.kb, &at.cwd), &mut driver));
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: prompt,
        blocks: Vec::new(),
    });
    let (ended, rest) = drive_loop(
        at,
        &mut driver,
        &mut engine,
        &mut *model,
        &mut policy,
        &set,
        &mut file,
        &mut inbox,
        &mut scene,
        out,
    )?;
    finish_prompt(
        (&mut driver, &mut engine, &mut file, &mut inbox),
        (model, &mut policy, &set),
        (&scene, &theme, ended, rest),
        out,
    )?;
    Ok((code(ended), policy))
}

fn finish_prompt(
    (driver, engine, file, inbox): (
        &mut Driver,
        &mut Engine,
        &mut journal::FileJournal,
        &mut SittingInbox,
    ),
    (model, policy, set): (&mut dyn Model, &mut CorePolicy, &tools::SharedTools),
    (scene, theme, ended, rest): (
        &Scene,
        &Theme,
        Option<Ended>,
        Vec<writfold_harness_view::line::Line>,
    ),
    out: &mut impl Write,
) -> io::Result<()> {
    for line in rest {
        crate::theme::write_line(out, theme, line.text.trim_end())?;
    }
    footer(out, scene, theme)?;
    let mut ports = Ports {
        model,
        policy,
        tools: set,
        journal: Some(file),
    };
    close(driver, engine, &mut ports, ended, out)?;
    file.stand(policy.stands()).map_err(io::Error::other)?;
    inbox.close()
}

pub(super) fn open_inbox(
    policy: &CorePolicy,
    session: &str,
    applied: u64,
    file: &journal::FileJournal,
    stops: Arc<tools::run::stops::Stops>,
    limits: &DrivenLimits,
) -> io::Result<SittingInbox> {
    let git_dir = (policy.ws.repo.as_ref())
        .map(|repo| repo.git_dir.clone())
        .ok_or_else(|| io::Error::other("no Git directory for session inbox"))?;
    let journal_path = journal::path(&git_dir, session);
    let prior = journal::view(&journal_path).map_err(|why| io::Error::other(why.to_string()))?;
    let own = applied == 0
        || prior
            .as_ref()
            .is_some_and(|read| !core_absent::had_operator(crate::absent::sat(&read.rows)));
    let inbox_path = crate::inbox::path(&git_dir, session);
    SittingInbox::open(
        inbox_path,
        own,
        prior.as_ref(),
        file.log(),
        stops,
        limits.cancels.clone(),
        limits.seconds,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "single-turn loop helper borrowing session state from one_prompt"
)]
pub(super) fn drive_loop(
    at: &Where,
    driver: &mut Driver,
    engine: &mut Engine,
    model: &mut dyn Model,
    policy: &mut CorePolicy,
    set: &tools::SharedTools,
    file: &mut journal::FileJournal,
    inbox: &mut SittingInbox,
    scene: &mut Scene,
    out: &mut impl Write,
) -> io::Result<(Option<Ended>, Vec<writfold_harness_view::line::Line>)> {
    let place = crate::faults::Place::of(at);
    let mut composer = Composer::default();
    let theme = Theme::detect();
    let room = Room {
        width: 100,
        measure: theme.measure(),
        draw: Draw::Written,
    };
    let mut ended = None;
    let mut signalled = crate::signals::Sitting::over(&set.run.stops);
    let rest = loop {
        signalled.heed(driver);
        let frame = composer.compose(scene, room, 12);
        for line in frame.commit {
            crate::theme::write_line(out, &theme, line.text.trim_end())?;
        }
        let mut ports = Ports {
            model: &mut *model,
            policy: &mut *policy,
            tools: set,
            journal: Some(&mut *file),
        };
        let mut apply_views = |views: Vec<View>| {
            for view in &views {
                if let View::TurnEnded { agent, how } = view
                    && *agent == AgentId::MAIN
                {
                    ended = Some(*how);
                }
                scene.apply(view);
            }
        };
        let Some(mut views) = inbox.pump_step(driver, engine, &mut ports, &mut apply_views) else {
            break frame.live;
        };
        views.extend(
            file.broke()
                .and_then(|at| crate::faults::journal(&place, at)),
        );
        apply_views(views);
    };
    Ok((ended, rest))
}
