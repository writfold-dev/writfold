//! The mock demo: the harness scaffold end to end, with canned answers.
//!
//! The model, the tools and the policy are the mocks of
//! `writfold_harness::mock`. Nothing here reads a project, calls a provider
//! or runs a command, and the refusals shown are the mock policy's, not
//! Writfold's. This file is the edge: it owns the clock, the pacing and the
//! terminal, and hands the engine events.
use crate::edge::{self, PASS_EVENTS, PASS_TIME};
use crate::inline::Inline;
use crate::present::{LIVE_ROWS, Present, Size, Step};
use crate::terminal::Terminal;
use crate::theme::Theme;
use std::{
    collections::VecDeque,
    io::{self, Stdout, Write},
    time::{Duration, Instant},
};
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Command, Event, View},
    id::AgentId,
    mock::{MockPolicy, MockTools, ScriptedModel, demo},
};
use writfold_harness_view::{
    clock::{Cause, FrameClock},
    layout::Room,
    live::Composer,
    scene::Scene,
    status::Fields,
};

/// The footer's first line: only what is known. The demo has no model,
/// no project and no branch.
fn place() -> Fields {
    Fields {
        model: Some("scripted mock model".into()),
        session: Some("demo".into()),
        ..Fields::default()
    }
}
/// The pace of the canned stream: one word, or one step, per beat.
const BEAT: Duration = Duration::from_millis(24);
/// How long a call, a refusal or a result stays before the next step.
const PAUSE: Duration = Duration::from_millis(420);

mod pace;
use pace::{ARM, Pace};

/// A session over the mocks.
struct Session {
    engine: Engine,
    driver: Driver,
    model: ScriptedModel,
    policy: MockPolicy,
    tools: MockTools,
    scene: Scene,
}

impl Session {
    /// `asking`: the interactive demo, whose operator answers a question.
    fn start(asking: bool) -> Self {
        let (engine, first) = Engine::new();
        let engine = engine.with_digest(crate::digest::of);
        let mut session = Session {
            engine,
            driver: Driver::default(),
            model: if asking {
                demo::model_asking()
            } else {
                demo::model()
            },
            policy: demo::policy(),
            tools: demo::tools(),
            scene: Scene::default(),
        };
        for command in first {
            if let Command::Show(view) = command {
                session.scene.apply(&view);
            }
        }
        session.driver.push(Event::Prompt {
            agent: AgentId::MAIN,
            text: demo::PROMPT.to_owned(),
        });
        session
    }

    /// Apply the next waiting event. `None` when the session is quiet.
    fn pump(&mut self) -> Option<Vec<View>> {
        let mut ports = Ports {
            model: &mut self.model,
            policy: &mut self.policy,
            tools: &self.tools,
            journal: None,
        };
        self.driver.pump(&mut self.engine, &mut ports)
    }
}

/// Print the whole demo as plain text: what the scrollback would hold.
pub fn once(out: &mut impl Write) -> io::Result<u8> {
    let mut session = Session::start(false);
    let mut composer = Composer::default();
    let theme = Theme::detect();
    let room = Room {
        draw: writfold_harness_view::markdown::Draw::Full,
        width: 80,
        measure: theme.measure(),
    };
    let rest = loop {
        let frame = composer.compose(&session.scene, room, LIVE_ROWS);
        for line in frame.commit {
            writeln!(out, "{}", theme.text(line.text.trim_end()))?;
        }
        let Some(views) = session.pump() else {
            break frame.live;
        };
        for view in &views {
            session.scene.apply(view);
        }
    };
    for line in rest {
        writeln!(out, "{}", theme.text(line.text.trim_end()))?;
    }
    Ok(0)
}

/// Split streamed text into words, so the canned stream arrives in pieces.
fn pieces(view: View, out: &mut VecDeque<View>) {
    match view {
        View::Text { agent, text } => {
            for word in text.split_inclusive(' ') {
                out.push_back(View::Text {
                    agent,
                    text: word.to_owned(),
                });
            }
        }
        other => out.push_back(other),
    }
}

fn settles(view: &View) -> bool {
    matches!(
        view,
        View::CallStarted { .. }
            | View::CallFinished { .. }
            | View::Refused { .. }
            | View::CallOutput { .. }
    )
}

/// One engine pass: at most [`PASS_EVENTS`] beats that are due, or
/// [`PASS_TIME`] of work, whichever comes first. Whether the session ended.
fn pass(
    session: &mut Session,
    waiting: &mut VecDeque<View>,
    clock: &mut FrameClock,
    pace: &mut Pace,
) -> bool {
    let begun = Instant::now();
    for _ in 0..PASS_EVENTS {
        let mut now = pace.now();
        if now < pace.next_beat || begun.elapsed() >= PASS_TIME {
            return false;
        }
        if waiting.is_empty() {
            if pace.holding() {
                return false;
            }
            // The hold just ended: its time is not the engine's, so no
            // deadline passed while the operator did nothing.
            now = pace.now();
            let now_ms = u64::try_from(now.as_millis()).unwrap_or(u64::MAX);
            // Time enters the engine as an event through the driver's queue,
            // like everything else, so what a tick causes is carried out.
            if session.driver.has_events() {
                session.driver.push_time(now_ms);
            }
            match session.pump() {
                Some(views) => views.into_iter().for_each(|view| pieces(view, waiting)),
                None => return true,
            }
        }
        if let Some(view) = waiting.pop_front() {
            pace.next_beat = now.saturating_add(if settles(&view) { PAUSE } else { BEAT });
            if !pace.spent
                && matches!(&view, View::CallStarted { agent, .. } if *agent != AgentId::MAIN)
            {
                pace.spent = true;
                pace.hold = Some(pace.started.elapsed());
            }
            session.scene.apply(&view);
            clock.mark(Cause::Stream);
        }
    }
    false
}

/// What the main agent is doing, for the footer.
fn doing(scene: &Scene) -> String {
    scene.doing(AgentId::MAIN)
}

/// Every reply of one box, in order.
fn answer_all(
    session: &mut Session,
    replies: Vec<writfold_harness_view::decide::Reply>,
    at: Duration,
) {
    let now_ms = u64::try_from(at.as_millis()).unwrap_or(u64::MAX);
    for reply in replies {
        answered(session, crate::live::play::answer_event(reply), now_ms);
    }
}

/// The operator's answer reaches the engine. The engine's time stood still
/// while the box waited, so it moves first: the answer's own sites then
/// get their deadlines from the time of the answer, not from before it.
fn answered(session: &mut Session, event: Event, now_ms: u64) {
    session.driver.push_time(now_ms);
    session.driver.push(event);
}

/// A prompt typed into the demo is shown, not sent: its model is scripted.
fn not_sent(scene: &mut Scene, text: &str) {
    scene.apply(&View::Notice {
        agent: AgentId::MAIN,
        text: format!("not sent, the demo's model is scripted: {text}"),
    });
}

fn drive(term: &Terminal, screen: &mut Inline<Stdout>) -> io::Result<()> {
    let mut session = Session::start(true);
    let mut present = Present::new(place(), screen.theme().measure());
    present.draw = screen.theme().draw(true);
    let mut waiting = VecDeque::new();
    let mut pace = Pace {
        started: Instant::now(),
        next_beat: Duration::ZERO,
        hold: None,
        skipped: Duration::ZERO,
        spent: false,
    };
    if let Some(row) = term.cursor_row() {
        screen.starts_at(row, term.size().1);
    }
    let keys = edge::input(present.shared.clone());
    let mut done = false;
    present.clock.mark(Cause::Input);
    loop {
        if !done {
            done = pass(&mut session, &mut waiting, &mut present.clock, &mut pace);
        }
        if !session.scene.asks.is_empty() {
            // A box arms on a frame drawn after its first: keep drawing.
            present.clock.mark(Cause::Stream);
        }
        let now_ms = u64::try_from(pace.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let (width, height) = term.size();
        let size = Size { width, height };
        let status = doing(&session.scene);
        present.paint(now_ms, screen, &session.scene, size, &status)?;
        if done && waiting.is_empty() && session.scene.asks.is_empty() && !present.paging() {
            return Ok(());
        }
        let frame_due = present.clock.sleep_ms(now_ms).map(Duration::from_millis);
        // Once the script is over nothing beats: sleep until a key or a
        // frame is due, never on a spent beat.
        let sleep = if let (Some(left), true) = (pace.hold_left(), waiting.is_empty()) {
            // Holding: wake for a key, a frame, or the end of the hold.
            Some(frame_due.map_or(left, |due| left.min(due)))
        } else if done && !session.scene.asks.is_empty() {
            // A box arms after its first frame: wake to draw it again.
            Some(frame_due.map_or(ARM, |due| due.min(ARM)))
        } else if done {
            frame_due
        } else {
            let until_beat = pace.next_beat.saturating_sub(pace.now());
            Some(frame_due.map_or(until_beat, |due| until_beat.min(due)))
        };
        let Some(input) = edge::wait(&keys, sleep) else {
            continue;
        };
        match present.input(input, screen, &session.scene, size)? {
            Step::Continue
            | Step::Mode(_)
            | Step::Slash(_)
            | Step::Rewind(_)
            | Step::Report(_)
            | Step::Offer(_)
            | Step::Auth(_) => {}
            Step::Login => present.say("the demo has no provider to sign in to".to_owned()),
            Step::Allow { .. } => present.say("the demo writes no files".to_owned()),
            Step::Answer(replies) => {
                answer_all(&mut session, replies, pace.now());
                pace.release();
                done = false;
            }
            Step::Submit(text) => not_sent(&mut session.scene, &text),
            Step::Interrupt | Step::Quit => return Ok(()),
            Step::TakeBack => session.driver.push(Event::TakeBack),
            Step::Mail(agent, text) => {
                // Judged at mail-send; the child's next request carries it.
                session.driver.push(Event::OperatorMail { to: agent, text });
                pace.release();
                done = false;
            }
            Step::Stop(agent) => {
                // Through the driver's queue, like every event: what the
                // stop causes is carried out and shown.
                session.driver.push(Event::Interrupt { agent });
                pace.release();
                done = false;
            }
        }
    }
}

/// Play the demo in the terminal, inline: finished blocks go to the
/// terminal's own scrollback and only the live region is repainted.
pub fn play() -> io::Result<()> {
    let term = Terminal::enter()?;
    let mut screen = Inline::with_theme(io::stdout(), Theme::detect());
    let played = drive(&term, &mut screen);
    let finished = screen.finish().map(|_| ());
    term.leave();
    played.and(finished)
}

#[cfg(test)]
mod tests;
