//! The marks inside one line: `**bold**`, whose marks go, and code, whose
//! ticks stay and are faint. Code is taken first: nothing in it is a mark.
use super::Draw;
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
};

/// A line without the marks that are drawn another way.
pub(super) struct Laid {
    line: Line,
    /// For each byte shown, and the end: the first byte of the source that
    /// comes to that place.
    source: Vec<usize>,
    /// The source of each closed mark, its marks included.
    spans: Vec<(usize, usize)>,
    /// Where the word with the first mark still open starts. Text to come
    /// may close it, and the word, shorter by its marks, then fits on the
    /// row above: a row that starts with it can move too.
    open: Option<usize>,
}

struct Scan<'a> {
    text: &'a str,
    laid: Laid,
}

pub(super) fn lay(text: &str, tone: Tone, draw: Draw) -> Laid {
    let mut scan = Scan {
        text,
        laid: Laid {
            line: Line::new(tone, ""),
            source: Vec::with_capacity(text.len().saturating_add(1)),
            spans: Vec::new(),
            open: None,
        },
    };
    if draw == Draw::Written {
        scan.show((0, text.len()), tone);
    } else {
        scan.marks((0, text.len()), tone, draw);
    }
    scan.place(text.len());
    scan.laid
}

/// The run of ticks at `at` in `text`, and the end of the run that closes it.
fn code(text: &str, at: usize) -> (usize, Option<usize>) {
    let run = |from: usize| {
        (text.as_bytes().iter().skip(from))
            .take_while(|b| **b == b'`')
            .count()
    };
    let ticks = run(at);
    let mut from = at.saturating_add(ticks);
    while let Some(next) = text.get(from..).and_then(|rest| rest.find('`')) {
        let start = from.saturating_add(next);
        let found = run(start);
        from = start.saturating_add(found);
        if found == ticks {
            return (ticks, Some(from));
        }
    }
    (ticks, None)
}

/// Where the `**` that closes the one at `at` starts, and whether an open
/// tick was passed, which could still take it in.
fn bold(text: &str, at: usize) -> (Option<usize>, bool) {
    let bytes = text.as_bytes();
    let first = at.saturating_add(2);
    let (mut pos, mut open) = (first, false);
    if bytes.get(first).is_none_or(u8::is_ascii_whitespace) {
        return (None, false);
    }
    while let Some(byte) = bytes.get(pos) {
        if *byte == b'`' {
            let (ticks, end) = code(text, pos);
            open |= end.is_none();
            pos = end.unwrap_or(pos.saturating_add(ticks));
            continue;
        }
        let closing = bytes.get(pos..pos.saturating_add(2)) == Some(b"**");
        let before = pos.checked_sub(1).and_then(|p| bytes.get(p));
        if closing && pos > first && !before.is_some_and(u8::is_ascii_whitespace) {
            return (Some(pos), open);
        }
        pos = pos.saturating_add(1);
    }
    (None, open)
}

impl Scan<'_> {
    /// What is shown next comes from `at`, unless an earlier byte does.
    fn place(&mut self, at: usize) {
        if self.laid.source.len() == self.laid.line.text.len() {
            self.laid.source.push(at);
        }
    }

    fn show(&mut self, (from, to): (usize, usize), tone: Tone) {
        let text = self.text.get(from..to).unwrap_or_default();
        if text.is_empty() {
            return;
        }
        self.place(from);
        self.laid.line.push(tone, text);
        let rest = from.saturating_add(1)..to;
        self.laid.source.extend(rest);
    }

    fn wait(&mut self, at: usize) {
        let before = self.text.get(..at).unwrap_or_default();
        let at = before.rfind(' ').map_or(0, |space| space.saturating_add(1));
        self.laid.open = Some(self.laid.open.map_or(at, |open| open.min(at)));
    }

    fn marks(&mut self, (from, to): (usize, usize), tone: Tone, draw: Draw) {
        let text = self.text.get(..to).unwrap_or_default();
        let (mut shown, mut at) = (from, from);
        while let Some(next) = text.get(at..).and_then(|rest| rest.find(['`', '*'])) {
            at = at.saturating_add(next);
            if text.as_bytes().get(at) == Some(&b'`') {
                let (ticks, end) = code(text, at);
                let Some(end) = end else {
                    self.wait(at);
                    at = at.saturating_add(ticks);
                    continue;
                };
                self.show((shown, at), tone);
                let (open, close) = (at.saturating_add(ticks), end.saturating_sub(ticks));
                self.show((at, open), Tone::Faint);
                self.show((open, close), tone);
                self.show((close, end), Tone::Faint);
                self.laid.spans.push((at, end));
                (shown, at) = (end, end);
                continue;
            }
            if text.as_bytes().get(at.saturating_add(1)) != Some(&b'*') {
                at = at.saturating_add(1);
                continue;
            }
            let inner = at.saturating_add(2);
            let (close, open) = bold(text, at);
            if open || close.is_none() {
                self.wait(at);
            }
            let Some(close) = close else {
                at = inner;
                continue;
            };
            let end = close.saturating_add(2);
            self.laid.spans.push((at, end));
            if draw == Draw::Full {
                self.show((shown, at), tone);
                self.place(at);
                self.marks((inner, close), Tone::Strong, draw);
                self.place(close);
                shown = end;
            }
            at = if draw == Draw::Full { end } else { inner };
        }
        self.show((shown, to), tone);
    }
}

impl Laid {
    /// The line in rows, each with the byte of the source it starts at.
    pub(super) fn wrap(&self, room: Room) -> Vec<(usize, Line)> {
        let spans = layout::spans(&self.line.text, room.width, room.measure);
        (spans.into_iter())
            .map(|(start, row)| {
                let source = self.source.get(start).copied().unwrap_or_default();
                let end = start.saturating_add(row.len());
                (source, self.part(start, end))
            })
            .collect()
    }

    /// The bytes shown from `from` to `to`, in their tones.
    fn part(&self, from: usize, to: usize) -> Line {
        let mut out = Line::new(self.line.tone, "");
        let mut at = 0_usize;
        for (tone, text) in self.line.runs() {
            let end = at.saturating_add(text.len());
            let (a, b) = (from.clamp(at, end), to.clamp(at, end));
            let kept = text.get(a.saturating_sub(at)..b.saturating_sub(at));
            out.push(tone, kept.unwrap_or_default());
            at = end;
        }
        out
    }

    pub(super) fn width(&self, measure: layout::Measure) -> usize {
        self.line.text.chars().map(measure).sum()
    }

    /// Whether the line can be laid out again from the source's byte `at`:
    /// no mark is open before it, and it is inside none.
    pub(super) fn safe(&self, at: usize) -> bool {
        self.open.is_none_or(|open| at < open)
            && !(self.spans.iter()).any(|(from, to)| *from < at && at < *to)
    }
}
