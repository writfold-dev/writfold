//! A list of checkboxes for a script that then acts (#1155): the installer's
//! optional things. A pure reducer and its rows. It decides nothing: the
//! caller offered the rows, and gets back the ones that were ticked.
//!
//! Every row starts unticked. Enter answers with what is ticked, Esc with
//! nothing. The look is the decision box's.
use crate::{
    decide::Page,
    layout::{self, Room},
    line::{Fill, Line, Tone},
};

/// The most rows a list has: each has a digit.
pub const MOST_ROWS: usize = 9;
/// The most lines a row says under the list.
pub const MOST_DOES: usize = 3;

/// One thing that can be ticked.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Row {
    pub id: String,
    pub label: String,
    pub says: String,
    /// (label, text) of what ticking it would run, write or fetch. Text that
    /// begins `$ ` is a command.
    pub does: Vec<(String, String)>,
}

/// What the caller offers.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct List {
    pub title: String,
    pub lead: String,
    pub note: Option<String>,
    pub rows: Vec<Row>,
}

/// A key the list takes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    /// Space: tick or untick the focused row.
    Toggle,
    /// A digit: tick or untick that row.
    Digit(u8),
    Enter,
    Esc,
}

/// The list's state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Chooser {
    pub list: List,
    focus: usize,
    ticked: Vec<bool>,
    /// No colour: the title's tab is bracketed.
    pub bare: bool,
}

/// Where a row's words go.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Words {
    Beside,
    Column,
    Under,
}

/// The cells before a row's label: `│  ❯ 1  [ ] `.
const BEFORE_LABEL: usize = 12;
/// The least cells for words in a column of their own.
const COLUMN: usize = 44;
/// The cells of a `--does` label, with the space after it.
const DOES: usize = 8;

impl Chooser {
    pub fn new(list: List) -> Self {
        let ticked = vec![false; list.rows.len()];
        Chooser {
            list,
            focus: 0,
            ticked,
            bare: false,
        }
    }

    /// Take a key. `Some` is the answer: the ids ticked, in row order.
    pub fn press(&mut self, key: Key) -> Option<Vec<String>> {
        match key {
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => {
                let last = self.list.rows.len().saturating_sub(1);
                self.focus = self.focus.saturating_add(1).min(last);
            }
            Key::Toggle => self.toggle(self.focus),
            Key::Digit(digit) => {
                if let Some(at) = usize::from(digit).checked_sub(1)
                    && at < self.list.rows.len()
                {
                    self.focus = at;
                    self.toggle(at);
                }
            }
            Key::Enter => {
                let rows = self.list.rows.iter().zip(&self.ticked);
                return Some(
                    rows.filter(|(_, on)| **on)
                        .map(|(row, _)| row.id.clone())
                        .collect(),
                );
            }
            Key::Esc => return Some(Vec::new()),
        }
        None
    }

    fn toggle(&mut self, at: usize) {
        if let Some(on) = self.ticked.get_mut(at) {
            *on = !*on;
        }
    }

    fn count(&self) -> usize {
        self.ticked.iter().filter(|on| **on).count()
    }

    /// The list's rows. With more than `most` of them the blank ones go.
    pub fn paint(&self, room: Room, most: Option<usize>) -> Vec<Line> {
        let mut page = Page::new(room);
        page.push(self.head(room));
        page.gap();
        for row in layout::wrap(&self.list.lead, page.width(0), room.measure) {
            page.row(&[(Tone::Strong, &row)]);
        }
        if let Some(note) = &self.list.note {
            for row in layout::wrap(note, page.width(0), room.measure) {
                page.row(&[(Tone::Dim, &row)]);
            }
        }
        page.gap();
        self.choices(&mut page);
        page.gap();
        self.does(&mut page);
        page.push(self.foot(room));
        page.finish(most).lines
    }

    fn head(&self, room: Room) -> Line {
        let (left, right) = match self.bare {
            true => ("[ ", " ]"),
            false => ("  ", "  "),
        };
        let tab = format!("{left}? {}{right}", self.list.title);
        let count = match self.count() {
            0 => "nothing ticked".to_owned(),
            n => format!("{n} ticked"),
        };
        let mut line = Line::new(Tone::Faint, "╭─ ");
        line.push(Tone::TabOpen, &tab);
        let used: usize = line
            .text
            .chars()
            .chain(count.chars())
            .map(room.measure)
            .sum();
        let pad = " ".repeat(room.width.saturating_sub(used).max(1));
        line.push(Tone::Plain, &pad);
        line.push(Tone::Dim, &count);
        line
    }

    fn choices(&self, page: &mut Page) {
        let cells = |text: &str| page.cells(text);
        let labels = self.list.rows.iter().map(|row| cells(&row.label));
        let label = labels.max().unwrap_or(0);
        let column = BEFORE_LABEL.saturating_add(label).saturating_add(2);
        let fits = |row: &Row| column.saturating_add(cells(&row.says)) <= page.room.width;
        let words = if self.list.rows.iter().all(fits) {
            Words::Beside
        } else if page.room.width.saturating_sub(column) >= COLUMN {
            Words::Column
        } else {
            Words::Under
        };
        for (at, row) in self.list.rows.iter().enumerate() {
            let pad = " ".repeat(
                label
                    .saturating_sub(page.cells(&row.label))
                    .saturating_add(2),
            );
            self.choice(page, at, row, (words, &pad, column));
        }
    }

    fn choice(
        &self,
        page: &mut Page,
        at: usize,
        row: &Row,
        (words, pad, column): (Words, &str, usize),
    ) {
        let focused = at == self.focus;
        let digit = format!("{}  ", at.saturating_add(1));
        let on = self.ticked.get(at).copied().unwrap_or(false);
        let tick = if on { "[x] " } else { "[ ] " };
        let tick_tone = if on { Tone::Accent } else { Tone::Dim };
        let said = if focused { Tone::Plain } else { Tone::Dim };
        let mut head: Vec<(Tone, &str)> = vec![
            (Tone::Dim, &digit),
            (tick_tone, tick),
            (Tone::Strong, &row.label),
        ];
        if words == Words::Under {
            page.choice(at, focused, &head);
            // The gutter is three cells of what is before the label.
            let under = " ".repeat(BEFORE_LABEL.saturating_sub(3));
            for piece in layout::wrap(&row.says, page.width(under.len()), page.room.measure) {
                page.row(&[(said, &under), (said, &piece)]);
            }
            return;
        }
        let width = page.room.width.saturating_sub(column).max(1);
        let mut pieces = layout::wrap(&row.says, width, page.room.measure).into_iter();
        let first = pieces.next().unwrap_or_default();
        head.push((Tone::Plain, pad));
        head.push((said, &first));
        page.choice(at, focused, &head);
        let under = " ".repeat(column.saturating_sub(3));
        for piece in pieces {
            page.row(&[(said, &under), (said, &piece)]);
        }
    }

    /// What the focused row would do, in a height that does not change as
    /// the focus moves.
    fn does(&self, page: &mut Page) {
        let height = (self.list.rows.iter())
            .map(|row| does_rows(row, page).len())
            .max()
            .unwrap_or(0);
        if height == 0 {
            return;
        }
        let rows = self.list.rows.get(self.focus);
        let mut rows = rows.map(|row| does_rows(row, page)).unwrap_or_default();
        rows.resize(height.max(MOST_DOES), Line::new(Tone::Faint, "│"));
        for line in rows {
            page.push(line);
        }
        page.gap();
    }

    /// The last row: the keys that act now, as many whole ones as fit.
    fn foot(&self, room: Room) -> Line {
        let digits = match self.list.rows.len() {
            1 => "space or 1 tick".to_owned(),
            n => format!("space or 1–{n} tick"),
        };
        let enter = match self.count() {
            0 => "enter adds nothing".to_owned(),
            n => format!("enter adds {n} ticked"),
        };
        let hints = ["↑↓ move", &digits, &enter, "esc adds nothing"];
        let mut line = Line::new(Tone::Faint, "╰─ ");
        let mut used: usize = line.text.chars().map(room.measure).sum();
        for (index, hint) in hints.into_iter().enumerate() {
            let gap = if index > 0 { 3 } else { 0 };
            let cells: usize = hint.chars().map(room.measure).sum();
            used = used.saturating_add(cells).saturating_add(gap);
            if used > room.width {
                break;
            }
            if index > 0 {
                line.push(Tone::Dim, " · ");
            }
            line.push(Tone::Dim, hint);
        }
        line
    }
}

/// The rows of a row's `--does` lines. A command is never cut: it goes on
/// behind a faint mark.
fn does_rows(row: &Row, page: &Page) -> Vec<Line> {
    let mut rows = Vec::new();
    for (label, text) in row.does.iter().take(MOST_DOES) {
        let pad = DOES.saturating_sub(page.cells(label));
        let label = format!("{label}{}", " ".repeat(pad));
        let command = text.strip_prefix("$ ");
        let (body, width) = match command {
            Some(command) => (command, page.width(DOES.saturating_add(2))),
            None => (text.as_str(), page.width(DOES)),
        };
        let tone = if command.is_some() {
            Tone::Strong
        } else {
            Tone::Plain
        };
        for (at, piece) in layout::wrap(body, width, page.room.measure)
            .iter()
            .enumerate()
        {
            let mut line = Line::new(Tone::Faint, "│  ");
            match at {
                0 => line.push(Tone::Dim, &label),
                _ => line.push(Tone::Dim, &" ".repeat(DOES)),
            }
            match (command, at) {
                (Some(_), 0) => line.push(Tone::Dim, "$ "),
                (Some(_), _) => line.push(Tone::Faint, "┆ "),
                (None, _) => {}
            }
            line.push(tone, piece);
            rows.push(line.filled(Fill::None));
        }
    }
    rows
}

#[cfg(test)]
mod tests;
