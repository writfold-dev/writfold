//! The model's markdown as rows (#910): headings, `**bold**`, inline code,
//! fenced code, lists and tables. It is not a CommonMark parser: a line is
//! what it starts as, and whatever is not in that list is prose, as written.
//!
//! A text is laid out while it arrives, and rows on screen must not move.
//! So each row says whether the layout can be taken up again from where it
//! starts ([`Resume`]): not inside a mark that is still open, not inside a
//! table. The cache keeps every row before the last such row and lays out
//! the rest, and gets the rows of laying the whole text out.
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
};

mod inline;
mod table;

/// How much of markdown the terminal can show.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Draw {
    Full,
    /// No attributes (`NO_COLOR`, a dumb terminal): the marks bold would
    /// replace stay.
    Marks,
    /// The text as it was written.
    Written,
}

/// An open fence: its mark, how many of them, and its indent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Fence {
    mark: char,
    count: usize,
    indent: usize,
}

/// What must be known to lay the text out from a row's start.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Resume {
    /// The fence the row's line is in.
    fence: Option<Fence>,
    /// The row goes on with a paragraph, under this indent.
    hang: Option<usize>,
}

/// One row, where in the text it starts, and how to go on from there.
#[derive(Clone, Debug)]
pub struct Row {
    pub start: usize,
    pub line: Line,
    pub resume: Option<Resume>,
}

struct Laying<'a> {
    text: &'a str,
    room: Room,
    fence: Option<Fence>,
    /// Whether the row above is blank, or there is none.
    blank: bool,
    ended: bool,
    out: Vec<Row>,
}

/// `text` as rows of at most the room's width, taken up as `from` says.
/// `blank`: nothing, or a blank row, is above. `ended`: no more will come,
/// so a table that ends the text is whole.
pub fn rows(text: &str, from: Resume, blank: bool, ended: bool, room: Room) -> Vec<Row> {
    let mut laying = Laying {
        text,
        room,
        fence: from.fence,
        blank,
        ended,
        out: Vec::new(),
    };
    let mut at = 0_usize;
    if let Some(hang) = from.hang {
        let end = laying.line_end(0);
        laying.prose((0, end), hang, None);
        at = end.saturating_add(1);
    }
    while at <= text.len() {
        at = laying.line(at);
    }
    laying.out
}

/// The spaces a line starts with.
fn indent(line: &str) -> usize {
    line.len()
        .saturating_sub(line.trim_start_matches(' ').len())
}

/// The fence `line` opens, and its language.
fn opens(line: &str) -> Option<(Fence, &str)> {
    let rest = line.trim_start_matches(' ');
    let mark = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let info = rest.trim_start_matches(mark);
    let count = rest.len().saturating_sub(info.len());
    let fence = Fence {
        mark,
        count,
        indent: indent(line),
    };
    // Ticks after the mark make it inline code.
    (count >= 3 && !(mark == '`' && info.contains('`'))).then(|| (fence, info.trim()))
}

fn closes(line: &str, fence: Fence) -> bool {
    let line = line.trim();
    line.chars().count() >= fence.count && line.chars().all(|c| c == fence.mark)
}

/// Where the text of a heading starts.
fn heading(line: &str) -> Option<usize> {
    let rest = line.trim_start_matches('#');
    let level = line.len().saturating_sub(rest.len());
    ((1..=6).contains(&level) && rest.starts_with(' ')).then(|| level.saturating_add(indent(rest)))
}

/// Where the text of a list item starts, after its mark.
fn item(line: &str) -> Option<usize> {
    let lead = indent(line);
    let rest = line.get(lead..)?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let mark = match rest.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => 1,
        b'.' | b')' if (1..=9).contains(&digits) => digits.saturating_add(1),
        _ => return None,
    };
    (rest.as_bytes().get(mark) == Some(&b' ')).then(|| lead.saturating_add(mark).saturating_add(1))
}

impl Laying<'_> {
    fn line_end(&self, at: usize) -> usize {
        (self.text.get(at..).and_then(|rest| rest.find('\n')))
            .map_or(self.text.len(), |n| at.saturating_add(n))
    }

    fn slice(&self, (from, to): (usize, usize)) -> &str {
        self.text.get(from..to).unwrap_or_default()
    }

    /// Whether laying out can go on at a line's start.
    fn here(&self) -> Option<Resume> {
        Some(Resume {
            fence: self.fence,
            hang: None,
        })
    }

    fn push(&mut self, start: usize, line: Line, resume: Option<Resume>) {
        self.blank = line.text.trim().is_empty();
        self.out.push(Row {
            start,
            line,
            resume,
        });
    }

    /// Lay out what starts at `at`; where the next line starts.
    fn line(&mut self, at: usize) -> usize {
        let end = self.line_end(at);
        let next = end.saturating_add(1);
        let line = self.slice((at, end)).to_owned();
        if self.room.draw == Draw::Written {
            self.prose((at, end), 0, self.here());
            return next;
        }
        if let Some(fence) = self.fence {
            if closes(&line, fence) {
                self.fence = None;
            } else {
                self.code(at, &line, fence);
            }
            return next;
        }
        if line.trim().is_empty() {
            if !self.blank {
                self.push(at, Line::new(Tone::Plain, ""), self.here());
            }
            return next;
        }
        if let Some((fence, language)) = opens(&line) {
            if !language.is_empty() {
                let row = format!("{}{language}", " ".repeat(self.lead(fence.indent)));
                let row = layout::fit_line(Line::new(Tone::Dim, row), self.room);
                self.push(at, row, self.here());
            }
            self.fence = Some(fence);
            return next;
        }
        if line.trim_start().starts_with('|') {
            return self.pipes(at);
        }
        if let Some(text) = heading(&line) {
            self.heading((at, end), text);
            return next;
        }
        self.prose((at, end), 0, self.here());
        next
    }

    /// An indent that leaves at least half the width for what is indented.
    fn lead(&self, indent: usize) -> usize {
        indent.min(self.room.width.div_euclid(2))
    }

    /// One bold row, a blank one above it. Without attributes its `#`s stay.
    fn heading(&mut self, (at, end): (usize, usize), text: usize) {
        let resume = self.here();
        if !self.blank {
            self.push(at, Line::new(Tone::Plain, ""), resume);
        }
        let bold = self.room.draw == Draw::Full;
        let from = if bold { at.saturating_add(text) } else { at };
        let tone = if bold { Tone::Strong } else { Tone::Plain };
        let laid = inline::lay(self.slice((from, end)), tone, self.room.draw);
        for (index, (_, row)) in laid.wrap(self.room).into_iter().enumerate() {
            self.push(at, row, resume.filter(|_| index == 0));
        }
    }

    /// A paragraph's line or a list's item from `from` to `to`, wrapped by
    /// word under its own start. `resume` is for its first row; `None` when
    /// it goes on from an earlier row, which is `hang` in.
    fn prose(&mut self, (from, to): (usize, usize), hang: usize, resume: Option<Resume>) {
        let line = self.slice((from, to));
        let written = self.room.draw == Draw::Written;
        let starts = resume.is_some() && !written;
        let (text, mark) = match item(line).filter(|_| starts) {
            Some(text) => (text, line.get(..text).unwrap_or_default().to_owned()),
            None if starts => (indent(line), " ".repeat(indent(line))),
            None => (0, " ".repeat(hang)),
        };
        // `*` is drawn `-`, as the other marks of a list are.
        let mark = match mark.trim_start().strip_prefix('*') {
            Some(_) => mark.replacen('*', "-", 1),
            None => mark,
        };
        let cells: usize = mark.chars().map(self.room.measure).sum();
        let hang = self.lead(cells);
        let mark = if hang < cells {
            mark.trim_start()
        } else {
            &mark
        };
        let from = from.saturating_add(text);
        let laid = inline::lay(self.slice((from, to)), Tone::Plain, self.room.draw);
        let inner = Room {
            width: self.room.width.saturating_sub(hang).max(1),
            ..self.room
        };
        for (index, (start, row)) in laid.wrap(inner).into_iter().enumerate() {
            let first = index == 0;
            let lead = if first && resume.is_some() {
                mark.to_owned()
            } else {
                " ".repeat(hang)
            };
            let mut line = Line::new(Tone::Plain, lead);
            for (tone, text) in row.runs() {
                line.push(tone, text);
            }
            let (start, resume) = match (first, resume) {
                (true, Some(resume)) => (from.saturating_sub(text), Some(resume)),
                _ => {
                    let on = Resume {
                        fence: None,
                        hang: Some(hang),
                    };
                    let safe = laid.safe(start);
                    (from.saturating_add(start), safe.then_some(on))
                }
            };
            self.push(start, line, resume);
        }
    }

    /// A row of a fenced block: its spaces kept, cut by cell and never by
    /// word, a cut row going on behind `┆`.
    fn code(&mut self, at: usize, line: &str, fence: Fence) {
        let strip = indent(line).min(fence.indent);
        let text = line.get(strip..).unwrap_or_default().replace('\t', "    ");
        let lead = " ".repeat(self.lead(fence.indent));
        let used = lead.len().saturating_add(2);
        let width = self.room.width.saturating_sub(used).max(1);
        let mut resume = self.here();
        for (index, row) in cells(&text, width, self.room.measure).iter().enumerate() {
            let gutter = if index == 0 { "│ " } else { "┆ " };
            let line = Line::parts(&[
                (Tone::Plain, &lead),
                (Tone::Faint, gutter),
                (Tone::Plain, row),
            ]);
            self.push(at, line, resume.take());
        }
    }

    /// The lines from `at` that start with `|`: a table, once it has ended
    /// and is one, else as written. Where the next line starts.
    fn pipes(&mut self, at: usize) -> usize {
        let mut lines = Vec::new();
        let mut next = at;
        while next <= self.text.len() {
            let end = self.line_end(next);
            let line = self.slice((next, end));
            if !line.trim_start().starts_with('|') {
                break;
            }
            lines.push((next, end));
            next = end.saturating_add(1);
        }
        let whole = self.ended || next <= self.text.len();
        let written: Vec<&str> = lines.iter().map(|range| self.slice(*range)).collect();
        let mut resume = self.here();
        if let Some(rows) = table::lay(&written, self.room).filter(|_| whole) {
            for row in rows {
                self.push(at, row, resume.take());
            }
            return next;
        }
        for range in lines {
            let from = self.out.len();
            self.prose(range, 0, self.here());
            for row in self.out.iter_mut().skip(from) {
                row.start = at;
                row.resume = resume.take();
            }
        }
        next
    }
}

/// `text` cut into rows of at most `width` cells; one empty row for none.
fn cells(text: &str, width: usize, measure: layout::Measure) -> Vec<String> {
    let mut rows = vec![String::new()];
    let mut used = 0_usize;
    for letter in text.chars() {
        let wide = measure(letter);
        if used.saturating_add(wide) > width && used > 0 {
            rows.push(String::new());
            used = 0;
        }
        if let Some(row) = rows.last_mut() {
            row.push(letter);
        }
        used = used.saturating_add(wide);
    }
    rows
}

#[cfg(test)]
pub(crate) mod tests;
