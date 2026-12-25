//! Code in colour (#1457), as a pass over finished rows: the layout knows
//! nothing of it, so the text, the widths, the wrapping and what a copy
//! gives are the same with and without.
//!
//! [`Want`] says what a block or a box would have coloured; the edge reads
//! the file it names, off the input thread, and [`Want::paint`] gives the
//! [`Painted`] lines of code. [`apply`] finds those lines in laid rows and
//! marks them.
use crate::line::{Fill, Join, Line, Tone};
use std::collections::HashMap;
use writfold_syntax::{Class, Language};

pub(crate) mod want;
pub use want::Want;
/// The longest file that is worth reading for [`Want::paint`].
pub use writfold_syntax::MAX_BYTES;

/// Bytes of a drawn line and the tone each run of them takes.
type Marks = Vec<(usize, usize, Tone)>;

/// The lines of code of one block or box, in the order they are drawn.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Painted {
    pub(crate) lines: Vec<(String, Marks)>,
    /// Where each line stands, by its text without trailing blanks: what a
    /// row is looked up in when it is not one of the next ones. Made off the
    /// input thread, so that marking rows never searches the lines.
    places: HashMap<String, Vec<usize>>,
}

/// How far into the lines of code the rows have got: the line of the last
/// row that was found, and how much of it that row and those before it held.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cursor(Option<(usize, usize)>);

/// How many lines after the last one a row is compared with before it is
/// looked up by its whole text.
const NEAR: usize = 4;

fn tone(class: Class) -> Tone {
    match class {
        Class::Comment => Tone::SynComment,
        Class::Keyword => Tone::SynKeyword,
        Class::Function => Tone::SynFunction,
        Class::Variable => Tone::SynVariable,
        Class::String => Tone::SynString,
        Class::Number => Tone::SynNumber,
        Class::Type => Tone::SynType,
    }
}

/// Where the code of a row starts: after a diff's sign, or after the bar of
/// a fenced block. None for a row that holds no code.
fn code_at(line: &Line) -> Option<usize> {
    let sign = match line.fill {
        Fill::Added => "+ ",
        Fill::Removed => "- ",
        Fill::None | Fill::Band | Fill::Focus => {
            let mut at = 0_usize;
            for (tone, text) in line.runs() {
                at = at.saturating_add(text.len());
                if tone == Tone::Faint && matches!(text, "│ " | "┆ ") {
                    return Some(at);
                }
            }
            return None;
        }
    };
    let signed = (line.text.match_indices(sign)).find(|(at, _)| {
        line.text
            .get(..*at)
            .is_some_and(|before| before.ends_with(' '))
    });
    let wrapped = || line.text.find("┆ ").map(|at| at.saturating_add("┆ ".len()));
    Some(match signed {
        Some((at, _)) => at.saturating_add(sign.len()),
        None => wrapped().unwrap_or(line.chrome),
    })
}

/// `line` with `marks` over the code that starts at byte `from`, which is
/// byte `offset` of its line of code.
fn marked(line: &Line, (from, len): (usize, usize), offset: usize, marks: &Marks) -> Line {
    let end = from.saturating_add(len);
    // Where the tone changes within the row, and to what.
    let rest = (line.fill != Fill::None).then_some(Tone::SynText);
    // The marks are in order: only those over this row are read, however
    // long the line is.
    let first = marks.partition_point(|&(_, stop, _)| stop <= offset);
    let last = offset.saturating_add(len);
    let within: Vec<(usize, usize, Tone)> = (marks.iter().skip(first))
        .take_while(|&&(start, _, _)| start < last)
        .filter_map(|&(start, stop, tone)| {
            let place = |at: usize| from.saturating_add(at.saturating_sub(offset)).min(end);
            let (start, stop) = (place(start), place(stop));
            (start < stop).then_some((start, stop, tone))
        })
        .collect();
    let mut out = Line::new(Tone::Plain, String::new());
    let mut at = 0_usize;
    for (tone, text) in line.runs() {
        let stop = at.saturating_add(text.len());
        let mut cuts = vec![at, stop];
        cuts.extend([from, end]);
        cuts.extend(within.iter().flat_map(|&(a, b, _)| [a, b]));
        cuts.retain(|cut| (at..=stop).contains(cut));
        cuts.sort_unstable();
        cuts.dedup();
        for pair in cuts.windows(2) {
            let &[a, b] = pair else { continue };
            let found = within.iter().find(|&&(s, e, _)| s <= a && b <= e);
            let shade = match found {
                Some(&(_, _, class)) => class,
                None if (from..end).contains(&a) && tone == Tone::Plain => rest.unwrap_or(tone),
                None => tone,
            };
            let piece = line.text.get(a..b).unwrap_or_default();
            out.push(shade, piece);
        }
        at = stop;
    }
    (out.fill, out.chrome, out.joins) = (line.fill, line.chrome, line.joins);
    out
}

impl Painted {
    /// Take the lines of `more`, which stand after these.
    pub(crate) fn append(&mut self, more: Painted) {
        let first = self.lines.len();
        for (part, places) in more.places {
            let kept = self.places.entry(part).or_default();
            kept.extend(places.into_iter().map(|n| first.saturating_add(n)));
        }
        self.lines.extend(more.lines);
    }

    /// Index the lines, once they are all there.
    pub(crate) fn index(&mut self) {
        for (n, (code, _)) in self.lines.iter().enumerate() {
            let places = self.places.entry(code.trim_end().to_owned()).or_default();
            places.push(n);
        }
    }

    /// Whether `part` stands at byte `offset` of line `n` or just after it:
    /// where, if so.
    fn at(&self, n: usize, offset: usize, part: &str) -> Option<usize> {
        let code = self.lines.get(n)?.0.as_str();
        // A wrapped row follows the one before with at most some blanks.
        let mut end = offset.saturating_add(part.len()).saturating_add(NEAR * 4);
        while end < code.len() && !code.is_char_boundary(end) {
            end = end.saturating_add(1);
        }
        let near = code.get(offset..end.min(code.len()))?;
        work::count(near.len());
        Some(offset.saturating_add(near.find(part)?))
    }

    /// The line and the byte that the row holding `part` is, after `from`.
    /// The work does not grow with the number of lines, found or not.
    fn find(&self, from: Cursor, next: bool, part: &str) -> Option<(usize, usize)> {
        let start = match from.0 {
            None => 0,
            Some((line, _)) if next => line.saturating_add(1),
            Some((line, offset)) => match self.at(line, offset, part) {
                Some(at) => return Some((line, at)),
                None => line.saturating_add(1),
            },
        };
        let near =
            (start..start.saturating_add(NEAR)).find_map(|n| Some((n, self.at(n, 0, part)?)));
        near.or_else(|| {
            // A view that folds rows away goes on further down.
            let places = self.places.get(part)?;
            let n = *places.get(places.partition_point(|n| *n < start))?;
            Some((n, 0))
        })
    }
}

/// How much the input thread has looked at, in bytes, for the tests: what one
/// token of an answer costs must not grow with the answer.
///
/// Kept by thread, as each test runs on one, and as a list: the quality check
/// does not read the body of a `thread_local!`.
pub(crate) mod work {
    #[cfg(test)]
    use std::sync::{Mutex, PoisonError};
    #[cfg(test)]
    use std::thread::{self, ThreadId};

    #[cfg(test)]
    static LOOKED: Mutex<Vec<(ThreadId, usize)>> = Mutex::new(Vec::new());

    pub(crate) fn count(_bytes: usize) {
        #[cfg(test)]
        {
            let mut all = LOOKED.lock().unwrap_or_else(PoisonError::into_inner);
            let me = thread::current().id();
            if let Some((_, looked)) = all.iter_mut().find(|(id, _)| *id == me) {
                *looked = looked.saturating_add(_bytes);
            }
        }
    }

    /// What this thread has looked at since it last asked; counting begins
    /// with the first time.
    #[cfg(test)]
    pub(crate) fn taken() -> usize {
        let mut all = LOOKED.lock().unwrap_or_else(PoisonError::into_inner);
        let me = thread::current().id();
        let before = all.iter().find(|(id, _)| *id == me).map(|(_, n)| *n);
        all.retain(|(id, _)| *id != me);
        all.push((me, 0));
        before.unwrap_or_default()
    }
}

/// Mark the rows that hold `painted`'s code. A row whose code is not found
/// stays as it was.
pub fn apply(rows: &mut [Line], painted: &Painted) {
    apply_from(rows, painted, Cursor::default(), &mut Vec::new());
}

/// [`apply`] to rows that follow ones already marked: `from` is where those
/// got to, and `after` is given where each of these gets to.
pub(crate) fn apply_from(
    rows: &mut [Line],
    painted: &Painted,
    mut from: Cursor,
    after: &mut Vec<Cursor>,
) {
    for row in rows {
        work::count(row.text.len());
        if let Some(code) = code_at(row) {
            let part = row.text.get(code..).unwrap_or_default().trim_end();
            let found = (!part.is_empty())
                .then(|| painted.find(from, row.joins == Join::Break, part))
                .flatten();
            if let Some((n, at)) = found {
                from = Cursor(Some((n, at.saturating_add(part.len()))));
                if let Some((_, marks)) = painted.lines.get(n)
                    && !marks.is_empty()
                {
                    *row = marked(row, (code, part.len()), at, marks);
                }
            }
        }
        after.push(from);
    }
}

#[cfg(test)]
mod tests;
