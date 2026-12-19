//! The input thread's side of the login box (RFC harness-login).
use super::{Draft, Input, Reader, ctrl};
use crossterm::event::{KeyCode, KeyEvent};

impl Reader {
    /// A key while the login box is open. While a key is typed it goes to a
    /// draft of its own, and only its length leaves this thread until Enter.
    pub(super) fn login_key(&mut self, key: &KeyEvent) -> Vec<Input> {
        use crate::login::Key as Box;
        let stage = self.shared.login();
        if stage != 2 {
            self.secret = Draft::default();
        }
        let ends = key.code == KeyCode::Esc || ctrl(key, 'c');
        if ends {
            self.secret = Draft::default();
            return vec![Input::Login(Box::Esc)];
        }
        if stage == 2 {
            if key.code == KeyCode::Enter {
                let text = std::mem::take(&mut self.secret);
                return vec![Input::Entered(crate::auth::Hidden::new(
                    text.text().trim().to_owned(),
                ))];
            }
            self.secret.key(*key);
            return vec![Input::Masked(self.secret.text().chars().count())];
        }
        let which = match key.code {
            KeyCode::Up | KeyCode::Char('k') => Box::Up,
            KeyCode::Down | KeyCode::Char('j') => Box::Down,
            KeyCode::Enter => Box::Enter,
            _ => return Vec::new(),
        };
        if stage == 3 {
            Vec::new()
        } else {
            vec![Input::Login(which)]
        }
    }
}
