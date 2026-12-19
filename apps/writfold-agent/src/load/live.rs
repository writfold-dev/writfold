//! The standard load in real time, in a real terminal, with the prompt
//! editor live (`writfold-agent --load-live SECONDS`). A PTY or tmux
//! script types into it and reads the screen, so key to painted cell and
//! launch to first prompt are measured outside this process, through the
//! terminal (`tests/inline.py`).
use super::{Mix, start_call, views};
use crate::edge::{self, PASS_TIME};
use crate::inline::Inline;
use crate::present::{Present, Size, Step};
use crate::terminal::Terminal;
use std::io::{self, Stdout};
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthChar;
use writfold_harness::id::CallId;
use writfold_harness_view::{clock::Cause, scene::Scene, status::Fields};

fn place() -> Fields {
    Fields {
        model: Some("load test".into()),
        session: Some("16 agents streaming, one tool flooding".into()),
        ..Fields::default()
    }
}

fn cells(letter: char) -> usize {
    letter.width().unwrap_or(0)
}

/// The load due since `applied` (in ms), up to `now` or [`PASS_TIME`] of
/// work, whichever comes first. The millisecond applied up to.
fn catch_up(scene: &mut Scene, call: &mut CallId, applied: u64, now: u64, mix: Mix) -> u64 {
    let begun = Instant::now();
    let mut due = Vec::new();
    let mut ms = applied;
    while ms < now && begun.elapsed() < PASS_TIME {
        if mix == Mix::Tool && ms.is_multiple_of(super::CALL_MS) {
            *call = start_call(ms, scene);
        }
        due.clear();
        views(ms, mix, *call, &mut due);
        for view in &due {
            scene.apply(view);
        }
        ms = ms.saturating_add(1);
    }
    ms
}

fn drive(term: &Terminal, screen: &mut Inline<Stdout>, seconds: u64, mix: Mix) -> io::Result<()> {
    let mut scene = super::agents();
    let mut present = Present::new(place(), cells);
    if let Some(row) = term.cursor_row() {
        screen.starts_at(row, term.size().1);
    }
    let keys = edge::input(present.shared.clone());
    let started = Instant::now();
    let (mut applied, mut call) = (0_u64, CallId(0));
    let end = seconds.saturating_mul(1_000);
    present.clock.mark(Cause::Input);
    loop {
        let now = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if now >= end {
            return Ok(());
        }
        let before = applied;
        applied = catch_up(&mut scene, &mut call, applied, now, mix);
        if applied > before {
            present.clock.mark(Cause::Stream);
        }
        let (width, height) = term.size();
        let size = Size { width, height };
        present.paint(now, screen, &scene, size, "streaming")?;
        let behind = applied < now;
        let sleep = if behind {
            Duration::ZERO
        } else {
            Duration::from_millis(1)
        };
        if let Some(input) = edge::wait(&keys, Some(sleep)) {
            match present.input(input, screen, &scene, size)? {
                Step::Continue | Step::Submit(_) | Step::Stop(_) | Step::Mail(..) => {}
                Step::Interrupt | Step::Quit => return Ok(()),
            }
        }
    }
}

/// Run the load live for `seconds`, then give the terminal back.
#[expect(
    clippy::panic,
    reason = "--load-panic exists to show the terminal is given back when a worker panics"
)]
pub fn play(seconds: u64, text: bool, panic: bool) -> io::Result<()> {
    let term = Terminal::enter()?;
    if panic {
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(1));
            panic!("a worker thread panicked (--load-panic)");
        });
    }
    let mut screen = Inline::new(io::stdout());
    let mix = if text { Mix::Text } else { Mix::Tool };
    let played = drive(&term, &mut screen, seconds, mix);
    let finished = screen.finish().map(|_| ());
    term.leave();
    played.and(finished)
}
