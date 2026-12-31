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
    event::{Command, Event, Tree, View, Window},
    id::AgentId,
    mock::{MockPolicy, MockTools, ScriptedModel, demo},
};
use writfold_harness_view::cells::Room;
use writfold_harness_view::{
    clock::{Cause, FrameClock},
    live::Composer,
    scene::Scene,
    status::{Fields, News, Pay, Place, Share},
    usage,
};

/// The status line's made-up place and way of paying: nothing of them is
/// read from the machine.
fn place() -> Fields {
    Fields {
        place: Place {
            folder: Some("~/demo/loader".into()),
            ..Place::default()
        },
        context: Some(Share {
            label: "context".to_owned(),
            left: 66,
            instead: None,
            alone: false,
        }),
        plan: left(),
        news: News {
            pay: Some(Pay::Plan),
            ..News::default()
        },
        ..Fields::default()
    }
}

/// A made-up weekly window with 62% of it left, at the story's own time.
fn left() -> Option<Share> {
    let weekly = Window {
        name: "weekly".into(),
        length: Some(604_800),
        used: Some(3_800),
        left: None,
        resets: None,
    };
    let standing = usage::standing(&[weekly], 0, 0, 0)?;
    Some(Share {
        label: standing.label,
        left: standing.left,
        instead: None,
        alone: false,
    })
}

/// The made-up work tree, with this many files changed.
fn changed(files: u64) -> View {
    View::Tree(Tree::Counted {
        changed: files,
        ahead: 0,
        behind: 0,
    })
}

/// The time a view takes in the story, in milliseconds: the times on the
/// screen come from the script alone, so every run shows the same ones.
fn takes(view: &View) -> u64 {
    match view {
        View::Text { .. } => 180,
        View::CallStarted { .. } => 2_300,
        View::CallFinished { .. } => 4_100,
        View::Refused { .. } => 900,
        _ => 0,
    }
}

/// Show `view`, and what the story's clock and work tree are after it.
fn show(scene: &mut Scene, told_ms: &mut u64, view: &View) {
    *told_ms = told_ms.saturating_add(takes(view));
    scene.apply(view);
    if matches!(view, View::CallFinished { trailer, .. } if trailer.contains("edit:")) {
        scene.apply(&changed(1));
    }
    scene.clock(*told_ms);
}
/// The pace of the canned stream: one word, or one step, per beat.
const BEAT: Duration = Duration::from_millis(24);
/// How long a call, a refusal or a result stays before the next step.
const PAUSE: Duration = Duration::from_millis(420);

mod pace;
use pace::{ARM, Pace};

/// The children that end before the demo holds.
const HELD_AFTER: u8 = 2;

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
        session
            .scene
            .apply(&View::Branch(Some("fix/timeout".into())));
        session.scene.apply(&changed(0));
        session
            .driver
            .push(Event::Children(Box::new(demo::models())));
        session.driver.push(Event::Prompt {
            agent: AgentId::MAIN,
            text: demo::PROMPT.to_owned(),
            blocks: Vec::new(),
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
        draw: writfold_harness_view::cells::Draw::Full,
        width: 80,
        measure: theme.measure(),
    };
    let mut told_ms = 0;
    let rest = loop {
        let frame = composer.compose(&session.scene, room, LIVE_ROWS);
        for line in frame.commit {
            crate::theme::write_line(out, &theme, line.text.trim_end())?;
        }
        let Some(views) = session.pump() else {
            break frame.live;
        };
        for view in &views {
            show(&mut session.scene, &mut told_ms, view);
        }
    };
    for line in rest {
        crate::theme::write_line(out, &theme, line.text.trim_end())?;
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
            // The engine's time stands still while the script runs: the
            // mocks answer at once, and a tick here would end a site by
            // its deadline while earlier views are still being paced out.
            // It moves when the operator answers a box.
            now = pace.now();
            match session.pump() {
                Some(views) => views.into_iter().for_each(|view| pieces(view, waiting)),
                None => return true,
            }
        }
        if let Some(view) = waiting.pop_front() {
            pace.next_beat = now.saturating_add(if settles(&view) { PAUSE } else { BEAT });
            // Two children are done and retired from the live fleet, while the
            // reviewer still works.
            if matches!(&view, View::CallFinished { trailer, .. } if trailer.contains("spawn:")) {
                pace.ended = pace.ended.saturating_add(1);
            }
            if !pace.spent && pace.ended >= HELD_AFTER {
                pace.spent = true;
                pace.hold = Some(pace.started.elapsed());
            }
            show(&mut session.scene, &mut pace.told_ms, &view);
            clock.mark(Cause::Stream);
        }
    }
    false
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
    let mut pace = Pace::new();
    if let Some(row) = term.cursor_row() {
        screen.starts_at(row, term.size().1);
    }
    present.reader_wake = std::sync::Arc::new(edge::look::ReaderWake::from_origin(pace.started));
    let keys = edge::input(present.reader_wake.clone());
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
        present.paint(now_ms, screen, &session.scene, size)?;
        if done && waiting.is_empty() && session.scene.asks.is_empty() && !present.paging() {
            return Ok(());
        }
        let frame_due = (present.due(now_ms, &session.scene)).map(|at| at.saturating_sub(now_ms));
        let frame_due = frame_due.map(Duration::from_millis);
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
            | Step::Opened(_)
            | Step::SendProvider(_)
            | Step::Goal(_)
            | Step::Auth(_) => {}
            Step::Login(_) => present.say("the demo has no provider to sign in to".to_owned()),
            Step::Allow { .. } => present.say("the demo writes no files".to_owned()),
            Step::Answer(replies) => {
                answer_all(&mut session, replies, pace.now());
                pace.release();
                done = false;
            }
            Step::Submit(text) => not_sent(&mut session.scene, &text),
            Step::Interrupt | Step::Quit => return Ok(()),
            Step::TakeBack => session.driver.push(Event::TakeBack),
            other @ (Step::Mail(..) | Step::Stop(_) | Step::StopTask(_)) => {
                demo_dispatch(&mut session.driver, other, &mut pace, &mut done);
            }
        }
    }
}

fn demo_dispatch(
    driver: &mut writfold_harness::drive::Driver,
    step: Step,
    pace: &mut Pace,
    done: &mut bool,
) {
    let event = match step {
        Step::Mail(to, text) => Event::OperatorMail {
            from: writfold_harness::bus::Sender::Operator,
            id: None,
            to,
            text,
        },
        Step::Stop(agent) => Event::Interrupt { agent },
        Step::StopTask(id) => Event::Task(writfold_harness::event::TaskEvent::Stop {
            id,
            by: writfold_core::native::task::Stopper::Operator,
        }),
        _ => return,
    };
    driver.push(event);
    pace.release();
    *done = false;
}

/// Play the demo in the terminal, inline: finished blocks go to the
/// terminal's own scrollback and only the live region is repainted.
pub fn play() -> io::Result<()> {
    crate::signals::watch();
    let term = Terminal::enter()?;
    let mut screen = Inline::with_theme(io::stdout(), Theme::detect());
    let played = drive(&term, &mut screen);
    let finished = screen.finish().map(|_| ());
    term.leave();
    played.and(finished)
}

#[cfg(test)]
mod tests;
