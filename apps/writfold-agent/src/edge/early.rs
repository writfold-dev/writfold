//! What was typed before the program read the terminal (#1500). Until raw
//! mode is set the line discipline turns `enter` into a line end as the byte
//! arrives, and in raw mode that byte is `ctrl+j`, a new line in the prompt.
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, poll, read};
use std::time::Duration;

/// What is waiting is all there at once: this long with nothing ends it.
const WAITING: Duration = Duration::from_millis(20);

/// The events that are there when the reader starts, as they were typed.
pub(super) fn waiting() -> Vec<Event> {
    let mut events = Vec::new();
    while poll(WAITING).unwrap_or(false) {
        match read() {
            Ok(event) => events.push(event),
            Err(_) => break,
        }
    }
    as_typed(events)
}

fn line_end(event: &Event) -> bool {
    matches!(event, Event::Key(key)
        if key.code == KeyCode::Char('j') && key.modifiers == KeyModifiers::CONTROL)
}

/// One line end, at the end, was the `enter` of the line before it. More than
/// one, or one with text after it, may be a paste made before pastes were
/// marked: sending a part of it would be worse than leaving it to be sent.
fn as_typed(mut events: Vec<Event>) -> Vec<Event> {
    let one = events.iter().filter(|event| line_end(event)).count() == 1;
    let last = events
        .iter_mut()
        .rfind(|event| matches!(event, Event::Key(_) | Event::Paste(_)));
    if let Some(last) = last.filter(|last| one && line_end(last)) {
        *last = Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Vec<Event> {
        let key = |code, modifiers| Event::Key(KeyEvent::new(code, modifiers));
        (text.chars())
            .map(|c| match c {
                '\n' => key(KeyCode::Char('j'), KeyModifiers::CONTROL),
                '\r' => key(KeyCode::Enter, KeyModifiers::NONE),
                c => key(KeyCode::Char(c), KeyModifiers::NONE),
            })
            .collect()
    }

    #[test]
    fn only_a_single_last_line_end_is_enter() {
        for (early, read) in [
            ("go\n", "go\r"),
            ("\n", "\r"),
            ("go", "go"),
            ("one\ntwo\n", "one\ntwo\n"),
            ("one\ntwo", "one\ntwo"),
            ("go\r", "go\r"),
            ("", ""),
        ] {
            assert_eq!(as_typed(typed(early)), typed(read), "{early:?}");
        }
        // A resize after it is no key of the operator's.
        let mut events = typed("go\n");
        events.push(Event::Resize(80, 24));
        let mut read = typed("go\r");
        read.push(Event::Resize(80, 24));
        assert_eq!(as_typed(events), read);
    }
}
