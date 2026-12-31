//! Shared paste rendering for prompts, queued messages, the transcript and the
//! pager (#1465, #1467): one word formatter, one dim summary row, and one
//! guttered expanded view. All paste bytes pass through [`crate::inert`] so no
//! control or bidirectional character ever reaches a terminal (P10).
use crate::cells::{Draw, Measure, Room, cells, fit_line, joined};
use crate::inert;
use crate::line::{Join, Line, Tone};
use writfold_harness::event::{PasteBlock, count_lines_chars};

/// Terminal width below which a paste's word drops its unit (`lines`).
pub const NARROW: usize = 48;

/// Description of one paste block for drawing its compact word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WordSpec {
    pub number: usize,
    pub lines: usize,
    pub characters: usize,
    pub edited: bool,
    /// Carries `! ` (unseen characters or possible secret).
    pub marked: bool,
    /// Cursor is currently on this paste word.
    pub on: bool,
}

/// Format an integer with comma thousands separators (`14652` -> `"14,652"`).
pub fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && digits.len().saturating_sub(at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Count and unit label for a paste word (`("180", "lines")` or
/// `("14,652", "characters")`).
pub fn counted(lines: usize, characters: usize) -> (String, &'static str) {
    match lines {
        0 | 1 => (grouped(characters), "characters"),
        n => (grouped(n), "lines"),
    }
}

/// Compact byte size for paste cards and headers (`0.7 KB`, `12 KB`, `1.2 MB`).
pub fn size_label(bytes: usize) -> String {
    if bytes < 1024 {
        let tenths = bytes.saturating_mul(10).saturating_add(512) / 1024;
        return format!("0.{tenths} KB");
    }
    if bytes < 1024 * 1024 {
        let kb = bytes.saturating_add(512) / 1024;
        return format!("{kb} KB");
    }
    let tenths = bytes.saturating_mul(10) / (1024 * 1024);
    format!("{}.{} MB", tenths / 10, tenths % 10)
}

/// Render the compact one-word token for a folded paste, fitting inside `inner`
/// cells. Drops `edited`, then unit, then count, then `paste` in order.
pub fn word(spec: WordSpec, width: usize, inner: usize, fill: bool, measure: Measure) -> String {
    let (count, unit) = counted(spec.lines, spec.characters);
    let number = spec.number;
    let mark = if spec.marked { "! " } else { "" };
    let dot = if fill { "·" } else { "-" };
    let edited_form = spec
        .edited
        .then(|| format!("{mark}paste {number} {dot} {count} {unit} {dot} edited"));
    let whole = format!("{mark}paste {number} {dot} {count} {unit}");
    let short = format!("{mark}paste {number} {dot} {count}");
    let named = format!("{mark}paste {number}");
    let least = format!("{mark}{number}");
    let (open, close) = match (fill, spec.on) {
        (true, _) => (" ", " "),
        (false, false) => ("[", "]"),
        (false, true) => (">", "<"),
    };
    let fits = |form: &String| cells(form, measure).saturating_add(2) <= inner;
    let wide = width >= NARROW;
    let candidates = edited_form
        .filter(|_| wide)
        .into_iter()
        .chain(wide.then_some(whole))
        .chain([short, named]);
    let chosen = candidates.into_iter().find(fits).unwrap_or(least);
    format!("{open}{chosen}{close}")
}

/// Build a [`WordSpec`] from a persisted [`PasteBlock`] and its raw bytes.
pub fn spec_of(block: PasteBlock, slice: &str, on: bool) -> WordSpec {
    let (lines, characters) = count_lines_chars(slice);
    WordSpec {
        number: block.number,
        lines,
        characters,
        edited: block.edited,
        marked: inert::counted(slice).any(),
        on,
    }
}

/// One dim `Join::Added` row under a sent prompt summarizing its folded pastes.
pub fn summary_row(blocks: &[PasteBlock], raw: &str, room: Room) -> Line {
    let text = if blocks.len() == 1 {
        let slice = blocks
            .first()
            .and_then(|b| raw.get(b.from..b.to))
            .unwrap_or_default();
        let (lines, chars) = count_lines_chars(slice);
        let (count, unit) = counted(lines, chars);
        format!("  … {count} pasted {unit} · Ctrl+O")
    } else {
        let total_lines: usize = blocks
            .iter()
            .map(|b| {
                let slice = raw.get(b.from..b.to).unwrap_or_default();
                count_lines_chars(slice).0.max(1)
            })
            .sum();
        format!(
            "  … {} lines in {} pastes · Ctrl+O",
            grouped(total_lines),
            blocks.len()
        )
    };
    fit_line(Line::new(Tone::Dim, text).laid(2, Join::Added), room)
}

/// Header row for one paste in a card or expanded pager view (`Join::Added`).
pub fn header_row(block: PasteBlock, slice: &str, room: Room) -> Line {
    let (lines, chars) = count_lines_chars(slice);
    let (count, unit) = counted(lines, chars);
    let size = size_label(slice.len());
    let edited = if block.edited { " · edited" } else { "" };
    let mut line = Line::parts(&[
        (Tone::Plain, "  "),
        (Tone::Strong, &format!("paste {}", block.number)),
        (Tone::Dim, &format!("  {count} {unit} · {size}{edited}")),
    ]);
    let unseen = inert::counted(slice);
    if unseen.any() {
        let note = match (unseen.control, unseen.invisible) {
            (c, 0) => format!(" · ! {c} control"),
            (0, i) => format!(" · ! {i} invisible"),
            (c, i) => format!(" · ! {c} control, {i} invisible"),
        };
        line.push(Tone::Warn, &note);
    }
    fit_line(line.laid(2, Join::Added), room)
}

/// Render one paste's full text behind a faint `│` gutter with dim right-aligned
/// line numbers and `┆` wrap continuation, safe against P10.
pub fn expanded_paste_rows(block: PasteBlock, slice: &str, room: Room) -> Vec<Line> {
    let mut out = vec![header_row(block, slice, room)];
    let raw_lines: Vec<&str> = slice
        .strip_suffix('\n')
        .unwrap_or(slice)
        .split('\n')
        .collect();
    let total = raw_lines.len().max(1);
    let num_w = total.to_string().len().max(3);
    let ascii = room.draw == Draw::Written;
    let (bar, cont) = if ascii {
        ("  | ", "  : ")
    } else {
        ("  │ ", "  ┆ ")
    };
    let prefix_cells = cells(bar, room.measure)
        .saturating_add(num_w)
        .saturating_add(2);
    let inner = room.width.saturating_sub(prefix_cells).max(1);
    let blank_num = " ".repeat(num_w);
    for (idx, raw_line) in raw_lines.iter().enumerate() {
        let shown = inert::shown(raw_line, "    ", &[]);
        let wrapped = joined(&shown.text, inner, room.measure);
        let mut cursor = 0_usize;
        for (part_idx, (joins, part)) in wrapped.into_iter().enumerate() {
            let mut line = if part_idx == 0 {
                Line::parts(&[
                    (Tone::Faint, bar),
                    (Tone::Dim, &format!("{:>num_w$}  ", idx.saturating_add(1))),
                ])
            } else {
                Line::parts(&[(Tone::Faint, cont), (Tone::Dim, &format!("{blank_num}  "))])
            };
            let chrome = line.text.len();
            let start = shown
                .text
                .get(cursor..)
                .and_then(|rest| rest.find(&part))
                .map_or(cursor, |off| cursor.saturating_add(off));
            let end = start.saturating_add(part.len());
            cursor = end;
            append_with_warn(&mut line, &part, start, &shown.named);
            line.chrome = chrome;
            line.joins = if part_idx == 0 { Join::Break } else { joins };
            out.push(line);
        }
    }
    out
}

/// Append `part` (which starts at `start` in the sanitized string) painting any
/// overlapping `named` unseen-character spans in `Tone::Warn`.
fn append_with_warn(line: &mut Line, part: &str, start: usize, named: &[(usize, usize)]) {
    let end = start.saturating_add(part.len());
    let mut pos = 0_usize;
    for &(a, b) in named {
        if b <= start || a >= end {
            continue;
        }
        let lo = a.max(start).saturating_sub(start);
        let hi = b.min(end).saturating_sub(start);
        if lo > pos
            && let Some(plain) = part.get(pos..lo)
        {
            line.push(Tone::Plain, plain);
        }
        if hi > lo
            && let Some(warn) = part.get(lo..hi)
        {
            line.push(Tone::Warn, warn);
        }
        pos = hi;
    }
    if pos < part.len()
        && let Some(tail) = part.get(pos..)
    {
        line.push(Tone::Plain, tail);
    }
}

mod sent;
pub use sent::{PasteExpand, sent_prompt_rows, waiting_text};
