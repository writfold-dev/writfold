//! The edge: where the terminal's input and the engine's events meet the
//! paint loop. Input is read on its own thread, so typing never waits on a
//! model, a tool or Core, and arrives through a bounded queue that never
//! drops: a full queue makes the reader wait, it does not lose a key.
//! The loop does at most [`PASS_EVENTS`] events or [`PASS_TIME`] of engine
//! work before it paints, and sleeps on the queue with no timer when
//! nothing is due, so an idle session wakes for nothing.
use ratatui::crossterm::event::{self, Event as Key, KeyCode, KeyEventKind, KeyModifiers};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::Duration;

/// Engine events handled in one pass before the frame is painted.
pub const PASS_EVENTS: usize = 64;
/// Engine time spent in one pass before the frame is painted.
pub const PASS_TIME: Duration = Duration::from_millis(2);
/// Input waiting to be handled. Lossless: a full queue blocks the reader.
const QUEUE: usize = 256;

/// What the terminal said, in the loop's terms.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Input {
    /// A key that changes what is shown (typing, navigation).
    Key,
    /// The operator asked to leave: `q`, Esc, Ctrl+C or Ctrl+D.
    Quit,
    /// The terminal changed size.
    Resize,
}

fn read(key: Key) -> Option<Input> {
    match key {
        Key::Key(key) if key.kind != KeyEventKind::Release => {
            let stop = key.modifiers.contains(KeyModifiers::CONTROL)
                && matches!(key.code, KeyCode::Char('c' | 'd'));
            if stop || matches!(key.code, KeyCode::Char('q') | KeyCode::Esc) {
                Some(Input::Quit)
            } else {
                Some(Input::Key)
            }
        }
        Key::Resize(..) => Some(Input::Resize),
        _ => None,
    }
}

fn reader(to: &SyncSender<Input>) {
    while let Ok(key) = event::read() {
        if let Some(input) = read(key)
            && to.send(input).is_err()
        {
            return;
        }
    }
}

/// Start reading the terminal on its own thread.
pub fn input() -> Receiver<Input> {
    let (to, from) = mpsc::sync_channel(QUEUE);
    std::thread::spawn(move || reader(&to));
    from
}

/// Wait for input until `timeout`, or with no timer at all when `None`.
/// `None` back means nothing arrived in time; a closed queue reads as
/// `Quit`.
pub fn wait(from: &Receiver<Input>, timeout: Option<Duration>) -> Option<Input> {
    match timeout {
        None => Some(from.recv().unwrap_or(Input::Quit)),
        Some(limit) => match from.recv_timeout(limit) {
            Ok(input) => Some(input),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Input::Quit),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_queue_waits_and_loses_nothing() {
        let (to, from) = mpsc::sync_channel(2);
        let writer = std::thread::spawn(move || {
            for _ in 0..1_000 {
                if to.send(Input::Key).is_err() {
                    return false;
                }
            }
            to.send(Input::Quit).is_ok()
        });
        let mut keys = 0;
        while let Some(input) = wait(&from, Some(Duration::from_secs(5))) {
            match input {
                Input::Key => keys += 1,
                Input::Quit | Input::Resize => break,
            }
        }
        assert_eq!(keys, 1_000);
        assert!(writer.join().unwrap_or(false));
    }

    #[test]
    fn nothing_due_and_nothing_typed_is_a_quiet_timeout() {
        let (_to, from) = mpsc::sync_channel::<Input>(1);
        assert_eq!(wait(&from, Some(Duration::from_millis(1))), None);
    }
}
