//! Owns `/dev/tty` in raw mode for `writfold-agent choose` (#1155), drawing
//! under the cursor on the normal screen and erasing every drawn row plus
//! restoring cooked mode on normal exit, `Drop`, signal, and worker/main panic.
use crossterm::terminal;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Cursor hide/show sequences for `/dev/tty`.
pub const HIDE_CURSOR: &str = "\x1b[?25l";
pub const SHOW_CURSOR: &str = "\x1b[?25h";

static HELD: AtomicBool = AtomicBool::new(false);
static DRAWN_ROWS: AtomicUsize = AtomicUsize::new(0);

/// Build the sequence that erases `rows` drawn below the box's top row and
/// returns the cursor to the box's top-left cell with the cursor visible.
pub fn erase_sequence(rows: usize) -> String {
    let mut out = String::new();
    if rows > 1 {
        out.push_str(&format!("\x1b[{}A", rows.saturating_sub(1)));
    }
    if rows > 0 {
        out.push_str("\r\x1b[2K\x1b[J");
    }
    out.push_str(SHOW_CURSOR);
    out
}

/// Restore `/dev/tty`: erase all drawn rows, show cursor, disable raw mode.
/// Safe to call multiple times (normal exit, drop, signal, panic hook).
#[expect(
    clippy::let_underscore_must_use,
    reason = "best-effort terminal restore on exit, drop, signal, and panic"
)]
pub fn restore() {
    if !HELD.swap(false, Ordering::SeqCst) {
        return;
    }
    let rows = DRAWN_ROWS.swap(0, Ordering::SeqCst);
    let seq = erase_sequence(rows);
    if let Ok(mut tty) = OpenOptions::new().write(true).open("/dev/tty") {
        let _ = tty.write_all(seq.as_bytes());
        let _ = tty.flush();
    }
    let _ = terminal::disable_raw_mode();
}

/// Guard owning `/dev/tty` in raw mode for `choose`.
pub struct ChooseTty {
    tty: File,
    left: bool,
}

impl ChooseTty {
    /// Open `/dev/tty` read-write, install the panic restore hook, and enable
    /// raw mode. Nothing is written to `/dev/tty` if any check fails.
    pub fn enter(tty: File) -> io::Result<Self> {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore();
            previous(info);
        }));
        terminal::enable_raw_mode()?;
        DRAWN_ROWS.store(0, Ordering::SeqCst);
        HELD.store(true, Ordering::SeqCst);
        Ok(ChooseTty { tty, left: false })
    }

    pub fn file(&self) -> &File {
        &self.tty
    }

    pub fn file_mut(&mut self) -> &mut File {
        &mut self.tty
    }

    /// Record how many rows are currently painted under the box's top row.
    pub fn set_drawn_rows(&self, rows: usize) {
        DRAWN_ROWS.store(rows, Ordering::SeqCst);
    }

    pub fn drawn_rows(&self) -> usize {
        DRAWN_ROWS.load(Ordering::SeqCst)
    }

    /// Erase the drawn list and restore cooked mode cleanly.
    pub fn leave(mut self) {
        restore();
        self.left = true;
    }
}

impl Drop for ChooseTty {
    fn drop(&mut self) {
        if !self.left {
            restore();
        }
    }
}
