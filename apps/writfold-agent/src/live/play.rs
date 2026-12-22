//! The terminal of a real session (#454): the demo's surface (prompt,
//! footer, pager, picker) over a live engine. Typing never waits on the
//! model: the engine runs on the worker's thread and this loop only sends
//! it the operator's events and draws what comes back. A prompt typed
//! while a turn runs is held by the engine's own prompt site, as in the
//! demo; Esc stops the request in flight and the turn.
use super::{Live, Make, Msg, models::Catalogue, signin::SignIn};
use crate::{
    edge,
    inline::Inline,
    present::{Present, Size, Step},
    session::Where,
    terminal::Terminal,
    theme::Theme,
};
use std::io::{self, Stdout};
use std::time::{Duration, Instant};
use writfold_harness::{
    event::{Event, ModelChoice},
    id::AgentId,
};
use writfold_harness_view::{
    clock::Cause, decide::Reply, scene::Scene, slash::Command, status::Fields,
};

/// How long the loop waits for a key while a turn runs, to draw what the
/// worker sends in between.
const BUSY: Duration = Duration::from_millis(30);
/// And while nothing runs: it wakes for a view or a key, not for a clock.
const QUIET: Duration = Duration::from_millis(120);

/// Run a live session in this terminal until the operator leaves.
pub fn play(
    at: Where,
    make: Make,
    limit: u64,
    (model, ids): (ModelChoice, Vec<String>),
    source: crate::auth::Source,
) -> io::Result<u8> {
    let fields = Fields {
        model: Some(model.id.clone()),
        session: Some(at.session.clone()),
        plan: source.plan(),
        ..Fields::default()
    };
    let live = Live::spawn(at, make, limit)?;
    let term = Terminal::enter()?;
    let mut screen = Inline::with_theme(io::stdout(), Theme::detect());
    let played = drive(
        &term,
        &mut screen,
        &live,
        (fields, model, limit),
        (SignIn::new(source.clone()), Catalogue::new(source, ids)),
    );
    let finished = screen.finish().map(|_| ());
    term.leave();
    let ended = live.finish();
    played.and(finished)?;
    Ok(crate::session::code(ended?))
}

fn drive(
    term: &Terminal,
    screen: &mut Inline<Stdout>,
    live: &Live,
    (fields, model, limit): (Fields, ModelChoice, u64),
    (mut signin, mut catalogue): (SignIn, Catalogue),
) -> io::Result<()> {
    let mut present = Present::new(fields, screen.theme().measure());
    present.models.used = model;
    present.cut_at = limit;
    let mut scene = Scene::default();
    let started = Instant::now();
    if let Some(row) = term.cursor_row() {
        screen.starts_at(row, term.size().1);
    }
    let recall = std::env::var_os("HOME").map_or_else(crate::recall::Recall::off, |home| {
        crate::recall::Recall::open(std::path::Path::new(&home))
    });
    let keys = edge::input_with(present.shared.clone(), recall);
    present.clock.mark(Cause::Input);
    let mut busy = false;
    loop {
        while let Ok(views) = live.views.try_recv() {
            for view in &views {
                scene.apply(view);
            }
            busy = scene.working(AgentId::MAIN);
            present.clock.mark(Cause::Stream);
        }
        signin.poll(&mut present, live);
        catalogue.poll(&mut present);
        let now_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let (width, height) = term.size();
        let size = Size { width, height };
        let status = scene.doing(AgentId::MAIN);
        present.paint(now_ms, screen, &scene, size, &status)?;
        let wait = if busy { BUSY } else { QUIET };
        let Some(input) = edge::wait(&keys, Some(wait)) else {
            continue;
        };
        match present.input(input, screen, &scene, size)? {
            Step::Continue => {}
            Step::Submit(text) => send(
                live,
                Event::Prompt {
                    agent: AgentId::MAIN,
                    text,
                },
            ),
            Step::Mail(to, text) => send(live, Event::OperatorMail { to, text }),
            Step::Stop(agent) => stop(live, &scene, agent),
            Step::Answer(reply) => send(live, answer_event(reply)),
            Step::Mode(mode) => send(live, Event::Mode(mode)),
            Step::Rewind(keep) => send(
                live,
                Event::Rewind {
                    agent: AgentId::MAIN,
                    keep,
                },
            ),
            Step::Slash(command @ (Command::Logout | Command::Status)) => {
                signin.command(command, &mut present, live);
            }
            Step::Slash(command) => {
                if let Some(event) = command_event(command) {
                    send(live, event);
                }
            }
            Step::Login => signin.open(&mut present),
            Step::Auth(task) => signin.task(task, &mut present, live),
            Step::Interrupt => stop(live, &scene, AgentId::MAIN),
            Step::Quit => return Ok(()),
        }
    }
}

/// What the operator answered, as the engine takes it: a choice for a
/// question, an answer for a permission.
pub(crate) fn answer_event(reply: Reply) -> Event {
    match reply.choice {
        Some(choice) => Event::OperatorChose {
            request: reply.request,
            choice,
        },
        None => Event::OperatorAnswer {
            request: reply.request,
            answer: reply.answer,
            words: reply.words,
            said: reply.said,
            digest: reply.digest,
        },
    }
}

/// What a command of the composer is, as the engine takes it.
fn command_event(command: Command) -> Option<Event> {
    match command {
        Command::Approvals => Some(Event::ListApprovals),
        Command::Revoke(approval) => Some(Event::Revoke { approval }),
        Command::Model(choice) => Some(Event::Model(choice)),
        // Signing in is the loop's own (`signin`); the engine gets only
        // the mode it changed to. Help and leaving are the presenter's.
        Command::Login
        | Command::Logout
        | Command::Status
        | Command::Help
        | Command::Quit
        | Command::Models => None,
    }
}

fn send(live: &Live, event: Event) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a closed channel means the receiver has gone, and there is no one left to tell"
    )]
    let _ = live.to.send(Msg::Event(event));
}

/// An agent and every agent below it, from the rows the scene keeps.
pub(super) fn subtree(scene: &Scene, root: AgentId) -> Vec<AgentId> {
    let mut found = vec![root];
    let mut at = 0;
    while let Some(parent) = found.get(at).copied() {
        let kids: Vec<AgentId> = (scene.agents.iter())
            .filter(|row| row.parent == Some(parent) && !found.contains(&row.agent))
            .map(|row| row.agent)
            .collect();
        found.extend(kids);
        at += 1;
    }
    found
}

/// Esc or `x`: the commands of the agent and its descendants end now, from
/// this thread (the engine's is blocked in the command), and the request
/// in flight ends with them; then the interrupt goes through the engine,
/// which closes the calls as uncertain.
fn stop(live: &Live, scene: &Scene, agent: AgentId) {
    let below = subtree(scene, agent);
    live.stops.stop_agents(&below);
    live.cancel.stop(agent, &below);
    send(live, Event::Interrupt { agent });
}
