//! The box that shows a report draft before it is posted (#890): the title
//! and the body exactly as they would be posted, what happens, and four
//! answers. It starts on keeping the draft, and posting waits until the last
//! row of the body was on the screen.
use crate::cells::{Room, fit_line, wrap};
use crate::{
    decide::{self, Key, Painted},
    keyboard,
    line::{Fill, Line, Tone},
};

/// The rows of the screen the box and the status lines take besides the
/// body's window.
const AROUND: usize = 16;
/// The fewest body rows shown at once.
const LEAST: usize = 3;
/// The cells of a row's name.
const NAME: usize = 12;

/// What the operator chose.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Choice {
    Post,
    Keep,
    Drop,
    Edit,
}

/// A draft under review.
#[derive(Clone, Debug, Default)]
pub struct Review {
    pub id: String,
    /// What an answer to post names.
    pub digest: String,
    /// The first row: what is asked.
    pub question: String,
    pub title: String,
    pub body: String,
    /// The host's rows under the body: a name and what it says.
    pub notes: Vec<(String, String)>,
    /// What option 1 reads; none where the draft cannot be posted.
    pub post: Option<String>,
    /// Where the reader is.
    pub reading: Reading,
}

/// How far the body was read, and the focused answer.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    focus: Option<usize>,
    scroll: usize,
    seen_end: bool,
    /// Words were typed or pasted since a key that chooses: Enter waits.
    typing: bool,
    /// The rows shown and the rows there are, as last painted.
    window: usize,
    total: usize,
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

impl Review {
    /// Whether the rows are longer than their window: the wheel is then
    /// this box's.
    pub fn long(&self) -> bool {
        self.reading.total > self.reading.window
    }

    fn options(&self) -> Vec<(Choice, &str)> {
        let post = self.post.as_deref().map(|label| (Choice::Post, label));
        let rest = [
            (Choice::Keep, "No, keep the draft"),
            (Choice::Drop, "No, and drop the draft"),
            (Choice::Edit, "No, and edit it first"),
        ];
        post.into_iter().chain(rest).collect()
    }

    /// The focused option: keeping the draft until a key moves it.
    fn at(&self) -> usize {
        let keep = usize::from(self.post.is_some());
        self.reading.focus.unwrap_or(keep)
    }

    fn chosen(&self, at: usize) -> Option<Choice> {
        let (choice, _) = *self.options().get(at)?;
        (choice != Choice::Post || self.reading.seen_end).then_some(choice)
    }

    fn on(&mut self, at: usize) {
        if at < self.options().len() {
            self.reading.focus = Some(at);
        }
    }

    /// Take one key. `y` and `1` move to posting and never post by
    /// themselves: what is public takes Enter.
    pub fn key(&mut self, key: &Key) -> Option<Choice> {
        match key {
            Key::Up | Key::Down | Key::Digit(_) | Key::Yes | Key::Click(_) => {
                self.reading.typing = false;
            }
            Key::Char(letter) if !matches!(letter, ' ' | 'y' | 'n') => self.reading.typing = true,
            Key::Backspace => self.reading.typing = true,
            // These neither choose nor are words for the prompt.
            Key::Char(_)
            | Key::Enter
            | Key::Esc
            | Key::No
            | Key::Other
            | Key::Left
            | Key::Right
            | Key::Next
            | Key::Prev
            | Key::PageDown
            | Key::PageUp
            | Key::Wheel(_)
            | Key::Shorter
            | Key::Longer => {}
        }
        match key {
            Key::Enter if self.reading.typing => {}
            Key::Enter => return self.chosen(self.at()),
            // The terminal sends letters; what they mean is the box's to say.
            Key::Esc | Key::No | Key::Char('n') => return Some(Choice::Keep),
            Key::Yes | Key::Char('y') if self.post.is_some() => self.on(0),
            Key::Digit(n) => self.on(usize::from(*n).wrapping_sub(1)),
            Key::Up => self.on(self.at().saturating_sub(1)),
            Key::Down => self.on(self.at().saturating_add(1)),
            Key::PageDown => self.reading.moved(true, self.reading.window),
            Key::PageUp => self.reading.moved(false, self.reading.window),
            Key::Wheel(down) => self.reading.moved(*down, 1),
            Key::Char(' ') => self.reading.moved(true, self.reading.window),
            Key::Click(at) if *at == self.at() => return self.chosen(*at),
            Key::Click(at) => self.on(*at),
            // This box has no tabs, no typed words and no second answer;
            // `y` with nothing to post does nothing.
            Key::Left
            | Key::Right
            | Key::Next
            | Key::Prev
            | Key::Other
            | Key::Yes
            | Key::Char(_)
            | Key::Backspace
            | Key::Shorter
            | Key::Longer => {}
        }
        None
    }

    /// The box in `room` on a screen `height` rows high. `holds`: it has the
    /// keyboard.
    pub fn paint(&mut self, room: Room, height: usize, holds: bool) -> Painted {
        let mut out = Painted::default();
        let width = room.width.saturating_sub(3).max(1);
        push(&mut out, room, head(&self.id));
        push(
            &mut out,
            room,
            Line::parts(&[(Tone::Faint, "┌─ "), (Tone::TabOpen, " REPORT ")]),
        );
        for row in wrap(&self.question, width, room.measure) {
            push(&mut out, room, gutter(&[(Tone::Strong, &row)]));
        }
        let named = width.saturating_sub(NAME);
        for (index, row) in (decide::command_lines(&self.title, named, room.measure))
            .iter()
            .enumerate()
        {
            let name = if index == 0 { "TITLE" } else { "" };
            let name = format!("{name:<NAME$}");
            push(
                &mut out,
                room,
                gutter(&[(Tone::Dim, &name), (Tone::Strong, &row.text)]),
            );
        }
        push(&mut out, room, Line::new(Tone::Faint, "│"));
        self.paint_body(&mut out, room, (width, height));
        push(&mut out, room, Line::new(Tone::Faint, "│"));
        for (name, says) in &self.notes {
            let upper = name.to_ascii_uppercase();
            let rows = wrap(&decide::escape(says), named, room.measure);
            for (index, row) in rows.iter().enumerate() {
                let name = if index == 0 { upper.as_str() } else { "" };
                let name = format!("{name:<NAME$}");
                push(
                    &mut out,
                    room,
                    gutter(&[(Tone::Dim, &name), (Tone::Plain, row)]),
                );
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
        for (at, (_, label)) in self.options().into_iter().enumerate() {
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
                    "typing does not answer: ↑ or ↓ first · ESC keeps the draft",
                ),
            ])
        } else {
            Line::parts(&[
                (Tone::Faint, "└─ "),
                (Tone::Plain, "ESC"),
                (Tone::Dim, " keeps the draft   "),
                (Tone::Plain, "ENTER"),
                (Tone::Dim, " answers   "),
                (Tone::Plain, "↑↓"),
                (Tone::Dim, " move"),
            ])
        };
        push(out, room, foot);
    }

    /// The body's rows, through a window when they are more than the screen
    /// holds. A row that only goes on from the one above says so.
    fn paint_body(&mut self, out: &mut Painted, room: Room, (width, height): (usize, usize)) {
        let rows = decide::command_lines(&self.body, width.saturating_sub(2), room.measure);
        let window = height.saturating_sub(AROUND).max(LEAST);
        self.reading.scroll = self.reading.scroll.min(rows.len().saturating_sub(window));
        let end = self.reading.scroll.saturating_add(window).min(rows.len());
        self.reading.seen_end |= end == rows.len();
        (self.reading.window, self.reading.total) = (window, rows.len());
        for row in rows.iter().take(end).skip(self.reading.scroll) {
            let lead = if row.wrapped { "┆ " } else { "  " };
            push(
                out,
                room,
                gutter(&[(Tone::Faint, lead), (Tone::Plain, &row.text)]),
            );
        }
        if rows.len() > window {
            let from = self.reading.scroll.saturating_add(1);
            let rest = match self.reading.seen_end || self.post.is_none() {
                true => String::new(),
                false => ": PgDn shows the rest before you can post it".to_owned(),
            };
            let more = format!("rows {from}-{end} of {}{rest}", rows.len());
            for row in wrap(&more, width, room.measure) {
                push(out, room, gutter(&[(Tone::Dim, &row)]));
            }
        }
    }
}

fn head(id: &str) -> Line {
    let mut line = Line::new(Tone::Accent, "● ");
    line.push(Tone::Strong, "Report");
    line.push(Tone::Plain, &format!("(send {id})"));
    line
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
mod tests;
