//! The model's markdown as rows (#910, #948): headings, bold, emphasis,
//! inline code, links, quotes, rules, fenced code, lists and tables. It is
//! not a CommonMark parser: a line is
//! what it starts as, and whatever is not in that list is prose, as written.
//!
//! A text is laid out while it arrives, and rows on screen must not move.
//! So each row says whether the layout can be taken up again from where it
//! starts ([`Resume`]): not inside a mark that is still open, not inside a
//! table. The cache keeps every row before the last such row and lays out
//! the rest, and gets the rows of laying the whole text out.
use crate::{
    layout::{self, Room},
    line::{Join, Line, Tone},
};

mod blocks;
mod inline;
mod marks;
mod table;

/// How much of markdown the terminal can show.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Draw {
    Full,
    /// No attributes (`NO_COLOR`, a dumb terminal): the marks that a
    /// tone would replace stay.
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
    /// The row goes on with a quoted line, behind this many bars.
    quote: usize,
    /// The row above was cut inside a word.
    cut: bool,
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
    /// How a first row that goes on joins the one above.
    carried: Join,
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
        carried: if from.cut { Join::Cut } else { Join::Space },
        out: Vec::new(),
    };
    let mut at = 0_usize;
    if from.hang.is_some() || from.quote > 0 {
        let end = laying.line_end(0);
        match from.hang {
            Some(hang) => laying.prose((0, end), hang, None),
            None => laying.quoted((0, end), from.quote, None),
        }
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
pub(crate) fn opens(line: &str) -> Option<(Fence, &str)> {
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

pub(crate) fn closes(line: &str, fence: Fence) -> bool {
    let line = line.trim();
    line.chars().count() >= fence.count && line.chars().all(|c| c == fence.mark)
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
            ..Resume::default()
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
                let row = Line::new(Tone::Dim, row).laid(self.lead(fence.indent), Join::Break);
                let row = layout::fit_line(row, self.room);
                self.push(at, row, self.here());
            }
            self.fence = Some(fence);
            return next;
        }
        if line.trim_start().starts_with('|') {
            return self.pipes(at);
        }
        if let Some(heading) = blocks::heading(&line) {
            self.heading((at, end), heading);
            return next;
        }
        // A rule ends with its line: until then the line may go on.
        if blocks::rule(&line) && (self.ended || end < self.text.len()) {
            self.ruled(at, self.room.width, self.here());
            return next;
        }
        if let Some((depth, text)) = blocks::quote(&line) {
            self.quoted((at.saturating_add(text), end), depth, self.here());
            return next;
        }
        self.prose((at, end), 0, self.here());
        next
    }

    /// An indent that leaves at least half the width for what is indented.
    fn lead(&self, indent: usize) -> usize {
        indent.min(self.room.width.div_euclid(2))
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
            let joins = if index == 0 { Join::Break } else { Join::Cut };
            let chrome = lead.len().saturating_add(gutter.len());
            let line = Line::parts(&[
                (Tone::Plain, &lead),
                (Tone::Faint, gutter),
                (Tone::Plain, row),
            ])
            .laid(chrome, joins);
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
        // As written means every mark, ticks too.
        let draw = std::mem::replace(&mut self.room.draw, Draw::Written);
        for range in lines {
            let from = self.out.len();
            self.prose(range, 0, self.here());
            for row in self.out.iter_mut().skip(from) {
                row.start = at;
                row.resume = resume.take();
            }
        }
        self.room.draw = draw;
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
