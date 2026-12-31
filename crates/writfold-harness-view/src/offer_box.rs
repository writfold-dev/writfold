//! The box of the first start in a project (#1062): the programs found, every
//! folder a yes would show, and three ways on. It starts on No, and Yes
//! waits until the last row was on the screen. Every name is in full.
mod home;
pub use home::HomeOffer;

use crate::cells::{Room, fit_line, wrap};
use crate::{
    decide::{self, Key, Painted},
    keyboard,
    line::{Fill, Line, Tone},
};

/// The rows of the screen the box and the status lines take besides the
/// window.
const AROUND: usize = 14;
/// The fewest rows shown at once.
const LEAST: usize = 3;
/// The cells of a row's name.
const NAME: usize = 12;

/// What the operator chose. `Later` adds nothing and keeps nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Choice {
    Yes,
    No,
    Later,
}

/// What the box says.
#[derive(Clone, Debug, Default)]
pub struct Offer {
    /// The programs of one folder, and that folder.
    pub programs: Vec<(String, String)>,
    /// What a yes shows: each folder once, and what of it.
    pub folders: Vec<Group>,
    /// The words of the answer that shows them, with their count.
    pub yes: String,
    /// How many folders are shown already.
    pub already: usize,
    /// What the registry brings, when it is among the folders.
    pub also: Option<String>,
    /// What may not be shown, a sentence each.
    pub left_out: Vec<String>,
    /// Single library files are among what a yes shows.
    pub libraries: bool,
    /// Where the reader is.
    pub reading: Reading,
}

/// One folder of what a yes shows.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Group {
    pub folder: String,
    /// The only things of it that are shown; none when all of it is.
    pub parts: Vec<Part>,
}

/// Some of a folder: what they are, and each by name.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Part {
    pub says: String,
    pub names: Vec<String>,
}

impl Part {
    /// The part's rows in `width` cells: what it is, then every name, with
    /// later rows indented.
    fn rows(&self, width: usize, measure: fn(char) -> usize) -> Vec<(String, String)> {
        let cells = |text: &str| text.chars().map(measure).sum::<usize>();
        let mut rows = vec![(format!("  {}", decide::escape(&self.says)), String::new())];
        for name in &self.names {
            let name = decide::escape(name);
            let fits = rows.last().is_some_and(|(head, names)| {
                let used = cells(head).saturating_add(cells(names));
                used.saturating_add(cells(&name)).saturating_add(2) <= width
            });
            if !fits {
                rows.push(("   ".to_owned(), String::new()));
            }
            if let Some((_, names)) = rows.last_mut() {
                names.push(' ');
                names.push(' ');
                names.push_str(&name);
            }
        }
        rows
    }
}

/// How far the rows were read, and the focused answer.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    focus: Option<usize>,
    scroll: usize,
    seen_end: bool,
    /// The rows shown and the rows there are, as last painted.
    window: usize,
    total: usize,
    /// Something was typed that is no answer: a prompt, maybe, so no letter
    /// or Enter answers until an arrow or a press says the box is meant.
    typing: bool,
}

impl Reading {
    /// Move the window by `rows`; the paint clamps it.
    fn moved(&mut self, down: bool, rows: usize) {
        let to = match down {
            true => self.scroll.saturating_add(rows),
            false => self.scroll.saturating_sub(rows),
        };
        self.scroll = to.min(self.total.saturating_sub(self.window));
    }
}

impl Offer {
    /// Whether the rows are longer than their window: the wheel is then
    /// this box's.
    pub fn long(&self) -> bool {
        self.reading.total > self.reading.window
    }

    /// The focused option: No until a key moves it.
    fn at(&self) -> usize {
        self.reading.focus.unwrap_or(1)
    }

    fn chosen(&self, at: usize) -> Option<Choice> {
        match at {
            0 if self.reading.seen_end => Some(Choice::Yes),
            1 => Some(Choice::No),
            _ => None,
        }
    }

    fn on(&mut self, at: usize) {
        if at < 2 {
            self.reading.focus = Some(at);
        }
    }

    /// Take one key. No letter or digit answers by itself.
    pub fn key(&mut self, key: &Key) -> Option<Choice> {
        match key {
            Key::Up | Key::Down | Key::Click(_) => self.reading.typing = false,
            Key::Yes | Key::No | Key::Char('y' | 'n') | Key::Digit(_) | Key::Enter
                if self.reading.typing =>
            {
                return None;
            }
            Key::Char('y' | 'n') => {}
            // Space pages; in the middle of typed words it is one of them.
            Key::Char(' ') if !self.reading.typing => {}
            Key::Char(_) | Key::Backspace => {
                self.reading.typing = true;
                self.reading.focus = Some(1);
            }
            // These neither start nor end typed words.
            Key::Yes
            | Key::No
            | Key::Digit(_)
            | Key::Enter
            | Key::Left
            | Key::Right
            | Key::Next
            | Key::Prev
            | Key::Esc
            | Key::Other
            | Key::PageDown
            | Key::PageUp
            | Key::Wheel(_)
            | Key::Shorter
            | Key::Longer => {}
        }
        match key {
            Key::Enter => return self.chosen(self.at()),
            Key::Esc => return Some(Choice::Later),
            // The terminal sends letters; what they mean is the box's to say.
            Key::Yes | Key::Char('y') => self.on(0),
            Key::No | Key::Char('n') => self.on(1),
            Key::Digit(n) => self.on(usize::from(*n).wrapping_sub(1)),
            Key::Up => self.on(0),
            Key::Down => self.on(1),
            Key::PageDown => self.reading.moved(true, self.reading.window),
            Key::PageUp => self.reading.moved(false, self.reading.window),
            Key::Wheel(down) => self.reading.moved(*down, 1),
            Key::Char(' ') => self.reading.moved(true, self.reading.window),
            Key::Click(at) if *at == self.at() => return self.chosen(*at),
            Key::Click(at) => self.on(*at),
            Key::Left
            | Key::Right
            | Key::Next
            | Key::Prev
            | Key::Other
            | Key::Char(_)
            | Key::Backspace
            | Key::Shorter
            | Key::Longer => {}
        }
        None
    }

    /// The rows between the question and the answers.
    fn rows(&self, width: usize, room: Room) -> Vec<Line> {
        let mut rows = Rows {
            named: width.saturating_sub(NAME).max(1),
            measure: room.measure,
            all: Vec::new(),
        };
        for (at, (names, folder)) in self.programs.iter().enumerate() {
            let head = if at == 0 { "PROGRAMS" } else { "" };
            rows.put(head, &format!("{names}   {folder}"), true);
        }
        for (at, group) in self.folders.iter().enumerate() {
            rows.put(if at == 0 { "FOLDERS" } else { "" }, &group.folder, true);
            for part in &group.parts {
                rows.part(part);
            }
        }
        match self.already {
            0 => {}
            1 => rows.put("ALREADY", "1 folder is shown already", false),
            n => rows.put("ALREADY", &format!("{n} folders are shown already"), false),
        }
        if let Some(also) = &self.also {
            rows.put("ALSO", also, false);
        }
        for (at, says) in self.left_out.iter().enumerate() {
            rows.put(if at == 0 { "LEFT OUT" } else { "" }, says, false);
        }
        rows.put(
            "TO UNDO",
            "delete the path's line in ~/.config/writfold/added-tool-roots",
            false,
        );
        rows.all
    }

    /// The box in `room` on a screen `height` rows high. `holds`: it has the
    /// keyboard.
    pub fn paint(&mut self, room: Room, height: usize, holds: bool) -> Painted {
        let mut out = Painted::default();
        let width = room.width.saturating_sub(3).max(1);
        push(
            &mut out,
            room,
            Line::parts(&[
                (Tone::Faint, "┌─ "),
                (Tone::TabOpen, " FIRST START "),
                (Tone::Dim, "  in this project"),
            ]),
        );
        let asked = [
            (
                Tone::Strong,
                match self.libraries {
                    true => "Let commands in this project read these folders and library files?",
                    false => "Let commands in this project read these folders?",
                },
            ),
            (
                Tone::Dim,
                "They can run and read what is there, and change nothing. The rest of your home folder stays hidden.",
            ),
        ];
        for (tone, text) in asked {
            for row in wrap(text, width, room.measure) {
                push(&mut out, room, gutter(&[(tone, &row)]));
            }
        }
        push(&mut out, room, Line::new(Tone::Faint, "│"));
        let rows = self.rows(width, room);
        let window = height.saturating_sub(AROUND).max(LEAST);
        self.reading.scroll = self.reading.scroll.min(rows.len().saturating_sub(window));
        let end = self.reading.scroll.saturating_add(window).min(rows.len());
        self.reading.seen_end |= end == rows.len();
        let total = rows.len();
        (self.reading.window, self.reading.total) = (window, total);
        for row in rows.into_iter().take(end).skip(self.reading.scroll) {
            push(&mut out, room, row);
        }
        if total > window {
            let from = self.reading.scroll.saturating_add(1);
            let rest = match self.reading.seen_end {
                true => "",
                false => ": PgDn shows the rest before you can say yes",
            };
            let more = format!("rows {from}-{end} of {total}{rest}");
            for row in wrap(&more, width, room.measure) {
                push(&mut out, room, gutter(&[(Tone::Dim, &row)]));
            }
        }
        self.paint_choices_and_footer(&mut out, room, holds);
        out
    }

    fn paint_choices_and_footer(&self, out: &mut Painted, room: Room, holds: bool) {
        push(
            out,
            room,
            Line::new(
                Tone::Faint,
                format!("├{}", "─".repeat(room.width.saturating_sub(1))),
            ),
        );
        for (at, label) in [self.yes.as_str(), "No, show nothing"]
            .into_iter()
            .enumerate()
        {
            let focused = at == self.at();
            let mark = if focused { "▸ " } else { "  " };
            let number = format!("[{}] ", at.saturating_add(1));
            let line = gutter(&[
                (Tone::Accent, mark),
                (Tone::Dim, &number),
                (Tone::Strong, label),
            ]);
            let line = if focused {
                line.filled(Fill::Focus)
            } else {
                line
            };
            out.hits.push((out.lines.len(), at));
            push(out, room, line);
        }
        if !holds {
            push(out, room, keyboard::row(room));
            return;
        }
        let foot = if self.reading.typing {
            Line::parts(&[
                (Tone::Faint, "└─ "),
                (
                    Tone::Dim,
                    "typing does not answer: ↑ or ↓ first · ESC asks again next time",
                ),
            ])
        } else {
            Line::parts(&[
                (Tone::Faint, "└─ "),
                (Tone::Plain, "ESC"),
                (Tone::Dim, " asks again next time   "),
                (Tone::Plain, "ENTER"),
                (Tone::Dim, " answers   "),
                (Tone::Plain, "↑↓"),
                (Tone::Dim, " move"),
            ])
        };
        push(out, room, foot);
    }
}

/// The rows of the box as they are written: a name, then what it says.
struct Rows {
    /// The cells left beside the name.
    named: usize,
    measure: fn(char) -> usize,
    all: Vec<Line>,
}

impl Rows {
    fn put(&mut self, name: &str, value: &str, path: bool) {
        let parts: Vec<(bool, String)> = if path {
            (decide::command_lines(value, self.named, self.measure).into_iter())
                .map(|row| (row.wrapped, row.text))
                .collect()
        } else {
            let wrapped = wrap(&decide::escape(value), self.named, self.measure);
            wrapped.into_iter().map(|row| (false, row)).collect()
        };
        for (index, (wrapped, text)) in parts.into_iter().enumerate() {
            let name = match (index, wrapped) {
                (0, _) => format!("{name:<NAME$}"),
                (_, true) => format!("{:>NAME$}", "┆ "),
                (_, false) => " ".repeat(NAME),
            };
            let row = gutter(&[(Tone::Dim, &name), (Tone::Plain, &text)]);
            self.all.push(row);
        }
    }

    /// One part of a folder, its names fainter than what says which they are.
    fn part(&mut self, part: &Part) {
        let indent = " ".repeat(NAME);
        for (says, names) in part.rows(self.named, self.measure) {
            let mut row = gutter(&[(Tone::Dim, &indent), (Tone::Plain, &says)]);
            row.push(Tone::Faint, &names);
            self.all.push(row);
        }
    }
}

fn gutter(parts: &[(Tone, &str)]) -> Line {
    let mut line = Line::new(Tone::Faint, "│  ");
    for (tone, text) in parts {
        line.push(*tone, text);
    }
    line
}

fn push(out: &mut Painted, room: Room, line: Line) {
    out.lines.push(fit_line(line, room));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_after_letters_that_are_no_keys_answers_nothing() {
        let mut offer = Offer::default();
        offer.key(&Key::Char('w'));
        assert_eq!(offer.key(&Key::Enter), None);
        assert_eq!(offer.key(&Key::Down), None);
        assert_eq!(offer.key(&Key::Enter), Some(Choice::No));
        offer.key(&Key::Char('w'));
        assert_eq!(offer.key(&Key::Esc), Some(Choice::Later));
    }

    #[test]
    fn a_box_that_waits_says_how_to_answer_in_its_last_row() {
        let room = Room {
            draw: crate::cells::Draw::Full,
            width: 60,
            measure: |_| 1,
        };
        let rows = |holds| Offer::default().paint(room, 40, holds).lines;
        let last = |holds| rows(holds).last().map(|line| line.text.clone());
        assert_eq!(last(false), Some(keyboard::row(room).text));
        assert_ne!(last(true), last(false));
    }
}
