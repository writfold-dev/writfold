//! The terminal's panic-restore check (#453): the real `terminal.rs`, built
//! into a probe that is never shipped (examples are not part of a release
//! build) and driven in a pseudo-terminal by `tests/panic_restore.py`. It
//! takes the terminal the way a session does (raw mode, paste markers, a
//! hidden cursor, mouse reporting, the alternate screen), then a worker
//! thread panics. The probe forgets its `Terminal`, so only the panic hook
//! can give the terminal back: a restore by `Drop` would not count.
//!
//!     panic_restore worker   a thread panics; the hook must restore
//!     panic_restore leave    `Terminal::leave`, the normal exit
#[path = "../src/cursor.rs"]
mod cursor;
#[path = "../src/terminal.rs"]
mod terminal;

use std::io::Write;
use std::time::Duration;

fn say(text: &str) {
    let mut out = std::io::stdout();
    let wrote = out.write_all(text.as_bytes()).and_then(|()| out.flush());
    if wrote.is_err() {
        std::process::exit(2);
    }
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let Ok(term) = terminal::Terminal::enter() else {
        say("no terminal\n");
        std::process::exit(2);
    };
    say(terminal::MOUSE_ON);
    say(terminal::DRAG_ON);
    say(terminal::ENTER_OVERLAY);
    terminal::overlay(true);
    // Shown only so that every part of `terminal.rs` is used.
    let (columns, rows) = term.size();
    let _ = term.cursor_row();
    say(&format!("\r\nready {columns}x{rows}\r\n"));
    match mode.as_str() {
        "leave" => term.leave(),
        _ => {
            std::mem::forget(term);
            let worker = std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                // An out-of-range index known only at run time: an ordinary
                // panic, with no deliberate panic call anywhere.
                let rows = [1_u8, 2, 3];
                let at = std::hint::black_box(rows.len()) + 2;
                let _ = rows[at];
            });
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the worker's panic payload is not needed here"
            )]
            let _ = worker.join();
            // Alive and unrestored by `Drop`: whatever the terminal looks
            // like now is the hook's doing.
            std::thread::sleep(Duration::from_secs(30));
        }
    }
}
