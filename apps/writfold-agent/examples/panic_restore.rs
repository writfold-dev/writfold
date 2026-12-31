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
//!     panic_restore back     a thread holds standard output for good, and
//!                            another gives the terminal back (#1545)
//!     panic_restore held KB  the drafts' lock is held, then a panic: the
//!                            hook that drafts (#891) gives up and the process
//!                            ends
//!     panic_restore stuck    drafting never returns; the process ends
//!     panic_restore twice    drafting panics; the process ends
#[path = "../src/choose/tty.rs"]
mod choose_tty;
#[path = "../src/cursor.rs"]
mod cursor;
#[path = "../src/faults/hook.rs"]
mod hook;
#[path = "../src/terminal.rs"]
mod terminal;

use std::io::Write;
use std::time::Duration;
use writfold_kb::report::{Class, Drafts, Fault, keep_fault};

fn say(text: &str) {
    let mut out = std::io::stdout();
    let wrote = out.write_all(text.as_bytes()).and_then(|()| out.flush());
    if wrote.is_err() {
        std::process::exit(2);
    }
}

/// Takes the drafts' lock, or has the drafting hang or panic, then panics on
/// the main thread: what a fault does while its draft cannot be kept.
fn faulted(mode: &str, kb: &std::path::Path) {
    let held = (mode == "held")
        .then(|| Drafts::new(&kb.join(".git/writfold")).lock().ok())
        .flatten();
    let (mode_, kb_) = (mode.to_owned(), kb.to_owned());
    hook::install(move |file, line| match mode_.as_str() {
        "stuck" => std::thread::sleep(Duration::from_secs(60)),
        "twice" => out_of_range(),
        _ => {
            let fault = Fault::new("harness", Class::Panic, "apps/x.rs", line);
            let kept = fault.map(|f| keep_fault(&kb_, &kb_, &f, "s-probe", 0));
            say(&format!(
                "\r\ndrafted {file} {}\r\n",
                matches!(kept, Some(Ok(_)))
            ));
        }
    });
    say("\r\npanicking\r\n");
    out_of_range();
    drop(held);
}

/// An out-of-range index known only at run time: an ordinary panic, with no
/// deliberate panic call anywhere.
fn out_of_range() {
    let rows = [1_u8, 2, 3];
    let at = std::hint::black_box(rows.len()) + 2;
    let _ = rows[at];
}

fn choose_panic(leave_cleanly: bool) {
    let Ok(tty) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
    else {
        say("no tty\n");
        std::process::exit(2);
    };
    let Ok(mut guard) = choose_tty::ChooseTty::enter(tty) else {
        say("no raw\n");
        std::process::exit(2);
    };
    let _ = guard.file().metadata();
    let body = format!("{}row1\r\nrow2\r\nready", choose_tty::HIDE_CURSOR);
    let _ = guard
        .file_mut()
        .write_all(body.as_bytes())
        .and_then(|()| guard.file_mut().flush());
    guard.set_drawn_rows(3);
    let _ = guard.drawn_rows();
    if leave_cleanly {
        guard.leave();
        return;
    }
    std::mem::forget(guard);
    let worker = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(300));
        out_of_range();
    });
    #[expect(
        clippy::let_underscore_must_use,
        reason = "the worker's panic payload is not needed here"
    )]
    let _ = worker.join();
    std::thread::sleep(Duration::from_secs(30));
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    if mode == "choose" || mode == "choose-leave" {
        choose_panic(mode == "choose-leave");
        return;
    }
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
    let _ = (
        term.cursor_row(),
        terminal::kitty_active(),
        terminal::KITTY_ON,
        terminal::KITTY_OFF,
    );
    say(&format!("\r\nready {columns}x{rows}\r\n"));
    match mode.as_str() {
        "leave" => term.leave(),
        "back" => {
            std::mem::forget(term);
            // Held for good, as by a thread that is stuck while it prints.
            let held = std::io::stdout().lock();
            let gave = std::thread::spawn(terminal::give_back);
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the thread returns nothing, and a panic in it shows as no restore"
            )]
            let _ = gave.join();
            std::thread::sleep(Duration::from_secs(30));
            drop(held);
        }
        "held" | "stuck" | "twice" => {
            std::mem::forget(term);
            let kb = std::env::args().nth(2).unwrap_or_default();
            faulted(&mode, std::path::Path::new(&kb));
        }
        _ => {
            std::mem::forget(term);
            let worker = std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                out_of_range();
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
