//! The terminal's load test (#453), run without a terminal: the scene,
//! the composer, the damage diff and the painter, on simulated time.
//!
//! The standard load: 16 agents streaming 200 tokens a second each (the
//! main one runs a tool instead, which prints 10,000 lines a second and is
//! replaced every ten seconds, so finished blocks reach the scrollback).
//! Every millisecond the views due in it are applied and the frame clock
//! is told; a frame is built and painted whenever the clock says it is
//! due. A key every 97 ms asks for a frame at once.
//!
//! What it measures is the work this process does: applying views,
//! composing and painting into a sink. It is a lower bound on key to
//! painted cell: a terminal emulator's own time and the PTY are not in it
//! (the PTY test in `tests/inline.py` measures those).
use crate::inline::Inline;
use std::io;
use std::time::Instant;
use unicode_width::UnicodeWidthChar;
use writfold_harness::{
    event::View,
    id::{AgentId, CallId},
    tool::Status,
};
use writfold_harness_view::{
    clock::{Cause, FRAME_INTERVAL_MS, FrameClock},
    layout::Room,
    live::Composer,
    scene::Scene,
};

/// Agents streaming, the main one included.
const AGENTS: u32 = 16;
/// Tokens a second each agent streams.
const TOKENS: u64 = 200;
/// Lines a second the main agent's tool prints.
const LINES: u64 = 10_000;
/// How long one tool call runs before the next replaces it.
pub(crate) const CALL_MS: u64 = 10_000;
/// A key arrives this often.
const KEY_MS: u64 = 97;
/// Rows of the live region.
const LIVE_ROWS: usize = 12;

fn cells(letter: char) -> usize {
    letter.width().unwrap_or(0)
}

/// What the main agent does under load.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mix {
    /// A tool printing [`LINES`] lines a second, replaced every
    /// [`CALL_MS`].
    Tool,
    /// A streaming answer at [`TOKENS`] tokens a second that never ends:
    /// the text block grows for the whole run.
    Text,
}

/// The views due in millisecond `ms` of the standard load.
pub fn views(ms: u64, mix: Mix, call: CallId, out: &mut Vec<View>) {
    if mix == Mix::Text {
        for _ in (ms * TOKENS / 1_000)..((ms + 1) * TOKENS / 1_000) {
            out.push(View::Text {
                agent: AgentId::MAIN,
                text: "answer ".to_owned(),
            });
        }
    }
    let lines = if mix == Mix::Tool { LINES } else { 0 };
    for line in (ms * lines / 1_000)..((ms + 1) * lines / 1_000) {
        out.push(View::CallOutput {
            call,
            chunk: format!(
                "   Compiling crate-{} v0.1.{line} (/work/crates/crate-{})",
                line % 97,
                line % 97
            ),
        });
    }
    for agent in 1..AGENTS {
        let due = |t: u64| (t * TOKENS + u64::from(agent) * 7) / 1_000;
        for _ in due(ms)..due(ms + 1) {
            out.push(View::Text {
                agent: AgentId(agent),
                text: "token ".to_owned(),
            });
        }
    }
}

/// Start (and close the last) tool call of the [`Mix::Tool`] load.
pub fn start_call(ms: u64, scene: &mut Scene) -> CallId {
    let call = CallId(ms / CALL_MS + 1);
    if call.0 > 1 {
        scene.apply(&View::CallFinished {
            did: Vec::new(),
            call: CallId(call.0 - 1),
            status: Status::Ok,
            trailer: "# coverage=complete record=ledger:run".to_owned(),
        });
    }
    scene.apply(&View::CallStarted {
        agent: AgentId::MAIN,
        call,
        tool: "run".to_owned(),
        subject: "cargo build".to_owned(),
    });
    call
}

fn micros(since: Instant) -> u128 {
    since.elapsed().as_micros()
}

/// A scene with the load's agents.
pub fn agents() -> Scene {
    let mut scene = Scene::default();
    for agent in 0..AGENTS {
        scene.apply(&View::AgentAdded {
            agent: AgentId(agent),
            parent: (agent > 0).then_some(AgentId::MAIN),
            name: format!("agent-{agent}"),
        });
    }
    scene
}

/// Run the standard load for `seconds` of simulated time at `width`.
pub fn run(width: usize, seconds: u64, mix: Mix) -> io::Result<Report> {
    let mut scene = agents();
    let mut composer = Composer::default();
    let mut screen = Inline::new(io::sink());
    let mut clock = FrameClock::new(FRAME_INTERVAL_MS);
    let room = Room {
        draw: writfold_harness_view::markdown::Draw::Full,
        width,
        measure: cells,
    };
    let (mut builds, mut applies, mut keys) = (Vec::new(), Vec::new(), Vec::new());
    let mut report = Report {
        width,
        seconds,
        mix: format!("{mix:?}"),
        ..Report::default()
    };
    let mut call = CallId(0);
    let mut due = Vec::new();
    for ms in 0..seconds.saturating_mul(1_000) {
        let pass = Instant::now();
        if mix == Mix::Tool && ms.is_multiple_of(CALL_MS) {
            call = start_call(ms, &mut scene);
        }
        due.clear();
        views(ms, mix, call, &mut due);
        for view in &due {
            scene.apply(view);
        }
        clock.mark(Cause::Stream);
        let key = ms % KEY_MS == 0;
        if key {
            clock.mark(Cause::Input);
        }
        let applied = micros(pass);
        applies.push(applied);
        if clock.due(ms) {
            let built = Instant::now();
            screen.paint(composer.compose(&scene, room, LIVE_ROWS))?;
            let took = micros(built);
            clock.painted(ms);
            builds.push(took);
            report.frames = report.frames.saturating_add(1);
            report.max_bytes = report.max_bytes.max(screen.last_bytes);
            if key {
                keys.push(applied.saturating_add(took));
                report.key_frames = report.key_frames.saturating_add(1);
            }
        }
    }
    report.build = spread(builds);
    report.apply = spread(applies);
    report.key = spread(keys);
    report.wrapped_bytes = composer.cache.wrapped_bytes;
    Ok(report)
}

/// The load test at 60 and 120 columns, a tool and a streaming answer,
/// printed.
pub fn print(seconds: u64, children: Option<u32>, out: &mut impl io::Write) -> io::Result<u8> {
    if let Some(children) = children {
        let got = fleet::run(children, seconds.saturating_mul(200).min(2_000) as u32);
        writeln!(
            out,
            "Fleet · {} children streaming · subagent-start to first request p50/p95/p99 {}/{}/{} µs (engine only) · Engine::step p50/p95/p99 {}/{}/{} ns · about {} bytes a child",
            got.children,
            got.start_to_request.p50,
            got.start_to_request.p95,
            got.start_to_request.p99,
            got.step.p50,
            got.step.p95,
            got.step.p99,
            got.bytes_per_child
        )?;
        // The budgets bind in a release build, where the numbers mean
        // something; a debug build prints and passes.
        let over = if cfg!(debug_assertions) {
            Vec::new()
        } else {
            got.over()
        };
        if !over.is_empty() {
            writeln!(out, "over budget: {}", over.join("; "))?;
            return Ok(1);
        }
    }
    for (width, mix) in [
        (60, Mix::Tool),
        (120, Mix::Tool),
        (60, Mix::Text),
        (120, Mix::Text),
    ] {
        let r = run(width, seconds, mix)?;
        writeln!(
            out,
            "{} · width {} · {} s · {} frames, {} stream frames a second · build p50/p95/p99 {}/{}/{} µs · apply p99 {} µs · key p95/p99 {}/{} µs · max {} bytes a frame · {} bytes wrapped",
            r.mix,
            r.width,
            r.seconds,
            r.frames,
            r.stream_frames_per_second(),
            r.build.p50,
            r.build.p95,
            r.build.p99,
            r.apply.p99,
            r.key.p95,
            r.key.p99,
            r.max_bytes,
            r.wrapped_bytes
        )?;
    }
    Ok(0)
}

pub mod fleet;
pub mod live;
mod report;
pub use report::{Report, spread};

#[cfg(test)]
mod tests {
    use super::*;

    /// One simulated second of the standard load: frames are paced and
    /// small. The latency budgets are checked by the release run, not here.
    #[test]
    fn the_standard_load_is_paced_and_small() -> io::Result<()> {
        let r = run(60, 1, Mix::Tool)?;
        println!("{r:?}");
        assert!(r.stream_frames_per_second() <= 60);
        assert!(r.max_bytes <= 16 * 1024, "{} bytes", r.max_bytes);
        Ok(())
    }

    /// A streaming answer that grows for the whole run is wrapped by its
    /// tail: the bytes wrapped stay near the bytes streamed, not their
    /// square.
    #[test]
    fn a_growing_answer_wraps_only_its_tail() -> io::Result<()> {
        let r = run(60, 3, Mix::Text)?;
        let streamed = 3 * TOKENS * 7;
        assert!(r.wrapped_bytes < streamed * 20, "{} bytes", r.wrapped_bytes);
        Ok(())
    }
}
