//! Code in colour (#1457), as a pass over finished rows: the layout knows
//! nothing of it, so the text, the widths, the wrapping and what a copy
//! gives are the same with and without.
//!
//! [`Want`] says what a block or a box would have coloured; the edge reads
//! the file it names, off the input thread, and [`Want::paint`] gives the
//! [`Painted`] lines of code. [`apply`] finds those lines in laid rows and
//! marks them.
use crate::line::{Fill, Join, Line, Tone};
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
}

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
    let within: Vec<(usize, usize, Tone)> = (marks.iter())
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

/// Mark the rows that hold `painted`'s code. A row whose code is not found
/// stays as it was.
pub fn apply(rows: &mut [Line], painted: &Painted) {
    // The line of code the last row was found in, and how far into it.
    let mut last: Option<(usize, usize)> = None;
    for row in rows {
        let Some(from) = code_at(row) else {
            continue;
        };
        let part = row.text.get(from..).unwrap_or_default().trim_end();
        if part.is_empty() {
            continue;
        }
        let (start, offset) = match last {
            None => (0, 0),
            Some((line, _)) if row.joins == Join::Break => (line.saturating_add(1), 0),
            Some(at) => at,
        };
        let found = (painted.lines.iter().enumerate().skip(start)).find_map(|(n, (code, _))| {
            let offset = if n == start { offset } else { 0 };
            let at = code.get(offset..)?.find(part)?;
            Some((n, offset.saturating_add(at)))
        });
        let Some((n, at)) = found else {
            continue;
        };
        last = Some((n, at.saturating_add(part.len())));
        if let Some((_, marks)) = painted.lines.get(n)
            && !marks.is_empty()
        {
            *row = marked(row, (from, part.len()), at, marks);
        }
    }
}

#[cfg(test)]
mod tests;
