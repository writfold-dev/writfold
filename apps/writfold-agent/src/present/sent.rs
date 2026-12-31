//! A prompt that was sent and that the engine has not yet shown (#1032):
//! the engine writes its journal and asks the policy first, and on a slow
//! disk that takes long. After a moment the prompt stands over the input, so
//! it is never gone from the screen with nothing in its place.
use super::{Present, Step};
use writfold_harness::{event::View, id::AgentId};
use writfold_harness_view::cells::{Room, fit};
use writfold_harness_view::{
    clock::Cause,
    line::{Line, Tone},
};

/// An answer sooner than this needs no word, and the row does not flash.
const SOON_MS: u64 = 200;

#[derive(Default)]
pub(super) struct Sent {
    /// Oldest first, each with when it was sent.
    texts: Vec<(String, u64)>,
    /// How many of them have stood long enough to be shown.
    due: usize,
}

impl Sent {
    pub(super) fn told(&mut self, text: &str, now_ms: u64) {
        self.texts.push((text.to_owned(), now_ms));
    }

    fn heard(&mut self, view: &View) {
        match view {
            View::Prompt { agent, text, .. } if *agent == AgentId::MAIN => {
                if let Some(at) = self.texts.iter().position(|(sent, _)| sent == text) {
                    self.texts.remove(at);
                }
            }
            // It waits for the next request, or came back: both are shown.
            View::Waiting { .. } | View::GivenBack { .. } => self.texts.clear(),
            _ => {}
        }
        self.due = self.due.min(self.texts.len());
    }

    /// Whether the rows to show are others than before.
    pub(super) fn tick(&mut self, now_ms: u64) -> bool {
        let due = (self.texts.iter())
            .take_while(|(_, at)| now_ms.saturating_sub(*at) >= SOON_MS)
            .count();
        std::mem::replace(&mut self.due, due) != due
    }

    /// When the next of them has stood long enough.
    pub(super) fn next(&self) -> Option<u64> {
        let (_, at) = self.texts.get(self.due)?;
        Some(at.saturating_add(SOON_MS))
    }

    pub(super) fn rows(&self, room: Room) -> Vec<Line> {
        let mut rows: Vec<Line> = (self.texts.iter().take(self.due))
            .map(|(text, _)| {
                let words = super::flat(text);
                Line::new(Tone::Dim, fit(&format!("❯ {words}"), room))
            })
            .collect();
        if !rows.is_empty() {
            let hint = "  sent: waiting for the session to take it";
            rows.push(Line::new(Tone::Faint, fit(hint, room)));
        }
        rows
    }
}

impl Present {
    /// `step` is about to go to the engine: a prompt in it is kept in sight.
    pub fn sending(&mut self, step: Step, now_ms: u64) -> Step {
        if let Step::Submit(text) = &step {
            self.sent.told(text, now_ms);
        }
        step
    }

    /// What the engine says ends a wait it names.
    pub fn heard_of<'a>(&mut self, view: &'a View) -> &'a View {
        self.sent.heard(view);
        if let View::Modes(shown) = view {
            self.modes_said(shown);
        }
        if let View::Model(choice) = view {
            self.now_in_use(choice);
        }
        // A call may have made or removed files: the names are walked again.
        if let (View::CallFinished { .. }, Some(names)) = (view, &self.files.names) {
            names.changed();
        }
        view
    }

    pub(super) fn follow_sent(&mut self, now_ms: u64) {
        if self.sent.tick(now_ms) {
            self.clock.mark(Cause::Stream);
        }
    }

    /// The rows of the prompts still on their way, under an empty row.
    pub(super) fn sent_rows(&self, room: Room) -> Vec<Line> {
        let mut rows = self.sent.rows(room);
        if !rows.is_empty() {
            rows.insert(0, Line::new(Tone::Plain, ""));
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(text: &str) -> View {
        View::Prompt {
            agent: AgentId::MAIN,
            text: text.into(),
            places: Vec::new(),
            blocks: Vec::new(),
        }
    }

    #[test]
    fn a_prompt_is_shown_after_a_moment_and_until_the_engine_shows_it() {
        let mut sent = Sent::default();
        sent.told("one", 1_000);
        assert!(!sent.tick(1_000 + SOON_MS - 1));
        assert!(sent.tick(1_000 + SOON_MS));
        assert_eq!(sent.due, 1);
        // Another prompt's answer leaves it.
        sent.heard(&prompt("other"));
        assert_eq!(sent.texts.len(), 1);
        sent.heard(&prompt("one"));
        assert!(sent.texts.is_empty() && sent.due == 0);
        sent.told("two", 2_000);
        sent.heard(&View::Waiting {
            texts: vec!["two".into()],
            blocks: Vec::new(),
        });
        assert!(sent.texts.is_empty());
        sent.told("three", 3_000);
        sent.heard(&View::GivenBack {
            text: "three".into(),
            blocks: Vec::new(),
        });
        assert!(sent.texts.is_empty());
    }
}
