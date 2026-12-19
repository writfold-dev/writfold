//! The login box on the loop's side (RFC harness-login): opening it,
//! its keys, and what the loop tells it back.
use super::{Present, Step};
use crate::auth::flow::Progress;
use crate::login::{Dialog, Move, Task};
use crate::surface::Outcome;

impl Present {
    /// `/login`: open the box. `off` says why the ChatGPT choices are off.
    pub fn open_login(&mut self, provider: &'static str, off: Option<String>) {
        self.login = Some(Dialog::new(provider, off));
        self.sync_login();
    }

    /// The loop's answer after a sign-in ended: the box closes and says how.
    pub fn login_done(&mut self, text: String) {
        self.login = None;
        self.note = Some(text);
        self.sync_login();
    }

    /// A flow under way has something to show.
    pub fn login_progress(&mut self, progress: &Progress) {
        if let Some(dialog) = self.login.as_mut() {
            dialog.progress(progress);
        }
    }

    /// Say a line under the prompt: the answer of `/status` and `/logout`.
    pub fn say(&mut self, text: String) {
        self.note = Some(text);
    }

    fn sync_login(&self) {
        self.shared
            .set_login(self.login.as_ref().map_or(0, Dialog::stage));
    }

    fn moved(&mut self, moved: Move) -> Step {
        let step = match moved {
            Move::Stay => Step::Continue,
            Move::Close => {
                self.login = None;
                Step::Continue
            }
            Move::Do(Task::Cancel) => {
                self.login = None;
                self.note = Some("sign-in cancelled".to_owned());
                Step::Auth(Task::Cancel)
            }
            Move::Do(task) => Step::Auth(task),
        };
        self.sync_login();
        step
    }

    /// A key, a count of typed letters, or the finished key.
    pub(super) fn login_input(&mut self, outcome: &Outcome) -> Step {
        let Some(dialog) = self.login.as_mut() else {
            return Step::Continue;
        };
        let moved = match outcome.clone() {
            Outcome::Login(key) => dialog.key(key),
            Outcome::Masked(count) => {
                dialog.masked(count);
                Move::Stay
            }
            Outcome::Entered(text) => dialog.entered(text),
            _ => Move::Stay,
        };
        self.moved(moved)
    }
}
