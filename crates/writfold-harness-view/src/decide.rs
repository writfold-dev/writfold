//! The decision box (#551): a permission request the operator answers, in
//! the live region in place of the prompt band.
//!
//! A pure reducer, `(Box, Key, request) -> (Box, Option<Reply>)`. Moving,
//! scrolling and typing return no reply, by type, and the engine has no
//! event for them, so the box changes what the operator sees and nothing
//! any agent sees. The reply names the request the box was opened on, so a
//! request raised in the same pass as a key never takes that key's answer.
//!
//! A box takes keys only from [`ARM_MS`] after its first frame: earlier
//! keys were headed for the prompt's text and stay there. The time is a
//! tick the loop gives, so a recorded session replays. The first row
//! focused is **No**. A command is never cut: a long one scrolls in the
//! box, and the approving choices act once its last row has been shown.
use crate::{
    layout::{self, Room},
    line::{Fill, Line, Tone},
    scene::AskRow,
};
use writfold_harness::{event::Answer, id::RequestId, question::Choice};

mod facts;
mod query;
mod text;
mod whole;
pub use facts::rows as fact_rows;
pub use text::{command_rows, escape, total_rows};
pub use whole::whole;

/// How long after its first frame a box starts taking keys.
pub const ARM_MS: u64 = 300;
/// How many rows of the command show at once.
pub const WINDOW: usize = 6;
/// How many leading words a session answer covers to begin with.
pub const FIRST_WORDS: usize = 2;

/// A key the box takes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    /// A digit: pick that row and confirm it; the row that takes words only
    /// gets the focus, and waits for them (#905).
    Digit(u8),
    Enter,
    /// The safe answer: no.
    Esc,
    /// `y`: yes, once.
    Yes,
    /// `n`: no.
    No,
    /// To the typed row.
    Tab,
    /// A letter typed on the last row.
    Char(char),
    Backspace,
    /// `[`: a session answer covers one word fewer.
    Shorter,
    /// `]`: one word more.
    Longer,
    /// A press on a choice row: focus it, or confirm it if focused.
    Click(usize),
}

/// What the operator answered, naming the request it was pressed on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reply {
    pub request: RequestId,
    pub answer: Answer,
    /// How many leading words a session answer covers.
    pub words: usize,
    /// What was typed with a refusal.
    pub said: Option<String>,
    /// For a question (#549): what was chosen. `answer` and `words` are
    /// then not used.
    pub choice: Option<Choice>,
    /// The digest of the call the box showed.
    pub digest: String,
}

/// One choice of a permission box.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Row {
    /// An option of a question, counted from 0.
    Option(usize),
    Once,
    Session,
    No,
    Say,
}

/// What a box's keys do, for the hint line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Deciding {
    /// How many rows a digit can pick.
    pub rows: usize,
    pub question: bool,
    /// The focused row's words can be changed with `[` and `]`.
    pub words: bool,
    /// Letters and digits are text.
    pub typing: bool,
}

impl Deciding {
    /// Every key a box can have, for `/help`.
    pub const ALL: Self = Self {
        rows: 9,
        question: false,
        words: true,
        typing: false,
    };
}

/// The box's state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Box {
    pub request: RequestId,
    pub focus: usize,
    pub words: usize,
    pub typed: String,
    /// The options toggled in a question that takes several, from 0.
    pub picked: Vec<usize>,
    pub scroll: usize,
    shown_at: Option<u64>,
    now: u64,
    /// The command's last row has been on screen.
    seen_end: bool,
    total: usize,
}

impl Box {
    /// A box for this request, not yet seen: it takes no key.
    pub fn new(request: RequestId, ask: &AskRow) -> Self {
        let rows = Self::rows_of(ask);
        // A question starts on its first row, a permission on No.
        let no = rows.iter().position(|row| *row == Row::No).unwrap_or(0);
        Box {
            request,
            focus: no,
            words: FIRST_WORDS,
            typed: String::new(),
            picked: Vec::new(),
            scroll: 0,
            shown_at: None,
            now: 0,
            seen_end: ask.question.is_some(),
            total: 0,
        }
    }

    /// Which row of [`Box::lines`] the first choice is on.
    pub fn first_choice(total: usize, facts: usize, question: bool) -> usize {
        if question {
            // The head and the question's rows.
            return total.saturating_add(1);
        }
        // The head, the question, the command rows and the note of rows.
        2_usize
            .saturating_add(total.min(WINDOW))
            .saturating_add(usize::from(total > WINDOW))
            .saturating_add(facts)
    }

    /// The choices, in order: a session answer is offered only for a
    /// command that is one plain argv of at least two words.
    pub fn rows_of(ask: &AskRow) -> Vec<Row> {
        if let Some(question) = &ask.question {
            return query::rows(question);
        }
        let session = ask
            .argv
            .as_ref()
            .is_some_and(|argv| argv.len() >= FIRST_WORDS);
        let mut rows = vec![Row::Once];
        if session {
            rows.push(Row::Session);
        }
        rows.extend([Row::No, Row::Say]);
        rows
    }

    /// A tick: the time now, and the first frame's time once one is drawn.
    pub fn tick(&mut self, now_ms: u64, drawn: bool) {
        self.now = now_ms;
        if drawn && self.shown_at.is_none() {
            self.shown_at = Some(now_ms);
        }
    }

    /// Whether the box takes keys yet.
    pub fn armed(&self) -> bool {
        self.shown_at
            .is_some_and(|at| self.now >= at.saturating_add(ARM_MS))
    }

    /// Whether the focus is on the typed row, where letters are text.
    pub fn typing(&self, ask: &AskRow) -> bool {
        Self::rows_of(ask).get(self.focus) == Some(&Row::Say)
    }

    /// What the keys do here, for the hints.
    pub fn held(&self, ask: &AskRow) -> Deciding {
        let rows = Self::rows_of(ask);
        Deciding {
            rows: rows.len(),
            question: ask.question.is_some(),
            words: rows.get(self.focus) == Some(&Row::Session),
            typing: self.typing(ask),
        }
    }

    /// Tell the box how many rows the command takes at this width.
    pub fn laid(&mut self, total: usize) {
        self.total = total;
        self.scroll = self.scroll.min(total.saturating_sub(WINDOW));
        if self.scroll.saturating_add(WINDOW) >= total {
            self.seen_end = true;
        }
    }

    /// Whether the approving choices act: the whole command was shown.
    pub fn may_approve(&self) -> bool {
        self.seen_end
    }

    fn reply(&self, ask: &AskRow, answer: Answer, said: Option<String>) -> Reply {
        let all = ask.argv.as_ref().map_or(0, Vec::len);
        Reply {
            request: self.request,
            answer,
            words: self.words.clamp(FIRST_WORDS, all.max(FIRST_WORDS)),
            said,
            choice: None,
            digest: ask.detail.digest.clone(),
        }
    }

    fn choose(&mut self, row: Row, ask: &AskRow) -> Option<Reply> {
        match row {
            // A question's rows are its own reducer's (`query`).
            Row::Option(_) => None,
            Row::Once | Row::Session if !self.seen_end => None,
            Row::Once => Some(self.reply(ask, Answer::Once, None)),
            Row::Session => Some(self.reply(ask, Answer::Session, None)),
            Row::No => Some(self.reply(ask, Answer::Refuse, None)),
            Row::Say => {
                let said = self.typed.trim().to_owned();
                Some(self.reply(ask, Answer::Refuse, (!said.is_empty()).then_some(said)))
            }
        }
    }

    /// Take one key against the request shown. Nothing happens unless the
    /// box is armed and `ask` is the request it was opened on.
    pub fn key(&mut self, key: Key, ask: &AskRow) -> Option<Reply> {
        if !self.armed() || ask.request != self.request {
            return None;
        }
        if let Some(question) = &ask.question {
            return self.ask_key(key, question);
        }
        let rows = Self::rows_of(ask);
        let last = rows.len().saturating_sub(1);
        let typing = rows.get(self.focus) == Some(&Row::Say);
        let reading = !self.seen_end;
        match key {
            Key::Esc | Key::No => return self.choose(Row::No, ask),
            Key::Up | Key::Down if reading => {
                let by = if key == Key::Up { -1 } else { 1 };
                self.scroll = self
                    .scroll
                    .saturating_add_signed(by)
                    .min(self.total.saturating_sub(WINDOW));
                self.laid(self.total);
            }
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => self.focus = self.focus.saturating_add(1).min(last),
            Key::Tab => self.focus = last,
            Key::Yes if !typing => return self.choose(Row::Once, ask),
            Key::Char('y') if !typing => return self.choose(Row::Once, ask),
            Key::Char('n') if !typing => return self.choose(Row::No, ask),
            Key::Char('j') if !typing => return self.key(Key::Down, ask),
            Key::Char('k') if !typing => return self.key(Key::Up, ask),
            Key::Char(letter) if typing => self.typed.push(letter),
            Key::Backspace if typing => {
                self.typed.pop();
            }
            Key::Digit(n) if !typing => {
                let at = usize::from(n).checked_sub(1)?;
                let row = *rows.get(at)?;
                self.focus = at;
                return (row != Row::Say).then(|| self.choose(row, ask)).flatten();
            }
            Key::Enter => return self.choose(*rows.get(self.focus)?, ask),
            Key::Click(at) => {
                let row = *rows.get(at)?;
                if self.focus == at {
                    return self.choose(row, ask);
                }
                self.focus = at;
            }
            Key::Shorter | Key::Longer if rows.contains(&Row::Session) => {
                let all = ask.argv.as_ref().map_or(FIRST_WORDS, Vec::len);
                self.words = if key == Key::Shorter {
                    self.words.saturating_sub(1)
                } else {
                    self.words.saturating_add(1)
                }
                .clamp(FIRST_WORDS, all);
            }
            Key::Yes
            | Key::Char(_)
            | Key::Backspace
            | Key::Digit(_)
            | Key::Shorter
            | Key::Longer => {}
        }
        None
    }

    /// The choice rows: the focused one filled, the approving ones dim
    /// until the command's last row has been shown.
    fn choices(&self, ask: &AskRow, room: Room) -> Vec<Line> {
        let fit = |line| layout::fit_line(line, room);
        let mut out = Vec::new();
        let all = ask.argv.as_ref().map_or(0, Vec::len);
        for (index, row) in Self::rows_of(ask).into_iter().enumerate() {
            let allowed = self.seen_end || !matches!(row, Row::Once | Row::Session);
            let words = ask
                .argv
                .as_ref()
                .map(|argv| {
                    argv.iter()
                        .take(self.words.clamp(FIRST_WORDS, all.max(FIRST_WORDS)))
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let text = match row {
                Row::Option(_) => String::new(),
                Row::Once => "Yes, this call, once".to_owned(),
                Row::Session => format!("Yes, for this session: starts with `{words}`"),
                Row::No => "No".to_owned(),
                Row::Say => {
                    if self.focus == index || !self.typed.is_empty() {
                        format!("No, and say what to do instead: {}_", self.typed)
                    } else {
                        "No, and say what to do instead".to_owned()
                    }
                }
            };
            let lane = if self.focus == index { "❯ " } else { "  " };
            let mut line = Line::new(Tone::Faint, "│ ");
            line.push(Tone::Accent, lane);
            line.push(
                if allowed { Tone::Plain } else { Tone::Dim },
                &format!("{}. {text}", index.saturating_add(1)),
            );
            let line = if self.focus == index {
                line.filled(Fill::Focus)
            } else {
                line
            };
            out.push(fit(line));
        }
        out
    }

    /// What the box asks: the sandbox's question, or an owed step's.
    fn question_of_kind(ask: &AskRow) -> String {
        match ask.detail.owed {
            Some(_) => format!(
                "{}: this step is owed and was refused twice. Let it pass once?",
                ask.tool
            ),
            None => {
                let what = match ask.detail.rung.as_str() {
                    "the network" => "this needs the network",
                    "folders" => "this reaches folders beyond the work tree",
                    rung if rung.starts_with("publishing") => "this publishes",
                    "no sandbox" => "this runs outside the sandbox",
                    "a web page" => "this reads a web page",
                    "delivery" => "this checks a candidate for delivery",
                    _ => "this changes the work tree",
                };
                format!("{}: {what}. Allow it?", ask.tool)
            }
        }
    }

    fn question_of(&self, ask: &AskRow) -> Option<writfold_harness::question::Question> {
        ask.question.clone()
    }

    /// The box's rows: its head, the command, the choices.
    pub fn lines(&self, ask: &AskRow, who: &str, place: (usize, usize), room: Room) -> Vec<Line> {
        if let Some(question) = &self.question_of(ask) {
            return self.ask_lines(ask, question, who, place, room);
        }
        let fit = |line| layout::fit_line(line, room);
        let mut head = Line::new(Tone::Faint, "╭─ ");
        head.push(Tone::Amber, who);
        head.push(Tone::Plain, " asks");
        head.push(Tone::Dim, &format!(" · {} of {}", place.0, place.1));
        let mut out = vec![fit(head)];
        let ruled = |tone, text: &str| {
            let mut line = Line::new(Tone::Faint, "│ ");
            line.push(tone, text);
            fit(line)
        };
        out.push(ruled(Tone::Plain, &Self::question_of_kind(ask)));
        let width = layout::text_width(room).saturating_sub(4).max(1);
        let rows = text::asked_rows(ask, width, room.measure);
        let command = ask.detail.change.is_empty();
        let shown = rows.iter().skip(self.scroll).take(WINDOW);
        for (index, (fill, text)) in shown.enumerate() {
            let lead = if command && index == 0 && self.scroll == 0 {
                "$ "
            } else {
                "  "
            };
            let line = ruled(Tone::Strong, &format!("{lead}{text}"));
            out.push(if *fill == Fill::None {
                line
            } else {
                line.filled(*fill)
            });
        }
        if rows.len() > WINDOW {
            let end = self.scroll.saturating_add(WINDOW).min(rows.len());
            let more = if self.seen_end {
                format!(
                    "  rows {}-{} of {}",
                    self.scroll.saturating_add(1),
                    end,
                    rows.len()
                )
            } else {
                format!(
                    "  rows {}-{} of {}: ↓ shows the rest before you can allow it",
                    self.scroll.saturating_add(1),
                    end,
                    rows.len()
                )
            };
            out.push(ruled(Tone::Dim, &more));
        }
        out.extend(facts::lines(ask, room));
        out.extend(self.choices(ask, room));
        out.push(fit(Line::new(Tone::Faint, "╰─")));
        out
    }
}

#[cfg(test)]
mod tests;
