//! `/login` as a screen (#1120): the providers, each one's own steps, the
//! check, and sign-out of one. A pure state machine: a key goes in and what
//! to do comes out; the loop does the work and tells it what came of it.
use crate::auth::Hidden;
use crate::auth::check::Checked;
use crate::auth::flow::Progress;

pub mod card;
mod page;

pub use card::{Card, Held, Kind};

/// A key of the screen's choosing stages.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    Enter,
    Esc,
    /// A row by its number, from 1.
    Digit(u8),
    /// `x`: sign out of the row in focus.
    SignOut,
    Yes,
    No,
}

/// What the loop is asked to do.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Task {
    /// Check this key at `base`, and store it unless it is refused.
    Key {
        provider: String,
        base: String,
        key: Hidden,
    },
    /// Start the sign-in in the browser.
    Browser(String),
    /// The address the operator's browser ended on, pasted.
    Pasted(Hidden),
    /// Give up what is under way.
    Cancel,
    SignOut(String),
    Copy(String),
    /// Open the browser at the address again.
    Open(String),
    /// Open `/model`.
    Models,
    /// Keep the key the provider would not list models for, or store nothing.
    Keep(bool),
}

/// What a key did to the screen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Move {
    Stay,
    Close,
    Do(Task),
}

/// Where the operator is. `card` and `way` are places in the lists.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Stage {
    List,
    Ways,
    Notice {
        way: usize,
    },
    Place {
        way: usize,
    },
    /// The masked row for a key, and what was said of the last one.
    Key {
        way: usize,
        base: String,
        refused: Option<String>,
    },
    Browser {
        link: String,
        url: String,
        opened: bool,
    },
    /// The masked row for the address the browser ended on.
    Paste {
        link: String,
        url: String,
        opened: bool,
    },
    /// Something is under way: what it is.
    Wait(String),
    Works {
        models: Vec<String>,
    },
    /// Stored, and not checked: why.
    Silent(String),
    SignOut,
    /// 403: what the provider said, and whether to keep the key.
    Forbidden {
        code: u16,
        said: String,
        base: String,
    },
}

pub struct Dialog {
    cards: Vec<Card>,
    /// The card the steps are of.
    card: usize,
    stage: Stage,
    focus: usize,
    typed: usize,
    /// A line about what just happened, over the list or the step.
    note: Option<String>,
    /// The session's model, as a sign-in leaves it.
    pub model: String,
    /// The agent whose request waits for the operator.
    asker: Option<String>,
    /// A step ended without a sign-in, and no key has been pressed since.
    failed: bool,
    /// What a sign-in or sign-out made here came to.
    done: Option<String>,
}

impl Dialog {
    pub fn new(cards: Vec<Card>, model: String) -> Self {
        Dialog {
            cards,
            card: 0,
            stage: Stage::List,
            focus: 0,
            typed: 0,
            note: None,
            model,
            asker: None,
            failed: false,
            done: None,
        }
    }

    /// The cards as they are now.
    pub fn set_cards(&mut self, cards: Vec<Card>) {
        self.cards = cards;
        self.card = self.card.min(self.cards.len().saturating_sub(1));
    }

    /// The choice the focus rests on.
    pub fn focus(&self) -> usize {
        self.focus
    }

    fn here(&self) -> Option<&Card> {
        self.cards.get(self.card)
    }

    /// What the input thread must do with keys: 1 choose, 2 type hidden
    /// text, 3 only wait for Esc.
    pub fn stage(&self) -> u8 {
        match self.stage {
            Stage::Key { .. } | Stage::Paste { .. } => 2,
            Stage::Wait(_) => 3,
            _ => 1,
        }
    }

    /// Whether a sign-in is under way or being typed, or has just failed:
    /// the screen does not give these up for a box.
    pub fn busy(&self) -> bool {
        self.failed
            || matches!(
                self.stage,
                Stage::Key { .. }
                    | Stage::Paste { .. }
                    | Stage::Browser { .. }
                    | Stage::Wait(_)
                    | Stage::Forbidden { .. }
            )
    }

    /// An agent asks, or no longer does.
    pub fn waiting(&mut self, asker: Option<String>) {
        self.asker = asker;
    }

    /// Whether a step failed and its reason has yet to be seen.
    pub fn failed_unseen(&self) -> bool {
        self.failed
    }

    /// What to say over the prompt once the screen is gone.
    pub fn said(&self) -> Option<String> {
        self.note.clone().or_else(|| self.done.clone())
    }

    fn go(&mut self, stage: Stage) {
        self.stage = stage;
        self.focus = 0;
        self.typed = 0;
    }

    fn list(&mut self) {
        self.go(Stage::List);
        self.focus = self.card;
    }

    pub fn key(&mut self, key: Key) -> Move {
        // Any key takes the note away.
        self.note = None;
        self.failed = false;
        let choices = self.page().choices();
        match key {
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => {
                self.focus = (self.focus.saturating_add(1)).min(choices.saturating_sub(1));
            }
            Key::Digit(number) => {
                let at = usize::from(number).checked_sub(1);
                if let Some(at) = at.filter(|at| *at < choices) {
                    return self.choose(at);
                }
            }
            Key::Enter if choices > 0 => return self.choose(self.focus),
            Key::Enter => {}
            Key::Esc => return self.back(),
            Key::SignOut if self.stage == Stage::List => {
                self.card = self.focus;
                self.ask_out();
            }
            Key::Yes if self.asks_yes_or_no() => return self.choose(1),
            Key::No if self.asks_yes_or_no() => return self.choose(0),
            Key::SignOut | Key::Yes | Key::No => {}
        }
        Move::Stay
    }

    fn asks_yes_or_no(&self) -> bool {
        matches!(self.stage, Stage::SignOut | Stage::Forbidden { .. })
    }

    fn back(&mut self) -> Move {
        match self.stage {
            Stage::List => return Move::Close,
            Stage::Browser { .. } | Stage::Paste { .. } | Stage::Wait(_) => {
                self.go(Stage::Ways);
                return Move::Do(Task::Cancel);
            }
            Stage::Notice { .. } | Stage::Place { .. } | Stage::Key { .. } => self.go(Stage::Ways),
            Stage::Ways | Stage::Works { .. } | Stage::Silent(_) | Stage::SignOut => self.list(),
            Stage::Forbidden { .. } => return self.choose(0),
        }
        Move::Stay
    }

    fn open_card(&mut self) {
        if self.here().is_some() {
            self.go(Stage::Ways);
        }
    }

    /// Sign-out of the card: asked, and on No.
    fn ask_out(&mut self) {
        let Some(card) = self.here() else {
            return;
        };
        match &card.held {
            Held::Environment(name) => {
                self.note = Some(format!(
                    "set by {name} in the environment; unset it there to sign out"
                ));
            }
            Held::Plan | Held::Key => self.go(Stage::SignOut),
            Held::Nothing => {}
        }
    }

    /// What Enter, a digit or a press does on choice `at`.
    pub fn choose(&mut self, at: usize) -> Move {
        if at >= self.page().choices() {
            return Move::Stay;
        }
        self.focus = at;
        match self.stage.clone() {
            Stage::List => {
                self.card = at;
                self.open_card();
            }
            Stage::Ways => return self.way(at),
            Stage::Notice { way } => return self.after_notice(way, at),
            Stage::Place { way } => {
                let place = (self.here().and_then(|card| card.ways.get(way)))
                    .and_then(|way| way.places.get(at));
                if let Some((base, _)) = place {
                    let base = base.clone();
                    self.key_row(way, base);
                }
            }
            Stage::Browser { link, url, opened } => match at {
                0 => return Move::Do(Task::Copy(url)),
                1 => return Move::Do(Task::Open(url)),
                _ => self.go(Stage::Paste { link, url, opened }),
            },
            Stage::Works { .. } if at == 1 => return Move::Do(Task::Models),
            Stage::Works { .. } | Stage::Silent(_) => self.list(),
            Stage::SignOut if at == 1 => {
                let provider = self.here().map(|card| card.id.clone()).unwrap_or_default();
                self.go(Stage::Wait("signing out…".to_owned()));
                return Move::Do(Task::SignOut(provider));
            }
            Stage::SignOut => self.list(),
            Stage::Forbidden { .. } => {
                if at == 1 {
                    self.go(Stage::Wait("storing…".to_owned()));
                } else {
                    self.go(Stage::Ways);
                    self.note = Some("nothing was stored".to_owned());
                }
                return Move::Do(Task::Keep(at == 1));
            }
            Stage::Key { .. } | Stage::Paste { .. } | Stage::Wait(_) => {}
        }
        Move::Stay
    }

    fn way(&mut self, at: usize) -> Move {
        let Some((card, way)) = (self.here()).and_then(|card| Some((card, card.ways.get(at)?)))
        else {
            return Move::Stay;
        };
        if way.notice.is_some() {
            self.go(Stage::Notice { way: at });
            return Move::Stay;
        }
        if way.kind == Kind::Browser {
            let provider = card.id.clone();
            self.go(Stage::Wait("starting the sign-in…".to_owned()));
            return Move::Do(Task::Browser(provider));
        }
        self.place_or_key(at);
        Move::Stay
    }

    fn place_or_key(&mut self, way: usize) {
        let places = (self.here().and_then(|card| card.ways.get(way))).map(|way| &way.places);
        match places {
            Some(places) if places.len() > 1 => self.go(Stage::Place { way }),
            Some(places) => {
                let base = places.first().map(|(base, _)| base.clone());
                self.key_row(way, base.unwrap_or_default());
            }
            None => {}
        }
    }

    fn key_row(&mut self, way: usize, base: String) {
        self.go(Stage::Key {
            way,
            base,
            refused: None,
        });
    }

    /// "Not now", the other way in its place, or this one anyway.
    fn after_notice(&mut self, way: usize, at: usize) -> Move {
        let instead = (self.here().and_then(|card| card.ways.get(way)))
            .and_then(|way| way.notice.as_ref())
            .and_then(|notice| notice.instead);
        match (at, instead) {
            (0, _) => self.go(Stage::Ways),
            (1, Some(other)) => self.place_or_key(other),
            _ => self.place_or_key(way),
        }
        Move::Stay
    }

    /// How many characters of the key are typed (never which).
    pub fn masked(&mut self, count: usize) {
        self.failed = false;
        self.typed = count;
    }

    /// Enter on the masked row: a key, or the address pasted back.
    pub fn entered(&mut self, text: Hidden) -> Move {
        if !matches!(self.stage, Stage::Key { .. } | Stage::Paste { .. }) {
            return Move::Stay;
        }
        if text.reveal().trim().is_empty() {
            self.note = Some("nothing was entered".to_owned());
            return Move::Stay;
        }
        if let Stage::Key { base, .. } = &self.stage {
            let base = base.clone();
            let provider = self.here().map(|card| card.id.clone()).unwrap_or_default();
            self.go(Stage::Wait(format!("checking with {}…", card::host(&base))));
            return Move::Do(Task::Key {
                provider,
                base,
                key: text,
            });
        }
        self.go(Stage::Wait("finishing the sign-in…".to_owned()));
        Move::Do(Task::Pasted(text))
    }

    /// The browser flow has an address to show.
    pub fn progress(&mut self, progress: &Progress) {
        let Progress::Url { link, url, opened } = progress;
        self.go(Stage::Browser {
            link: link.clone(),
            url: url.clone(),
            opened: *opened,
        });
    }

    /// The browser came back: its sign-in is being checked.
    pub fn checking(&mut self, base: &str) {
        self.go(Stage::Wait(format!("checking with {}…", card::host(base))));
    }

    /// What the check of a sign-in came to. A refused key leaves the masked
    /// row to try again; anything else is a short screen.
    pub fn checked(&mut self, checked: &Checked, base: &str) {
        let name = self
            .here()
            .map(|card| card.row.name.clone())
            .unwrap_or_default();
        match checked {
            Checked::Models(models) => {
                self.done = Some(format!("signed in to {name} · {} models", models.len()));
                self.go(Stage::Works {
                    models: models.clone(),
                });
            }
            Checked::Forbidden { code, said } => self.go(Stage::Forbidden {
                code: *code,
                said: said.clone(),
                base: base.to_owned(),
            }),
            Checked::Unsent(why) => self.refused(why.clone(), base),
            Checked::Refused(code) => {
                let host = card::host(base);
                self.refused(format!("{host} refused the key ({code})"), base);
            }
            Checked::Silent(why) => {
                self.done = Some(format!("signed in to {name} · stored, not checked"));
                self.go(Stage::Silent(why.clone()));
            }
        }
    }

    /// The masked row again, under why the last key was not taken.
    fn refused(&mut self, why: String, base: &str) {
        self.failed = true;
        let ways = self.here().map(|card| card.ways.as_slice());
        let way = ways.and_then(|ways| ways.iter().position(|way| way.kind == Kind::Key));
        self.go(Stage::Key {
            way: way.unwrap_or(0),
            base: base.to_owned(),
            refused: Some(why),
        });
    }

    /// A step ended without a sign-in: back to the ways, saying why.
    pub fn failed(&mut self, why: String) {
        self.go(Stage::Ways);
        self.note = Some(why);
        self.failed = true;
    }

    /// Back on the list, with a line on what happened.
    pub fn told(&mut self, said: String) {
        self.list();
        self.note = Some(said.clone());
        self.done = Some(said);
    }
}

#[cfg(test)]
mod tests;
