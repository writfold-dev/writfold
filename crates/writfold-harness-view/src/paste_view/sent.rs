//! Sent-prompt and waiting-prompt paste layout (#1467).
use super::{expanded_paste_rows, spec_of, summary_row, word};
use crate::cells::{Draw, Measure, Room, cells};
use crate::inert;
use crate::line::{Fill, Join, Line, Tone};
use writfold_harness::event::PasteBlock;

/// One paste word laid onto a sent prompt row: `(row_index, start_byte, end_byte, raw_bytes)`.
pub type PasteExpand = (usize, usize, usize, String);

struct ComposedSent {
    text: String,
    places: Vec<(usize, usize)>,
    words: Vec<(usize, usize, String)>,
}

fn compose_with_words(
    raw: &str,
    places: &[(usize, usize)],
    blocks: &[PasteBlock],
    room: Room,
) -> ComposedSent {
    let fill = room.draw == Draw::Full;
    let inner = room.width.saturating_sub(2).max(1);
    let mut text = String::new();
    let mut words = Vec::new();
    let mut mapped = Vec::new();
    let mut prev = 0_usize;
    for &block in blocks {
        let Some(before) = raw.get(prev..block.from) else {
            continue;
        };
        let Some(slice) = raw.get(block.from..block.to) else {
            continue;
        };
        let base = text.len();
        text.push_str(before);
        push_shifted_places(places, prev..block.from, base, &mut mapped);
        let w_start = text.len();
        let token = word(
            spec_of(block, slice, false),
            room.width,
            inner,
            fill,
            room.measure,
        );
        text.push_str(&token);
        words.push((w_start, text.len(), slice.to_owned()));
        prev = block.to;
    }
    let tail_base = text.len();
    text.push_str(raw.get(prev..).unwrap_or_default());
    push_shifted_places(
        places,
        prev..raw.len().saturating_add(1),
        tail_base,
        &mut mapped,
    );
    ComposedSent {
        text,
        places: mapped,
        words,
    }
}

fn push_shifted_places(
    places: &[(usize, usize)],
    window: std::ops::Range<usize>,
    base: usize,
    out: &mut Vec<(usize, usize)>,
) {
    for &(a, b) in places {
        if a >= window.start && b <= window.end {
            out.push((
                base.saturating_add(a.saturating_sub(window.start)),
                base.saturating_add(b.saturating_sub(window.start)),
            ));
        }
    }
}

struct ShownSent {
    text: String,
    places: Vec<(usize, usize)>,
    named: Vec<(usize, usize)>,
    words: Vec<(usize, usize, String)>,
}

fn make_inert_sent(composed: ComposedSent) -> ShownSent {
    let track: Vec<usize> = composed
        .places
        .iter()
        .flat_map(|&(a, b)| [a, b])
        .chain(composed.words.iter().flat_map(|(a, b, _)| [*a, *b]))
        .collect();
    let shown = inert::shown(&composed.text, "    ", &track);
    let place_n = composed.places.len().saturating_mul(2);
    let places = shown
        .at
        .get(..place_n)
        .unwrap_or_default()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| (a, b))
        .collect();
    let words = shown
        .at
        .get(place_n..)
        .unwrap_or_default()
        .as_chunks::<2>()
        .0
        .iter()
        .zip(composed.words)
        .map(|(&[a, b], (_, _, raw_slice))| (a, b, raw_slice))
        .collect();
    ShownSent {
        text: shown.text,
        places,
        named: shown.named,
        words,
    }
}

fn paint_row_spans(
    line: &mut Line,
    row_idx: usize,
    span: (usize, usize),
    shown: &ShownSent,
    expands: &mut Vec<PasteExpand>,
) {
    let (start, end) = span;
    let chrome = line.chrome;
    for &(a, b) in &shown.places {
        if a < end && b > start {
            let tone = if shown.text.get(a..b).is_some_and(|s| s.starts_with('/')) {
                Tone::Accent
            } else {
                Tone::Host
            };
            paint_range(
                line,
                chrome.saturating_add(a.max(start).saturating_sub(start)),
                chrome.saturating_add(b.min(end).saturating_sub(start)),
                tone,
            );
        }
    }
    for &(a, b) in &shown.named {
        if a < end && b > start {
            paint_range(
                line,
                chrome.saturating_add(a.max(start).saturating_sub(start)),
                chrome.saturating_add(b.min(end).saturating_sub(start)),
                Tone::Warn,
            );
        }
    }
    for (a, b, raw_slice) in &shown.words {
        if *a >= start && *b <= end {
            let lo = chrome.saturating_add(a.saturating_sub(start));
            let hi = chrome.saturating_add(b.saturating_sub(start));
            paint_range(line, lo, hi, Tone::TabWait);
            expands.push((row_idx, lo, hi, raw_slice.clone()));
        }
    }
}

/// Lay out a sent prompt that contains pasted blocks: replaces each block with
/// its compact word on `Fill::Band` (`Tone::TabWait`), never splitting a word
/// across rows, and records exact expansions for copy (#1467).
pub fn sent_prompt_rows(
    raw: &str,
    places: &[(usize, usize)],
    blocks: &[PasteBlock],
    room: Room,
    expanded: bool,
) -> (Vec<Line>, Vec<PasteExpand>) {
    let inner = room.width.saturating_sub(2).max(1);
    let shown = make_inert_sent(compose_with_words(raw, places, blocks, room));
    let word_ranges: Vec<(usize, usize)> = shown.words.iter().map(|&(a, b, _)| (a, b)).collect();
    let spans = wrap_keeping_words(&shown.text, inner, room.measure, &word_ranges);
    let mut out = Vec::new();
    let mut expands = Vec::new();
    let mut prev_end: Option<usize> = None;
    for (row_idx, (start, end)) in spans.into_iter().enumerate() {
        let part = shown.text.get(start..end).unwrap_or_default();
        let gutter = if row_idx == 0 { "❯ " } else { "  " };
        let mut line = Line::new(Tone::Dim, gutter).filled(Fill::Band);
        let chrome = line.text.len();
        line.push(Tone::Strong, part);
        line.chrome = chrome;
        line.joins = match prev_end {
            None => Join::Break,
            Some(pe) => crate::cells::between(&shown.text, pe, start),
        };
        prev_end = Some(end);
        paint_row_spans(&mut line, row_idx, (start, end), &shown, &mut expands);
        out.push(line);
    }
    if expanded {
        for &block in blocks {
            if let Some(slice) = raw.get(block.from..block.to) {
                out.extend(expanded_paste_rows(block, slice, room));
            }
        }
    } else if !blocks.is_empty() {
        out.push(summary_row(blocks, raw, room));
    }
    (out, expands)
}

/// Format a waiting prompt line with each paste block replaced by its word.
pub fn waiting_text(raw: &str, blocks: &[PasteBlock], room: Room) -> String {
    if blocks.is_empty() {
        return inert::shown(raw, "    ", &[]).text;
    }
    let fill = room.draw == Draw::Full;
    let inner = room.width.saturating_sub(2).max(1);
    let mut out = String::new();
    let mut prev = 0_usize;
    for &block in blocks {
        let Some(before) = raw.get(prev..block.from) else {
            continue;
        };
        let Some(slice) = raw.get(block.from..block.to) else {
            continue;
        };
        out.push_str(&inert::shown(before, "    ", &[]).text);
        out.push_str(&word(
            spec_of(block, slice, false),
            room.width,
            inner,
            fill,
            room.measure,
        ));
        prev = block.to;
    }
    out.push_str(&inert::shown(raw.get(prev..).unwrap_or_default(), "    ", &[]).text);
    out
}

/// Wrap `text` into byte spans no wider than `width`, keeping each `(a, b)` in
/// `words` unbroken on one row whenever it fits `width`.
fn wrap_keeping_words(
    text: &str,
    width: usize,
    measure: Measure,
    words: &[(usize, usize)],
) -> Vec<(usize, usize)> {
    let width = width.max(1);
    let mut out = Vec::new();
    let (mut start, mut used) = (0_usize, 0_usize);
    let mut word_start: Option<usize> = None;
    let mut spaced = false;
    for (at, ch) in text.char_indices() {
        if ch == '\n' {
            out.push((start, at));
            start = at.saturating_add(1);
            (used, word_start, spaced) = (0, None, false);
            continue;
        }
        let wide = measure(ch);
        let kept = words.iter().any(|&(a, b)| a <= at && at < b);
        if ch == ' ' && !kept {
            used = used.saturating_add(wide);
            spaced = true;
            continue;
        }
        let edge = words.iter().any(|&(a, b)| at == a || at == b) && at > start;
        if std::mem::take(&mut spaced) || edge {
            word_start = Some(at);
        }
        if used.saturating_add(wide) > width
            && let Some(begun) = word_start.take()
        {
            let trimmed_end = text.get(start..begun).map_or(begun, |s| {
                start.saturating_add(s.trim_end_matches(' ').len())
            });
            out.push((start, trimmed_end));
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

fn paint_range(row: &mut Line, a: usize, b: usize, tone: Tone) {
    if a >= b || row.text.get(a..b).is_none() {
        return;
    }
    let after = (row.marks.iter())
        .rev()
        .find(|(at, _)| *at <= b)
        .map_or(row.tone, |(_, tone)| *tone);
    row.marks.retain(|(at, _)| *at < a || *at > b);
    let next = row
        .marks
        .iter()
        .position(|(at, _)| *at > b)
        .unwrap_or(row.marks.len());
    row.marks.insert(next, (a, tone));
    if b < row.text.len() {
        row.marks.insert(next.saturating_add(1), (b, after));
    }
}
