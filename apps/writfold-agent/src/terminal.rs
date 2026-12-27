//! The terminal's mode, owned: raw mode, bracketed paste and a hidden
//! cursor while the session runs, all given back when [`Terminal`] is
//! dropped, when it is left, or when any thread panics.
use crate::cursor::{HIDE_CURSOR, SHOW_CURSOR};
use crossterm::terminal;
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

pub const PASTE_ON: &str = "\x1b[?2004h";
pub const PASTE_OFF: &str = "\x1b[?2004l";
/// Keep the terminal's title on its stack, to give it back (#1589).
const TITLE_KEPT: &str = "\x1b[22;2t";
/// Empty the title, then take the kept one back: a terminal with no stack is
/// left with an empty title and not with a session's word.
pub const TITLE_BACK: &str = "\x1b]2;\x07\x1b[23;2t";
/// Report presses (SGR coordinates): on only while agent rows show.
pub const MOUSE_ON: &str = "\x1b[?1000h\x1b[?1006h";
/// The same with motion while a button is down, for selecting.
pub const DRAG_ON: &str = "\x1b[?1000h\x1b[?1002h\x1b[?1006h";
pub const MOUSE_OFF: &str = "\x1b[?1002l\x1b[?1000l\x1b[?1006l";
/// Enter and leave the alternate screen, saving and restoring the cursor.
pub const ENTER_OVERLAY: &str = "\x1b[?1049h";
pub const LEAVE_OVERLAY: &str = "\x1b[?1049l";

/// Whether the alternate screen is held, by the pager or the full screen.
static OVERLAY: AtomicBool = AtomicBool::new(false);

/// Record that the overlay took or gave back the alternate screen, so a
/// panic while it is open still leaves it.
pub fn overlay(open: bool) {
    OVERLAY.store(open, Ordering::SeqCst);
}

/// Give the terminal back: overlay left, paste markers off, cursor shown,
/// raw mode off. Safe to run twice.
#[expect(
    clippy::let_underscore_must_use,
    reason = "best-effort restore on exit, drop and panic; nothing is left to report to"
)]
fn restore() {
    let mut stdout = io::stdout();
    if OVERLAY.swap(false, Ordering::SeqCst) {
        let _ = stdout.write_all(LEAVE_OVERLAY.as_bytes());
    }
    let _ = stdout.write_all(MOUSE_OFF.as_bytes());
    let _ = stdout.write_all(PASTE_OFF.as_bytes());
    let _ = stdout.write_all(SHOW_CURSOR.as_bytes());
    let _ = stdout.write_all(TITLE_BACK.as_bytes());
    let _ = stdout.flush();
    let _ = terminal::disable_raw_mode();
    HELD.store(false, Ordering::SeqCst);
}

/// Whether a [`Terminal`] is held.
static HELD: AtomicBool = AtomicBool::new(false);

/// Give the terminal back from a thread that must not wait (#1545), for
/// the process is about to die: what [`restore`] does, past the lock of
/// standard output, which another thread may hold for good. A terminal
/// that stopped reading holds up every write to it, this one too, so the
/// write is left to a thread of its own for [`PATIENCE`], and the mode is
/// set whether or not it was taken. Nothing when no terminal is held.
#[expect(
    clippy::let_underscore_must_use,
    reason = "best-effort restore before the process leaves at once"
)]
pub fn give_back() {
    if !HELD.swap(false, Ordering::SeqCst) {
        return;
    }
    let overlay = OVERLAY.swap(false, Ordering::SeqCst);
    let leave = if overlay { LEAVE_OVERLAY } else { "" };
    let text = format!("{leave}{MOUSE_OFF}{PASTE_OFF}{SHOW_CURSOR}{TITLE_BACK}");
    let (wrote, written) = mpsc::channel();
    let spawned = thread::Builder::new().spawn(move || {
        let _ = rustix::io::write(rustix::stdio::stdout(), text.as_bytes());
        let _ = wrote.send(());
    });
    if spawned.is_ok() {
        let _ = written.recv_timeout(PATIENCE);
    }
    let _ = terminal::disable_raw_mode();
}

/// How long [`give_back`] waits for the terminal to take its last words.
const PATIENCE: Duration = Duration::from_millis(200);

/// The terminal in raw mode, given back when this is dropped, when the
/// process panics on any thread, or by [`Terminal::leave`].
pub struct Terminal {
    left: bool,
}

impl Terminal {
    pub fn enter() -> io::Result<Self> {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore();
            previous(info);
        }));
        terminal::enable_raw_mode()?;
        HELD.store(true, Ordering::SeqCst);
        let mut stdout = io::stdout();
        stdout.write_all(TITLE_KEPT.as_bytes())?;
        stdout.write_all(PASTE_ON.as_bytes())?;
        stdout.write_all(HIDE_CURSOR.as_bytes())?;
        stdout.flush()?;
        Ok(Terminal { left: false })
    }

    /// The cursor's row, asked of the terminal; before the input thread
    /// starts reading, which would take the answer for keys.
    pub fn cursor_row(&self) -> Option<usize> {
        crossterm::cursor::position()
            .ok()
            .map(|(_, row)| usize::from(row))
    }

    /// Columns to lay out for, and rows on screen.
    pub fn size(&self) -> (usize, usize) {
        let (columns, rows) = terminal::size().unwrap_or((80, 24));
        (fit(columns), usize::from(rows))
    }

    pub fn leave(mut self) {
        restore();
        self.left = true;
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if !self.left {
            restore();
        }
    }
}

/// The columns to lay out for in a terminal `columns` wide: all of it
/// but the last column, which a full row would wrap on.
pub fn fit(columns: u16) -> usize {
    usize::from(columns).saturating_sub(1).max(20)
}

#[cfg(test)]
mod width_tests {
    #[test]
    fn the_layout_follows_the_terminal_up_to_any_width() {
        assert_eq!(super::fit(160), 159);
        assert_eq!(super::fit(80), 79);
        assert_eq!(super::fit(5), 20);
    }
}
