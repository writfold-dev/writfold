//! The terminal's mode, owned: raw mode, bracketed paste, optional kitty
//! keyboard disambiguation (#1803), and a hidden cursor while the session runs,
//! all given back when [`Terminal`] is dropped, left, or when any thread panics.
use crate::cursor::{HIDE_CURSOR, SHOW_CURSOR};
use crossterm::terminal;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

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
/// Query kitty keyboard flags followed by DA1 (`CSI c`), answered in order (#1803).
pub const KITTY_PROBE: &str = "\x1b[?u\x1b[c";
/// Enable kitty keyboard disambiguate mode (`flag 1`: distinct `shift+enter`).
pub const KITTY_ON: &str = "\x1b[>1u";
/// Pop kitty keyboard enhancement mode.
pub const KITTY_OFF: &str = "\x1b[<u";

const PROBE_TIMEOUT: Duration = Duration::from_millis(150);

/// Whether the alternate screen is held, by the pager or the full screen.
static OVERLAY: AtomicBool = AtomicBool::new(false);
/// Whether kitty keyboard enhancement (`CSI > 1 u`) was enabled (#1803).
static KITTY: AtomicBool = AtomicBool::new(false);

/// Whether the live terminal supports and enabled kitty `shift+enter` (#1803).
pub fn kitty_active() -> bool {
    KITTY.load(Ordering::SeqCst)
}

/// Record that the overlay took or gave back the alternate screen, so a
/// panic while it is open still leaves it.
pub fn overlay(open: bool) {
    OVERLAY.store(open, Ordering::SeqCst);
}

/// Parse accumulated response bytes from [`KITTY_PROBE`].
/// `Some(true)` once DA1 (`CSI ? ... c`) arrived after `CSI ? <digits> u`,
/// `Some(false)` once DA1 arrived without it, `None` while still waiting.
pub(crate) fn parse_probe(buf: &[u8]) -> Option<bool> {
    let mut saw_kitty = false;
    let mut i = 0_usize;
    while i.saturating_add(2) < buf.len() {
        if buf[i] == 0x1b && buf[i + 1] == b'[' {
            let mut j = i + 2;
            while j < buf.len() && (0x20..=0x3f).contains(&buf[j]) {
                j += 1;
            }
            if j < buf.len() {
                let params = &buf[i + 2..j];
                let final_byte = buf[j];
                if final_byte == b'u'
                    && params.first() == Some(&b'?')
                    && params[1..].iter().all(u8::is_ascii_digit)
                {
                    saw_kitty = true;
                } else if final_byte == b'c' && params.first() == Some(&b'?') {
                    return Some(saw_kitty);
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    None
}

/// Probe `fd` by writing [`KITTY_PROBE`] to `out` and reading ordered answers
/// up to [`PROBE_TIMEOUT`].
pub(crate) fn probe_fd(fd: BorrowedFd<'_>, mut reader: impl Read, out: &mut impl Write) -> bool {
    if out.write_all(KITTY_PROBE.as_bytes()).is_err() || out.flush().is_err() {
        return false;
    }
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let mut buf = Vec::with_capacity(64);
    let mut chunk = [0_u8; 64];
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let ns = i64::try_from(left.as_nanos().min(50_000_000)).unwrap_or(50_000_000);
        let ts = Timespec {
            tv_sec: 0,
            tv_nsec: ns,
        };
        let mut fds = [PollFd::new(&fd, PollFlags::IN)];
        match poll(&mut fds, Some(&ts)) {
            Ok(0) => continue,
            Ok(_) => {
                match reader.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
                if let Some(supported) = parse_probe(&buf) {
                    return supported;
                }
                if buf.len() >= 512 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    false
}

fn probe_stdio() -> bool {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    probe_fd(stdin.as_fd(), stdin.lock(), &mut stdout)
}

/// Give the terminal back: overlay left, kitty mode popped, paste markers off,
/// cursor shown, raw mode off. Safe to run twice.
#[expect(
    clippy::let_underscore_must_use,
    reason = "best-effort restore on exit, drop and panic; nothing is left to report to"
)]
fn restore() {
    let mut stdout = io::stdout();
    if OVERLAY.swap(false, Ordering::SeqCst) {
        let _ = stdout.write_all(LEAVE_OVERLAY.as_bytes());
    }
    if KITTY.swap(false, Ordering::SeqCst) {
        let _ = stdout.write_all(KITTY_OFF.as_bytes());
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
/// the process is about to die.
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
    let kitty = if KITTY.swap(false, Ordering::SeqCst) {
        KITTY_OFF
    } else {
        ""
    };
    let text = format!("{leave}{kitty}{MOUSE_OFF}{PASTE_OFF}{SHOW_CURSOR}{TITLE_BACK}");
    let (wrote, written) = mpsc::channel();
    let spawned = writfold_runtime::threads::try_spawn(move || {
        let _ = rustix::io::write(rustix::stdio::stdout(), text.as_bytes());
        let _ = wrote.send(());
    });
    if spawned {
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
        if probe_stdio() {
            stdout.write_all(KITTY_ON.as_bytes())?;
            stdout.flush()?;
            KITTY.store(true, Ordering::SeqCst);
        }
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

/// The columns to lay out for in a terminal `columns` wide: the full width
/// now that the painter clips every row at the edge (#1799).
fn fit(columns: u16) -> usize {
    usize::from(columns).max(20)
}

#[cfg(test)]
mod width_tests {
    use super::*;

    #[test]
    fn the_layout_follows_the_terminal_up_to_any_width() {
        assert_eq!(fit(160), 160);
        assert_eq!(fit(80), 80);
        assert_eq!(fit(5), 20);
    }

    #[test]
    fn kitty_probe_distinguishes_supported_from_da1_only() -> io::Result<()> {
        assert_eq!(parse_probe(b"\x1b[?0u"), None);
        assert_eq!(parse_probe(b"\x1b[?0u\x1b[?62;22c"), Some(true));
        assert_eq!(parse_probe(b"\x1b[?62;22c"), Some(false));

        let (r1, w1) = rustix::pipe::pipe().map_err(io::Error::other)?;
        let mut sink1 = Vec::new();
        std::fs::File::from(w1).write_all(b"\x1b[?0u\x1b[?62;c")?;
        let f1 = std::fs::File::from(r1);
        assert!(probe_fd(f1.as_fd(), &f1, &mut sink1));
        assert_eq!(sink1, KITTY_PROBE.as_bytes());

        let (r2, w2) = rustix::pipe::pipe().map_err(io::Error::other)?;
        let mut sink2 = Vec::new();
        std::fs::File::from(w2).write_all(b"\x1b[?62;c")?;
        let f2 = std::fs::File::from(r2);
        assert!(!probe_fd(f2.as_fd(), &f2, &mut sink2));
        assert_eq!(sink2, KITTY_PROBE.as_bytes());
        Ok(())
    }
}
