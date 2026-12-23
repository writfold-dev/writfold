//! The input thread's side of the `/login` screen (#1120), and of what it
//! drops when the screen gives way to a box.
use super::{Draft, Input, Reader, ctrl};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, MouseButton, MouseEventKind};

fn chosen(key: &KeyEvent) -> Option<crate::login::Key> {
    use crate::login::Key;
    match key.code {
        _ if !key.modifiers.is_empty() => None,
        KeyCode::Up => Some(Key::Up),
        KeyCode::Down => Some(Key::Down),
        KeyCode::Enter => Some(Key::Enter),
        KeyCode::Char('x') => Some(Key::SignOut),
        KeyCode::Char('y') => Some(Key::Yes),
        KeyCode::Char('n') => Some(Key::No),
        KeyCode::Char(digit) => (digit.to_digit(10))
            .and_then(|digit| u8::try_from(digit).ok())
            .map(Key::Digit),
        _ => None,
    }
}

impl Reader {
    /// Whether `event` was meant for a screen that has given way, and must
    /// reach neither the box nor the prompt.
    pub(super) fn hushed(&mut self, event: &Event) -> bool {
        let stage = self.shared.hush_stage();
        // Esc and Ctrl+C answer no box, and always work.
        let stops = matches!(event, Event::Key(key)
            if key.code == KeyCode::Esc || ctrl(key, 'c'));
        if stage == 0 || (stage == 1 && stops) {
            return false;
        }
        let key = matches!(event, Event::Key(key) if key.kind != KeyEventKind::Release);
        let paste = matches!(event, Event::Paste(_));
        let press = matches!(event, Event::Mouse(mouse)
            if mouse.kind == MouseEventKind::Down(MouseButton::Left));
        if stage == 2 {
            // A paste with no key before it began before the box took keys.
            if key || paste {
                self.shared.end_hush();
            }
            return paste;
        }
        let drops = key || paste || press;
        if drops {
            self.secret = Draft::default();
            self.shared.note_hushed();
        }
        drops
    }

    /// A key while the screen is open. While a key is typed it goes to a
    /// draft of its own, and only its length leaves this thread until Enter.
    pub(super) fn login_key(&mut self, key: &KeyEvent) -> Vec<Input> {
        use crate::login::Key as Screen;
        let stage = self.shared.login();
        if stage != 2 {
            self.secret = Draft::default();
        }
        let ends = key.code == KeyCode::Esc || ctrl(key, 'c');
        if ends {
            self.secret = Draft::default();
            return vec![Input::Login(Screen::Esc)];
        }
        if stage == 2 {
            if key.code == KeyCode::Enter {
                let text = std::mem::take(&mut self.secret);
                return vec![Input::Entered(crate::auth::Hidden::new(
                    text.text().trim().to_owned(),
                ))];
            }
            if !ctrl(key, 'j') {
                self.secret.key(*key);
            }
            return vec![Input::Masked(self.secret.text().chars().count())];
        }
        if stage == 3 {
            return Vec::new();
        }
        chosen(key).map(Input::Login).into_iter().collect()
    }
}
