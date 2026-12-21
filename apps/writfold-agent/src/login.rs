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
    /// Start the ChatGPT sign-in: by browser, or by device code.
    Chatgpt { device: bool },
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
    Wait,
}

pub struct Dialog {
    provider: &'static str,
    stage: Stage,
    choice: usize,
    typed: usize,
    /// Why the ChatGPT choices are off, when they are.
    off: Option<String>,
    note: Option<String>,
    told: Vec<String>,
}

const CHOICES: [(&str, &str); 3] = [
    ("Sign in with ChatGPT", "your ChatGPT plan, in the browser"),
    (
        "Sign in with ChatGPT, device code",
        "for a host with no browser",
    ),
    ("Use an API key", "from the provider's dashboard"),
];

impl Dialog {
    pub fn new(provider: &'static str, off: Option<String>) -> Self {
        // The cursor starts on the first choice that is on.
        let choice = if off.is_some() { 2 } else { 0 };
        Dialog {
            provider,
            stage: Stage::Choose,
            choice,
            typed: 0,
            off,
            note: None,
            told: Vec::new(),
        }
    }

    /// What the input thread must do with keys: 1 choose, 2 type a hidden
    /// key, 3 only wait for Esc.
    pub fn stage(&self) -> u8 {
        match self.stage {
            Stage::Choose => 1,
            Stage::Key => 2,
            Stage::Wait => 3,
        }
    }

    pub fn key(&mut self, key: Key) -> Move {
        self.note = None;
        match (self.stage, key) {
            (Stage::Wait, Key::Esc) => Move::Do(Task::Cancel),
            (Stage::Wait, _) => Move::Stay,
            (_, Key::Esc) => Move::Close,
            (Stage::Key, _) => Move::Stay,
            (Stage::Choose, Key::Up) => {
                self.choice = self.step(false);
                Move::Stay
            }
            (Stage::Choose, Key::Down) => {
                self.choice = self.step(true);
                Move::Stay
            }
            (Stage::Choose, Key::Enter) => self.chosen(),
        }
    }

    /// Whether the choice at `at` is switched off.
    fn is_off(&self, at: usize) -> bool {
        self.off.is_some() && at < 2
    }

    /// The next choice that is on, in a direction; the cursor stays when
    /// there is none.
    fn step(&self, down: bool) -> usize {
        let mut at = self.choice;
        loop {
            at = if down {
                (at + 1).min(CHOICES.len() - 1)
            } else {
                at.saturating_sub(1)
            };
            if !self.is_off(at) {
                return at;
            }
            if at == 0 || at == CHOICES.len() - 1 {
                return self.choice;
            }
        }
    }

    fn chosen(&mut self) -> Move {
        if self.choice == 2 {
            self.stage = Stage::Key;
            return Move::Stay;
        }
        if let Some(why) = &self.off {
            self.note = Some(why.clone());
            return Move::Stay;
        }
        self.stage = Stage::Wait;
        self.told = vec!["Starting the sign-in...".to_owned()];
        Move::Do(Task::Chatgpt {
            device: self.choice == 1,
        })
    }

    /// How many characters of the key are typed (never which).
    pub fn masked(&mut self, count: usize) {
        self.typed = count;
    }

    /// Enter on the key row.
    pub fn entered(&mut self, key: Hidden) -> Move {
        if self.stage != Stage::Key {
            return Move::Stay;
        }
        if key.reveal().trim().is_empty() {
            self.note = Some("nothing was entered".to_owned());
            return Move::Stay;
        }
        self.stage = Stage::Wait;
        self.told = vec!["Saving the key...".to_owned()];
        Move::Do(Task::Key(key))
    }

    /// What a flow under way tells the operator.
    pub fn progress(&mut self, progress: &Progress) {
        self.told = match progress {
            Progress::Url { url, opened } => {
                let first = if *opened {
                    "Opening your browser. If it does not open, go to this address:"
                } else {
                    "Open this address in a browser:"
                };
                vec![first.to_owned(), url.clone()]
            }
            Progress::Code { url, code } => {
                vec![
                    format!("Go to {url}"),
                    format!("and enter the code: {code}"),
                ]
            }
        };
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
            Stage::Wait => "  waiting for you · esc cancels",
        };
        rows.push(Line::new(Tone::Dim, hint));
        rows.into_iter()
            .map(|row| layout::fit_line(row, room))
            .collect()
    }

    fn choose_rows(&self, rows: &mut Vec<Line>) {
        for (at, (name, help)) in CHOICES.iter().enumerate() {
            let off = self.is_off(at);
            let mut line = Line::new(Tone::Plain, if at == self.choice { "  > " } else { "    " });
            line.push(
                if off { Tone::Dim } else { Tone::Accent },
                &format!("{}. {name}", at + 1),
            );
            line.push(
                Tone::Dim,
                &format!("  {}", if off { "off: no OAuth client ID" } else { help }),
            );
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
