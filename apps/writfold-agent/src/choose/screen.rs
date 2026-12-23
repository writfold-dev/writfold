//! `/dev/tty` for one list: raw mode, bracketed paste and a hidden cursor,
//! given back when this is dropped and when any thread panics. The rows are
//! painted under the cursor and removed again. It uses only the cursor's and
//! the terminal's markers of the crate, so the panic probe builds it too.
use crate::{
    cursor::{HIDE_CURSOR, SHOW_CURSOR},
    terminal::{PASTE_OFF, PASTE_ON},
};
use crossterm::terminal;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
};
use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

static HELD: AtomicBool = AtomicBool::new(false);

fn tty() -> io::Result<File> {
    OpenOptions::new().read(true).write(true).open("/dev/tty")
}

/// Columns and rows, when there is a terminal to draw on.
pub fn size() -> io::Result<(u16, u16)> {
    tty()?;
    terminal::size()
}

#[expect(
    clippy::let_underscore_must_use,
    reason = "best-effort restore on drop and panic; nothing is left to report to"
)]
fn restore() {
    if !HELD.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Ok(mut tty) = tty() {
        let _ = tty.write_all(PASTE_OFF.as_bytes());
        let _ = tty.write_all(SHOW_CURSOR.as_bytes());
    }
    let _ = terminal::disable_raw_mode();
}

pub struct Screen {
    tty: File,
    /// The cells of each painted row, for the way back up.
    painted: Vec<usize>,
}

impl Screen {
    pub fn open() -> io::Result<Self> {
        let tty = tty()?;
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore();
            previous(info);
        }));
        terminal::enable_raw_mode()?;
        HELD.store(true, Ordering::SeqCst);
        let mut screen = Screen {
            tty,
            painted: Vec::new(),
        };
        screen.tty.write_all(PASTE_ON.as_bytes())?;
        screen.tty.write_all(HIDE_CURSOR.as_bytes())?;
        Ok(screen)
    }

    /// To the first painted row, everything from there cleared. A terminal
    /// narrowed since then holds a long row on several.
    fn back(&self, columns: u16) -> String {
        let columns = usize::from(columns).max(1);
        let up: usize = (self.painted.iter())
            .map(|cells| cells.div_ceil(columns).max(1))
            .sum();
        match up {
            0 => String::new(),
            up => format!("\r\x1b[{up}A\x1b[J"),
        }
    }

    /// Paint these rows (each with its cells) over the last ones.
    pub fn paint(&mut self, rows: &[(String, usize)], columns: u16) -> io::Result<()> {
        let mut out = self.back(columns);
        for (row, _) in rows {
            out.push_str(row);
            out.push_str("\r\n");
        }
        self.painted = rows.iter().map(|(_, cells)| *cells).collect();
        self.tty.write_all(out.as_bytes())?;
        self.tty.flush()
    }

    /// Wait `most` for something to read. `true`: the terminal hung up.
    pub fn wait(&self, most: Duration) -> io::Result<bool> {
        let most = Timespec::try_from(most).map_err(io::Error::other)?;
        let mut fds = [PollFd::new(&self.tty, PollFlags::IN)];
        match poll(&mut fds, Some(&most)) {
            Ok(_) | Err(Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
        let gone = PollFlags::HUP | PollFlags::ERR;
        Ok(fds.iter().any(|fd| fd.revents().intersects(gone)))
    }

    /// Remove the rows, so what comes next follows what came before.
    pub fn erase(&mut self, columns: u16) -> io::Result<()> {
        self.paint(&[], columns)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        restore();
    }
}
