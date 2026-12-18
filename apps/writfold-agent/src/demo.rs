//! The mock demo: the harness scaffold end to end, with canned answers.
//!
//! The model, the tools and the policy are the mocks of
//! `writfold_harness::mock`. Nothing here reads a project, calls a provider
//! or runs a command, and the refusals shown are the mock policy's, not
//! Writfold's. This file is the edge: it owns the clock, the pacing and the
//! terminal, and hands the engine events.
use crate::inline::Inline;
use ratatui::crossterm::event::{self, Event as Key, KeyCode, KeyEventKind, KeyModifiers};
use std::{
    collections::VecDeque,
    io::{self, Write},
    time::{Duration, Instant},
};
use unicode_width::UnicodeWidthChar;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Command, Event, View},
    id::AgentId,
    mock::{MockPolicy, MockTools, ScriptedModel, demo},
};
use writfold_harness_view::{
    clock::{Cause, FRAME_INTERVAL_MS, FrameClock},
    layout::Room,
    live::Composer,
    scene::Scene,
};

/// How many rows the live region may take.
const LIVE_ROWS: usize = 12;
/// The pace of the canned stream: one word, or one step, per beat.
const BEAT: Duration = Duration::from_millis(24);
/// How long a call, a refusal or a result stays before the next step.
const PAUSE: Duration = Duration::from_millis(420);

fn cells(letter: char) -> usize {
    letter.width().unwrap_or(0)
}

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
    fn start() -> Self {
        let (engine, first) = Engine::new();
        let mut session = Session {
            engine,
            driver: Driver::default(),
            model: demo::model(),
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
        };
        self.driver.pump(&mut self.engine, &mut ports)
    }
}

/// Print the whole demo as plain text: what the scrollback would hold.
pub fn once(out: &mut impl Write) -> io::Result<u8> {
    let mut session = Session::start();
    let mut composer = Composer::default();
    let room = Room {
        width: 80,
        measure: cells,
    };
    let rest = loop {
        let frame = composer.compose(&session.scene, room, LIVE_ROWS);
        for line in frame.commit {
            writeln!(out, "{}", line.text.trim_end())?;
        }
        let Some(views) = session.pump() else {
            break frame.live;
        };
        for view in &views {
            session.scene.apply(view);
        }
    };
    for line in rest {
        writeln!(out, "{}", line.text.trim_end())?;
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

fn quit() -> io::Result<bool> {
    while event::poll(Duration::ZERO)? {
        if let Key::Key(key) = event::read()?
            && key.kind != KeyEventKind::Release
        {
            let stop = key.modifiers.contains(KeyModifiers::CONTROL)
                && matches!(key.code, KeyCode::Char('c' | 'd'));
            if stop || matches!(key.code, KeyCode::Char('q') | KeyCode::Esc) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn drive(screen: &mut Inline) -> io::Result<()> {
    let mut session = Session::start();
    let mut composer = Composer::default();
    let mut clock = FrameClock::new(FRAME_INTERVAL_MS);
    let mut waiting = VecDeque::new();
    let started = Instant::now();
    let mut next_beat = Duration::ZERO;
    let mut done = false;
    clock.mark(Cause::Input);
    loop {
        let now = started.elapsed();
        let now_ms = u64::try_from(now.as_millis()).unwrap_or(u64::MAX);
        if now >= next_beat && !done {
            if waiting.is_empty() {
                // Time enters the engine as an event, like everything else.
                session.engine.step(Event::Tick { now_ms });
                match session.pump() {
                    Some(views) => views
                        .into_iter()
                        .for_each(|view| pieces(view, &mut waiting)),
                    None => done = true,
                }
            }
            if let Some(view) = waiting.pop_front() {
                next_beat = now.saturating_add(if settles(&view) { PAUSE } else { BEAT });
                session.scene.apply(&view);
                clock.mark(Cause::Stream);
            }
        }
        if clock.due(now_ms) {
            let (width, height) = screen.size();
            let room = Room {
                width,
                measure: cells,
            };
            let rows = LIVE_ROWS.min(height.saturating_sub(2));
            screen.paint(composer.compose(&session.scene, room, rows))?;
            clock.painted(now_ms);
        }
        if done && waiting.is_empty() {
            return Ok(());
        }
        let until_beat = next_beat.saturating_sub(started.elapsed());
        let sleep = clock
            .sleep_ms(now_ms)
            .map_or(until_beat, |ms| until_beat.min(Duration::from_millis(ms)));
        if event::poll(sleep)? && quit()? {
            return Ok(());
        }
    }
}

/// Play the demo in the terminal, inline: finished blocks go to the
/// terminal's own scrollback and only the live region is repainted.
pub fn play() -> io::Result<()> {
    let mut screen = Inline::enter()?;
    let played = drive(&mut screen);
    played.and(screen.leave())
}
