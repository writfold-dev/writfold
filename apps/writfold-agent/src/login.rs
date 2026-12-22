//! The login box under the prompt (`/login`), in Claude Code's manner: the
//! choices with the selected one filled, a masked row for a key, the
//! address to open for a browser sign-in. A pure state machine: a key goes
//! in, and what to do (or nothing) comes out; the loop does the work.
use crate::auth::Hidden;
use crate::auth::flow::Progress;
use writfold_harness_view::{
    layout::{self, Room},
    line::{Fill, Line, Tone},
};

/// The keys of the box's choosing stage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    Enter,
    Esc,
}

/// What the loop is asked to do.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Task {
    /// Store this key.
    Key(Hidden),
    /// Start the ChatGPT sign-in in the browser.
    Chatgpt,
    /// The address the operator's browser ended on, pasted.
    Pasted(Hidden),
    /// Give up the sign-in under way.
    Cancel,
}

/// What a key did to the box.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Move {
    Stay,
    Close,
    Do(Task),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stage {
    Choose,
    Key,
    /// Waiting for the browser; an address may be pasted instead.
    Browser,
    Wait,
}

pub struct Dialog {
    provider: &'static str,
    stage: Stage,
    choice: usize,
    typed: usize,
    note: Option<String>,
    told: Vec<String>,
}

const CHOICES: [(&str, &str); 2] = [
    (
        "Continue with ChatGPT",
        "use your ChatGPT plan; opens your browser",
    ),
    ("Use an API key", "from the provider's dashboard"),
];

impl Dialog {
    pub fn new(provider: &'static str) -> Self {
        Dialog {
            provider,
            stage: Stage::Choose,
            choice: 0,
            typed: 0,
            note: None,
            told: Vec::new(),
        }
    }

    /// What the input thread must do with keys: 1 choose, 2 type hidden
    /// text, 3 only wait for Esc.
    pub fn stage(&self) -> u8 {
        match self.stage {
            Stage::Choose => 1,
            Stage::Key | Stage::Browser => 2,
            Stage::Wait => 3,
        }
    }

    pub fn key(&mut self, key: Key) -> Move {
        self.note = None;
        match (self.stage, key) {
            (Stage::Wait | Stage::Browser, Key::Esc) => Move::Do(Task::Cancel),
            (Stage::Wait | Stage::Browser, _) => Move::Stay,
            (_, Key::Esc) => Move::Close,
            (Stage::Key, _) => Move::Stay,
            (Stage::Choose, Key::Up) => {
                self.choice = self.choice.saturating_sub(1);
                Move::Stay
            }
            (Stage::Choose, Key::Down) => {
                self.choice = (self.choice + 1).min(CHOICES.len() - 1);
                Move::Stay
            }
            (Stage::Choose, Key::Enter) => self.chosen(),
        }
    }

    fn chosen(&mut self) -> Move {
        if self.choice == 1 {
            self.stage = Stage::Key;
            return Move::Stay;
        }
        self.stage = Stage::Wait;
        self.told = vec!["Starting the sign-in...".to_owned()];
        Move::Do(Task::Chatgpt)
    }

    /// How many characters of the key are typed (never which).
    pub fn masked(&mut self, count: usize) {
        self.typed = count;
    }

    /// Enter on the hidden row: a key, or the address pasted back.
    pub fn entered(&mut self, key: Hidden) -> Move {
        if !matches!(self.stage, Stage::Key | Stage::Browser) {
            return Move::Stay;
        }
        if key.reveal().trim().is_empty() {
            self.note = Some("nothing was entered".to_owned());
            return Move::Stay;
        }
        self.typed = 0;
        if self.stage == Stage::Browser {
            self.stage = Stage::Wait;
            self.told = vec!["Finishing the sign-in...".to_owned()];
            return Move::Do(Task::Pasted(key));
        }
        self.stage = Stage::Wait;
        self.told = vec!["Saving the key...".to_owned()];
        Move::Do(Task::Key(key))
    }

    /// What a flow under way tells the operator.
    pub fn progress(&mut self, progress: &Progress) {
        let Progress::Url { link, url, opened } = progress;
        self.stage = Stage::Browser;
        self.typed = 0;
        let first = if *opened {
            "Opening your browser. If it does not open, click or copy this link:"
        } else {
            "Open this link in your browser:"
        };
        self.told = vec![first.to_owned(), link.clone(), url.clone()];
    }

    pub fn rows(&self, room: Room) -> Vec<Line> {
        let mut rows = vec![Line::new(
            Tone::Strong,
            format!("  Sign in to {}", self.provider),
        )];
        match self.stage {
            Stage::Choose => self.choose_rows(&mut rows),
            Stage::Key => {
                rows.push(Line::new(
                    Tone::Dim,
                    "  Paste your API key (input is hidden)",
                ));
                let dots = "\u{2022}".repeat(self.typed.min(room.width.saturating_sub(6)));
                rows.push(Line::new(Tone::Plain, format!("  > {dots}")));
            }
            Stage::Browser => self.browser_rows(&mut rows, room),
            Stage::Wait => {
                let width = room.width.saturating_sub(4).max(8);
                for text in &self.told {
                    let letters: Vec<char> = text.chars().collect();
                    for piece in letters.chunks(width) {
                        rows.push(Line::new(
                            Tone::Plain,
                            format!("  {}", piece.iter().collect::<String>()),
                        ));
                    }
                }
            }
        }
        if let Some(note) = &self.note {
            rows.push(Line::new(Tone::Warn, format!("  {note}")));
        }
        let hint = match self.stage {
            Stage::Choose => "  up/down choose · enter select · esc cancel",
            Stage::Key => "  enter saves · esc cancels",
            Stage::Browser => "  waiting for your browser · esc cancels",
            Stage::Wait => "  one moment · esc cancels",
        };
        rows.push(Line::new(Tone::Dim, hint));
        rows.into_iter()
            .map(|row| layout::fit_line(row, room))
            .collect()
    }

    /// The link, which is short enough to click; under it, for a browser on
    /// another machine, the issuer's own address and where to paste what it
    /// ends on.
    fn browser_rows(&self, rows: &mut Vec<Line>, room: Room) {
        let width = room.width.saturating_sub(4).max(8);
        let mut told = self.told.iter();
        for (text, tone) in told.by_ref().take(2).zip([Tone::Plain, Tone::Accent]) {
            rows.push(Line::new(tone, format!("  {text}")));
        }
        rows.push(Line::new(
            Tone::Dim,
            "  Browser on another machine? Open this instead, then paste the address it ends on:",
        ));
        for text in told {
            let letters: Vec<char> = text.chars().collect();
            for piece in letters.chunks(width) {
                rows.push(Line::new(
                    Tone::Dim,
                    format!("  {}", piece.iter().collect::<String>()),
                ));
            }
        }
        let dots = "\u{2022}".repeat(self.typed.min(room.width.saturating_sub(6)));
        rows.push(Line::new(Tone::Plain, format!("  > {dots}")));
    }

    fn choose_rows(&self, rows: &mut Vec<Line>) {
        for (at, (name, help)) in CHOICES.iter().enumerate() {
            let mut line = Line::new(Tone::Plain, if at == self.choice { "  > " } else { "    " });
            line.push(Tone::Accent, &format!("{}. {name}", at + 1));
            line.push(Tone::Dim, &format!("  {help}"));
            rows.push(if at == self.choice {
                line.filled(Fill::Focus)
            } else {
                line
            });
        }
    }
}

#[cfg(test)]
mod tests;
