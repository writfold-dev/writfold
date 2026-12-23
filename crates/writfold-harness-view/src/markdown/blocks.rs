//! What a line that is no fence and no table is: a heading, a rule, a
//! quote, a list's item or prose.
use super::{Draw, Laying, Resume, inline};
use crate::{
    layout::Room,
    line::{Join, Line, Tone},
};

/// A heading's level, and where its text starts.
pub(super) fn heading(line: &str) -> Option<(usize, usize)> {
    let rest = line.trim_start_matches('#');
    let level = line.len().saturating_sub(rest.len());
    // A heading with no text is shown as written.
    ((1..=6).contains(&level) && rest.starts_with(' ') && !rest.trim().is_empty())
        .then(|| (level, level.saturating_add(super::indent(rest))))
}

/// `---`, `***` or `___` alone on a line.
pub(super) fn rule(line: &str) -> bool {
    let line = line.trim();
    let mark = line.chars().next().filter(|c| matches!(c, '-' | '*' | '_'));
    line.len() >= 3 && mark.is_some_and(|mark| line.chars().all(|c| c == mark))
}

/// How many quotes a line stands in, and where its text starts.
pub(super) fn quote(line: &str) -> Option<(usize, usize)> {
    let mut rest = line.trim_start_matches(' ');
    let after = rest.strip_prefix('>')?;
    if !(after.is_empty() || after.starts_with([' ', '>'])) {
        return None;
    }
    let mut depth = 0_usize;
    while let Some(after) = rest.strip_prefix('>') {
        depth = depth.saturating_add(1);
        rest = after.strip_prefix(' ').unwrap_or(after);
    }
    Some((depth, line.len().saturating_sub(rest.len())))
}

/// Where the text of a list item starts, after its mark.
fn item(line: &str) -> Option<usize> {
    let lead = super::indent(line);
    let rest = line.get(lead..)?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let mark = match rest.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => 1,
        b'.' | b')' if (1..=9).contains(&digits) => digits.saturating_add(1),
        _ => return None,
    };
    (rest.as_bytes().get(mark) == Some(&b' ')).then(|| lead.saturating_add(mark).saturating_add(1))
}

/// How the rows of one wrapped line start.
struct Flow {
    /// Before the first row, when it starts the line.
    first: Line,
    /// Before each row that goes on.
    rest: Line,
    tone: Tone,
    /// How to go on from a row after the first.
    on: Resume,
}

impl Laying<'_> {
    /// One bold row, a blank one above it. A first level has a rule under
    /// it, a third and deeper are dim. Without attributes its `#`s stay.
    pub(super) fn heading(&mut self, (at, end): (usize, usize), (level, text): (usize, usize)) {
        let resume = self.here();
        if !self.blank {
            let blank = Line::new(Tone::Plain, "").laid(0, Join::Added);
            self.push(at, blank, resume);
        }
        let full = self.room.draw == Draw::Full;
        let from = if full { at.saturating_add(text) } else { at };
        let tone = match (full, level) {
            (false, _) => Tone::Plain,
            (true, 1 | 2) => Tone::Strong,
            (true, _) => Tone::Subhead,
        };
        let laid = inline::lay(self.slice((from, end)), tone, self.room.draw);
        let mut widest = 0_usize;
        for (index, (_, row)) in laid.wrap(self.room).into_iter().enumerate() {
            widest = widest.max(row.text.chars().map(self.room.measure).sum());
            self.push(at, row, resume.filter(|_| index == 0));
        }
        if level == 1 {
            self.ruled(at, widest, None);
            if let Some(row) = self.out.last_mut() {
                row.line.joins = Join::Added;
            }
        }
    }

    /// A faint row of `width` cells.
    pub(super) fn ruled(&mut self, at: usize, width: usize, resume: Option<Resume>) {
        let dash = if self.room.draw == Draw::Full {
            "─"
        } else {
            "-"
        };
        self.push(at, Line::new(Tone::Faint, dash.repeat(width)), resume);
    }

    /// The bars of `depth` quotes, no wider than half the room.
    fn bars(&self, depth: usize) -> Line {
        let bar = if self.room.draw == Draw::Full {
            "▎"
        } else {
            ">"
        };
        let most = self.room.width.div_euclid(4).max(1);
        let mut line = Line::new(Tone::Plain, "");
        for _ in 0..depth.min(most) {
            line.push(Tone::Faint, bar);
            line.push(Tone::Plain, " ");
        }
        line.chrome = line.text.len();
        line
    }

    /// A quoted line from its text's start: behind its bars, dim.
    pub(super) fn quoted(
        &mut self,
        (from, to): (usize, usize),
        depth: usize,
        resume: Option<Resume>,
    ) {
        let flow = Flow {
            first: self.bars(depth),
            rest: self.bars(depth),
            tone: Tone::Dim,
            on: Resume {
                quote: depth,
                ..Resume::default()
            },
        };
        let text = self.slice((from, to));
        // Where the line starts: the row's start when it is the first.
        let line = self.text.get(..from).and_then(|head| head.rfind('\n'));
        let line = line.map_or(0, |n| n.saturating_add(1));
        let start = if resume.is_some() {
            from.saturating_sub(line)
        } else {
            0
        };
        if text.is_empty() && resume.is_some() {
            let bars = Line::parts(&[(Tone::Faint, flow.first.text.trim_end())]);
            let bars = bars.clone().laid(bars.text.len(), Join::Break);
            self.push(from.saturating_sub(start), bars, resume);
            return;
        }
        self.flow((from, to), start, &flow, resume);
    }

    /// A paragraph's line or a list's item from `from` to `to`, wrapped by
    /// word under its own start. `resume` is for its first row; `None` when
    /// it goes on from an earlier row, which is `hang` in.
    pub(super) fn prose(
        &mut self,
        (from, to): (usize, usize),
        hang: usize,
        resume: Option<Resume>,
    ) {
        let line = self.slice((from, to));
        let written = self.room.draw == Draw::Written;
        let starts = resume.is_some() && !written;
        let (text, mark) = match item(line).filter(|_| starts) {
            Some(text) => (text, line.get(..text).unwrap_or_default().to_owned()),
            None if starts => (super::indent(line), " ".repeat(super::indent(line))),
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
        let flow = Flow {
            first: Line::new(Tone::Plain, mark),
            rest: Line::new(Tone::Plain, " ".repeat(hang)).laid(hang, Join::Break),
            tone: Tone::Plain,
            on: Resume {
                hang: Some(hang),
                ..Resume::default()
            },
        };
        self.flow((from.saturating_add(text), to), text, &flow, resume);
    }

    /// The text from `from` to `to`, `skipped` after its line's start,
    /// wrapped beside `flow`'s leads.
    fn flow(
        &mut self,
        (from, to): (usize, usize),
        skipped: usize,
        flow: &Flow,
        resume: Option<Resume>,
    ) {
        let text = self.slice((from, to)).to_owned();
        let laid = inline::lay(&text, flow.tone, self.room.draw);
        let hang: usize = flow.rest.text.chars().map(self.room.measure).sum();
        let inner = Room {
            width: self.room.width.saturating_sub(hang).max(1),
            ..self.room
        };
        for (index, (start, row)) in laid.wrap(inner).into_iter().enumerate() {
            let first = index == 0;
            let mut line = if first && resume.is_some() {
                flow.first.clone()
            } else {
                flow.rest.clone()
            };
            for (tone, text) in row.runs() {
                line.push(tone, text);
            }
            line.joins = match (first, resume) {
                (true, Some(_)) => Join::Break,
                (true, None) => self.carried,
                (false, _) => row.joins,
            };
            let cut = line.joins == Join::Cut;
            let (start, resume) = match (first, resume) {
                (true, Some(resume)) => (from.saturating_sub(skipped), Some(resume)),
                _ => {
                    let safe = laid.safe(&text, start);
                    let on = Resume { cut, ..flow.on };
                    (from.saturating_add(start), safe.then_some(on))
                }
            };
            self.push(start, line, resume);
        }
    }
}
