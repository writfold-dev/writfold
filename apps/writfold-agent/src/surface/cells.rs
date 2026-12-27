//! The prompt's rows: cut at a word, and inside one only when it is longer
//! than the row (#917). Every byte but a line break stays on a row, so the
//! cursor's place is a byte of one of them.
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
use writfold_harness_view::cells::Measure;

/// The cells of one cluster. A terminal that joins its characters draws them
/// as one, which their own widths do not add up to: `⚠️` is two cells, and a
/// joined family no more than two (#1771). Where a character is written as an
/// ASCII stand-in nothing is joined.
fn cluster(grapheme: &str, measure: Measure) -> usize {
    let mut letters = grapheme.chars();
    if let (Some(only), None) = (letters.next(), letters.next()) {
        return measure(only);
    }
    let stands = |letter: char| measure(letter) != letter.width().unwrap_or(0);
    if grapheme.chars().any(stands) {
        return grapheme.chars().map(measure).sum();
    }
    grapheme.width()
}

/// The cells of the prompt's `text`, cluster by cluster.
fn cells(text: &str, measure: Measure) -> usize {
    (text.graphemes(true).filter(|part| *part != "\n"))
        .map(|part| cluster(part, measure))
        .sum()
}

/// Where each row of `text` begins and ends, no wider than `width` cells but
/// for the spaces a row may end with. A range of `words` is one word, with
/// its spaces, and a row may be cut before it and after it.
fn spans(
    text: &str,
    width: usize,
    measure: Measure,
    words: &[(usize, usize)],
) -> Vec<(usize, usize)> {
    let width = width.max(1);
    let mut out = Vec::new();
    let (mut start, mut used) = (0_usize, 0_usize);
    // Where the last word of the row begins, when a space stands before it.
    let mut word = None;
    let mut spaced = false;
    for (at, grapheme) in text.grapheme_indices(true) {
        let wide = cluster(grapheme, measure);
        if grapheme == "\n" {
            out.push((start, at));
            start = at.saturating_add(grapheme.len());
            (used, word, spaced) = (0, None, false);
            continue;
        }
        // Spaces hang off the end of a row rather than begin the next.
        let kept = words.iter().any(|&(a, b)| a <= at && at < b);
        if grapheme == " " && !kept {
            used = used.saturating_add(wide);
            spaced = true;
            continue;
        }
        let edge = words.iter().any(|&(a, b)| at == a || at == b) && at > start;
        if std::mem::take(&mut spaced) || edge {
            word = Some(at);
        }
        if used.saturating_add(wide) > width
            && let Some(begun) = word.take()
        {
            out.push((start, begun));
            start = begun;
            used = cells(text.get(begun..at).unwrap_or_default(), measure);
        }
        if used.saturating_add(wide) > width && at > start {
            out.push((start, at));
            start = at;
            used = 0;
        }
        used = used.saturating_add(wide);
    }
    out.push((start, text.len()));
    out
}

/// The rows of a prompt, and where the cursor is in them.
pub(super) struct Rows {
    /// Each row as painted: the spaces that hang past `width` are not.
    pub(super) rows: Vec<String>,
    /// The cursor's row, and its column in cells.
    pub(super) caret: (usize, usize),
}

/// Lay `text` out in `width` cells with the cursor before byte `cursor`.
pub(super) fn lay(
    text: &str,
    cursor: usize,
    width: usize,
    measure: Measure,
    words: &[(usize, usize)],
) -> Rows {
    let width = width.max(1);
    let spans = spans(text, width, measure, words);
    let row = (spans.iter())
        .rposition(|&(start, _)| start <= cursor)
        .unwrap_or_default();
    let before = spans
        .get(row)
        .and_then(|&(start, _)| text.get(start..cursor));
    let column = cells(before.unwrap_or_default(), measure);
    let caret = if column >= width {
        (row.saturating_add(1), 0)
    } else {
        (row, column)
    };
    let mut rows: Vec<String> = (spans.iter())
        .map(|&(start, end)| {
            let mut shown = text.get(start..end).unwrap_or_default().to_owned();
            // The row is measured once: a prompt of spaces is one long row.
            let mut wide = cells(&shown, measure);
            while wide > width && shown.ends_with(' ') {
                shown.pop();
                wide = wide.saturating_sub(measure(' '));
            }
            shown
        })
        .collect();
    if caret.0 >= rows.len() {
        rows.push(String::new());
    }
    Rows { rows, caret }
}

#[cfg(test)]
mod tests;
