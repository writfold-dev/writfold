//! A line with its marks drawn another way: bold, emphasis, code and links.
//! Code is taken first: nothing in it is a mark. Where no attribute can be
//! drawn, all but a link stay as written.
use super::{Draw, marks};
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

    /// A closing tick, `*` or `_` at the line's end is not final: what
    /// comes next may join it, and the marks come back.
    fn may_grow(&mut self, open: usize, end: usize) {
        if end == self.text.len() {
            self.wait(open);
        }
    }

    /// Push what was not yet shown, up to `at`.
    fn catch_up(&mut self, shown: &mut usize, at: usize, tone: Tone) {
        self.show((*shown, at), tone);
        *shown = (*shown).max(at);
    }

    /// Show what is from `from` to `to`, its marks drawn.
    fn marks(&mut self, (from, to): (usize, usize), tone: Tone, draw: Draw) {
        let text = self.text.get(..to).unwrap_or_default();
        let (mut shown, mut at) = (from, from);
        while let Some(found) = next_mark(text, at) {
            at = match text.as_bytes().get(found) {
                Some(b'`') => self.code(text, &mut shown, found, (tone, draw)),
                Some(b'*' | b'_') => self.emphasis(text, &mut shown, found, (tone, draw)),
                Some(b'[') => self.link(text, &mut shown, found, (tone, draw)),
                _ => match marks::url(text, found) {
                    Some(end) => {
                        self.laid.spans.push((found, end));
                        end
                    }
                    None => found.saturating_add(1),
                },
            };
        }
        self.show((shown, to), tone);
    }

    /// The code at `at`: where the scan goes on.
    fn code(&mut self, text: &str, shown: &mut usize, at: usize, how: (Tone, Draw)) -> usize {
        let (tone, draw) = how;
        let (ticks, end) = marks::code(text, at);
        let Some(end) = end else {
            self.wait(at);
            return at.saturating_add(ticks);
        };
        self.may_grow(at, end);
        self.catch_up(shown, at, tone);
        let (open, close) = (at.saturating_add(ticks), end.saturating_sub(ticks));
        if draw == Draw::Full {
            // Every space of the content stays: a space that went would join
            // two words, and [`Self::wait`] reads words from the source.
            self.place(at);
            self.show((open, close), Tone::Code);
            self.place(close);
        } else {
            self.show((at, open), Tone::Faint);
            self.show((open, close), tone);
            self.show((close, end), Tone::Faint);
        }
        self.laid.spans.push((at, end));
        *shown = end;
        end
    }

    /// The `*` or `_` at `at`: bold, emphasis or neither.
    fn emphasis(&mut self, text: &str, shown: &mut usize, at: usize, how: (Tone, Draw)) -> usize {
        let count = marks::run(text, at);
        let mark = match text.as_bytes().get(at) {
            Some(b'*') => '*',
            _ => '_',
        };
        if mark == '*' && count >= 2 {
            return self.bold(text, shown, at, how);
        }
        if count > 1 {
            return at.saturating_add(count);
        }
        let next = at.saturating_add(1);
        if !marks::opens(text, at, mark) {
            return next;
        }
        let (close, open) = marks::emphasis(text, at, mark);
        if open || close.is_none() {
            self.wait(at);
        }
        let Some(close) = close else {
            return next;
        };
        let end = close.saturating_add(1);
        self.may_grow(at, end);
        self.laid.spans.push((at, end));
        if how.1 != Draw::Full {
            return next;
        }
        self.within(shown, (at, next, close, end), (how.0, Tone::Slant, how.1));
        end
    }

    fn bold(&mut self, text: &str, shown: &mut usize, at: usize, how: (Tone, Draw)) -> usize {
        // `***text***` is bold; its three go.
        let three = (marks::run(text, at) == 3).then(|| marks::bold(text, at, 3));
        let (stars, (close, open)) = match three {
            Some((Some(close), open)) => (3, (Some(close), open)),
            found => {
                // Three that are not closed yet still can be.
                if found.is_some() {
                    self.wait(at);
                }
                (2, marks::bold(text, at, 2))
            }
        };
        let inner = at.saturating_add(stars);
        if open || close.is_none() {
            self.wait(at);
        }
        let Some(close) = close else {
            return inner;
        };
        let end = close.saturating_add(stars);
        self.laid.spans.push((at, end));
        if how.1 != Draw::Full {
            return inner;
        }
        self.within(shown, (at, inner, close, end), (how.0, Tone::Strong, how.1));
        end
    }

    /// What stands between a pair of marks, in `tone`; the marks go.
    fn within(
        &mut self,
        shown: &mut usize,
        (at, inner, close, end): (usize, usize, usize, usize),
        (around, tone, draw): (Tone, Tone, Draw),
    ) {
        self.catch_up(shown, at, around);
        self.place(at);
        self.marks((inner, close), tone, draw);
        self.place(close);
        *shown = end;
    }

    /// `[text](address)`: the text, then the address dim; once when they
    /// are the same.
    fn link(&mut self, text: &str, shown: &mut usize, at: usize, how: (Tone, Draw)) -> usize {
        let (tone, draw) = how;
        let inner = at.saturating_add(1);
        let (close, end) = match marks::link(text, at) {
            marks::Link::Whole { close, end, open } => {
                if open {
                    self.wait(at);
                }
                (close, end)
            }
            marks::Link::Open => {
                self.wait(at);
                return inner;
            }
            marks::Link::None => return inner,
        };
        let address = (close.saturating_add(2), end.saturating_sub(1));
        self.laid.spans.push((at, end));
        self.catch_up(shown, at, tone);
        self.place(at);
        if text.get(inner..close) == text.get(address.0..address.1) {
            self.show((inner, close), tone);
        } else {
            self.marks((inner, close), tone, draw);
            self.place(close);
            self.laid.line.push(tone, " ");
            self.show(address, Tone::Dim);
        }
        self.place(address.1);
        *shown = end;
        end
    }
}

/// The next byte at or after `at` that a mark or an address may start at.
fn next_mark(text: &str, at: usize) -> Option<usize> {
    let rest = text.as_bytes().get(at..)?;
    let found = (rest.iter()).position(|b| matches!(b, b'`' | b'*' | b'_' | b'[' | b'h'))?;
    Some(at.saturating_add(found))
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

    /// Whether the line can be laid out again from the byte `at` of its
    /// source `text`: no mark is open before it, it is inside none, and it
    /// does not start with a mark whose meaning hangs on what is before.
    pub(super) fn safe(&self, text: &str, at: usize) -> bool {
        let head = text.get(..at).unwrap_or_default();
        let tail = text.get(at..).unwrap_or_default();
        (head.is_empty() || head.ends_with(' ') || !tail.starts_with(['*', '_', '[']))
            && self.open.is_none_or(|open| at < open)
            && !(self.spans.iter()).any(|(from, to)| *from < at && at < *to)
    }
}
