//! Hidden `writfold-agent choose` subcommand (#1155): draws one checkbox list
//! on `/dev/tty`, erases its rows on exit, and prints ticked IDs to stdout.
//!
//! Exit codes:
//! - `0`: answered (Enter prints ticked IDs in row order; Esc / `q` prints none).
//! - `130`: interrupted by Ctrl+C or signal.
//! - `2`: cannot draw (no `/dev/tty`, `TERM=dumb`, `< 40` columns, or invalid
//!   arguments); one line on stderr and zero bytes written to `/dev/tty`.
mod parse;
pub(crate) mod tty;

use crate::inline::{self, BEGIN, END};
use crate::theme::Theme;
use crossterm::terminal;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::env;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use tty::{ChooseTty, HIDE_CURSOR};
use writfold_harness_view::cells::Room;
use writfold_harness_view::choose::{ARM_MS, Key, MIN_COLS, Outcome, State};

/// Entrypoint from `main.rs`; returns `None` when `args` is not `choose`.
pub(crate) fn main_with(args: &[String]) -> Option<ExitCode> {
    if args.first().map(String::as_str) != Some("choose") {
        return None;
    }
    Some(run(&args[1..]))
}

fn fail(why: &str) -> ExitCode {
    let _ = writeln!(io::stderr(), "choose: {why}");
    ExitCode::from(2)
}

fn run(args: &[String]) -> ExitCode {
    let spec = match parse::parse(args) {
        Ok(spec) => spec,
        Err(why) => return fail(&why),
    };
    if env::var("TERM").unwrap_or_default() == "dumb" {
        return fail("TERM=dumb cannot draw the list");
    }
    let tty_file = match OpenOptions::new().read(true).write(true).open("/dev/tty") {
        Ok(file) => file,
        Err(_) => return fail("no controlling terminal (/dev/tty)"),
    };
    let width = match terminal_width() {
        Some(w) if w >= MIN_COLS => w,
        Some(w) => {
            return fail(&format!(
                "terminal is {w} columns wide (need at least {MIN_COLS})"
            ));
        }
        None => return fail("cannot read terminal width"),
    };
    let theme = Theme::detect();
    let mut state = State::new(spec);
    state.bare = theme.colourless();
    let mut guard = match ChooseTty::enter(tty_file) {
        Ok(guard) => guard,
        Err(why) => return fail(&format!("cannot enter raw mode: {why}")),
    };
    crate::signals::at_signal(tty::restore);
    drain_input(guard.file());
    if paint_frame(&mut guard, &state, width, &theme).is_err() {
        guard.leave();
        return fail("failed to write to /dev/tty");
    }
    let first_paint = Instant::now();
    let outcome = event_loop(&mut guard, &mut state, width, &theme, first_paint);
    guard.leave();
    match outcome {
        Outcome::Finished(ids) => {
            let mut out = io::stdout().lock();
            for id in ids {
                if writeln!(out, "{id}").is_err() {
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
        Outcome::Interrupted | Outcome::Continue => ExitCode::from(130),
    }
}

fn terminal_width() -> Option<usize> {
    let (cols, _) = terminal::size().ok()?;
    Some(usize::from(cols))
}

fn paint_frame(
    guard: &mut ChooseTty,
    state: &State,
    width: usize,
    theme: &Theme,
) -> io::Result<()> {
    let room = Room {
        width,
        measure: theme.measure(),
        draw: theme.draw(true),
    };
    let lines = state.paint(room);
    let prev = guard.drawn_rows();
    let mut buf = String::new();
    buf.push_str(BEGIN);
    if prev == 0 {
        buf.push_str(HIDE_CURSOR);
    } else {
        if prev > 1 {
            buf.push_str(&format!("\x1b[{}A", prev.saturating_sub(1)));
        }
        buf.push('\r');
    }
    for (idx, line) in lines.iter().enumerate() {
        inline::row(&mut buf, line, Some(width), theme);
        if idx.saturating_add(1) < lines.len() {
            buf.push_str("\r\n");
        }
    }
    if lines.len() < prev {
        buf.push_str("\x1b[J");
    }
    buf.push_str(END);
    guard.file_mut().write_all(buf.as_bytes())?;
    guard.file_mut().flush()?;
    guard.set_drawn_rows(lines.len());
    Ok(())
}

/// Empty any already-buffered bytes on `/dev/tty` before the first read (#970).
fn drain_input(tty: &File) {
    let mut buf = [0_u8; 64];
    loop {
        if !poll_ready(tty, Duration::ZERO) {
            break;
        }
        match (&*tty).read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

fn poll_ready(tty: &File, wait: Duration) -> bool {
    let fd = tty.as_fd();
    let mut fds = [PollFd::new(&fd, PollFlags::IN)];
    let ts = Timespec {
        tv_sec: i64::try_from(wait.as_secs()).unwrap_or(0),
        tv_nsec: i64::from(wait.subsec_nanos()),
    };
    matches!(poll(&mut fds, Some(&ts)), Ok(n) if n > 0)
}

fn event_loop(
    guard: &mut ChooseTty,
    state: &mut State,
    mut width: usize,
    theme: &Theme,
    first_paint: Instant,
) -> Outcome {
    let arm = Duration::from_millis(ARM_MS);
    loop {
        if crate::signals::came().is_some() {
            return Outcome::Interrupted;
        }
        if let Some(now_w) = terminal_width().filter(|&w| w >= MIN_COLS && w != width) {
            width = now_w;
            if paint_frame(guard, state, width, theme).is_err() {
                return Outcome::Interrupted;
            }
        }
        if !poll_ready(guard.file(), Duration::from_millis(25)) {
            continue;
        }
        let Some(key) = read_key(guard.file()) else {
            continue;
        };
        if first_paint.elapsed() < arm {
            continue;
        }
        match state.key(key) {
            Outcome::Continue => {
                if paint_frame(guard, state, width, theme).is_err() {
                    return Outcome::Interrupted;
                }
            }
            done => return done,
        }
    }
}

fn read_key(tty: &File) -> Option<Key> {
    let mut b = [0_u8; 1];
    if (&*tty).read(&mut b).ok()? == 0 {
        return None;
    }
    match b[0] {
        0x03 => Some(Key::CtrlC),
        b' ' => Some(Key::Space),
        b'\r' | b'\n' => Some(Key::Enter),
        b'q' | b'Q' => Some(Key::Quit),
        b'k' => Some(Key::Up),
        b'j' => Some(Key::Down),
        b'1'..=b'9' => Some(Key::Digit(b[0].saturating_sub(b'0'))),
        0x1b => read_escape(tty),
        _ => None,
    }
}

fn read_escape(tty: &File) -> Option<Key> {
    if !poll_ready(tty, Duration::from_millis(25)) {
        return Some(Key::Esc);
    }
    let mut seq = [0_u8; 8];
    let n = (&*tty).read(&mut seq).unwrap_or(0);
    match seq.get(..n) {
        Some([b'[', b'A', ..]) | Some([b'O', b'A', ..]) => Some(Key::Up),
        Some([b'[', b'B', ..]) | Some([b'O', b'B', ..]) => Some(Key::Down),
        _ => None,
    }
}
