//! A place in the transcript: a block, a part of it, and a byte offset in that
//! part's text (#1798, RFC `2026-12-27-a-place-in-the-transcript`).
//!
//! Row metadata is stored beside `Vec<Line>` (leaving `line.rs` untouched for
//! its Kani proofs) so scroll anchors, selections and search matches survive
//! changes of terminal width cleanly.
use crate::cells::Measure;
use crate::line::{Join, Line};
use crate::paste_view::PasteExpand;
use crate::scene::{Block, BlockKind};
use crate::tab;

/// Which logical text of a block a place lies in.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Part {
    Head,
    Answer,
    Body,
    Tail,
}

#[expect(
    clippy::derivable_impls,
    reason = "xtask opaque-macro check forbids #[default] on enum variants"
)]
impl Default for Part {
    fn default() -> Self {
        Part::Head
    }
}

/// A stable address inside the transcript that survives terminal width changes.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct Place {
    pub block: usize,
    pub part: Part,
    pub offset: usize,
}

/// Per-row source mapping kept alongside `Vec<Line>`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RowMeta {
    pub block: usize,
    pub part: Part,
    /// Byte offset of this row's first non-chrome byte inside `(block, part)`.
    pub start: usize,
    /// Byte span covered by this row inside `(block, part)`.
    pub len: usize,
    /// True for atomic multi-row units (e.g. tables) whose internal places map
    /// to the unit's start offset.
    pub atomic: bool,
    /// Paste word ranges on this row (byte offsets in `line.text` including
    /// chrome) mapped to the exact raw paste bytes for copy (#1467).
    pub expands: Vec<(usize, usize, String)>,
}

/// Clamp a place's offset into a replaced part's length (`settleOff`).
pub fn settle_offset(offset: usize, len: usize) -> usize {
    offset.min(len)
}

/// A selection survives a block update only when the new text begins with the
/// old text (`keepSel`).
pub fn keep_selection(old_prefix: &str, new_text: &str) -> bool {
    new_text.starts_with(old_prefix)
}

/// Return the logical text of `part` on `block`.
pub fn part_text(block: &Block, part: Part) -> &str {
    match part {
        Part::Head => &block.head,
        Part::Answer => block.answer.as_deref().unwrap_or_default(),
        Part::Body => &block.body,
        Part::Tail => &block.tail,
    }
}

/// Byte length of `text` after restoring [`tab::CELLS`] to single `'\t'` bytes,
/// without allocating a `String` (#1798).
fn restored_len(text: &str) -> usize {
    let tabs = text.matches(tab::CELLS).count();
    text.len()
        .saturating_sub(tabs.saturating_mul(tab::CELLS.len().saturating_sub(1)))
}

/// Build per-row [`RowMeta`] for one laid block.
pub fn meta_for_block(
    block_index: usize,
    block: &Block,
    lines: &[Line],
    text_starts: Option<&[usize]>,
    expands: &[PasteExpand],
) -> Vec<RowMeta> {
    let mut out = Vec::with_capacity(lines.len());
    push_meta_for_block(block_index, block, lines, text_starts, expands, &mut out);
    out
}

/// Append per-row [`RowMeta`] for one laid block directly into `out`,
/// avoiding per-block `Vec` and `String` allocations on 5,000-block width resizes (#1798).
pub fn push_meta_for_block(
    block_index: usize,
    block: &Block,
    lines: &[Line],
    text_starts: Option<&[usize]>,
    expands: &[PasteExpand],
    out: &mut Vec<RowMeta>,
) {
    push_meta_with_starts(
        block_index,
        block,
        lines,
        &|idx| text_starts.and_then(|s| s.get(idx).copied()),
        text_starts.is_some(),
        expands,
        out,
    );
}

/// Like [`push_meta_for_block`], taking a start-offset lookup closure so
/// callers with `(usize, Option<Resume>)` slices allocate nothing.
pub fn push_meta_with_starts(
    block_index: usize,
    block: &Block,
    lines: &[Line],
    start_at: &dyn Fn(usize) -> Option<usize>,
    has_starts: bool,
    expands: &[PasteExpand],
    out: &mut Vec<RowMeta>,
) {
    if block.kind == BlockKind::Text {
        push_text_meta(block_index, block, lines, start_at, has_starts, out);
        return;
    }
    let default_part = match block.kind {
        BlockKind::Prompt | BlockKind::Notice | BlockKind::Chosen | BlockKind::Refusal => {
            Part::Head
        }
        BlockKind::Call | BlockKind::Host | BlockKind::Report => Part::Head,
        BlockKind::Text => Part::Body,
    };
    let mut part = default_part;
    let mut offset = 0_usize;
    let mut started = false;
    let body_base = call_body_base(block, lines);
    for (row_idx, line) in lines.iter().enumerate() {
        let next_part = infer_part(block, line, part, row_idx);
        if next_part != part {
            part = next_part;
            offset = if part == Part::Body { body_base } else { 0 };
            started = false;
        }
        let body_str = line.text.get(line.chrome..).unwrap_or_default();
        if line.joins == Join::Added {
            out.push(RowMeta {
                block: block_index,
                part,
                start: offset,
                len: 0,
                atomic: false,
                expands: row_expands(expands, row_idx),
            });
            continue;
        }
        if started {
            offset = offset.saturating_add(match line.joins {
                Join::Break | Join::Space => 1,
                Join::Cut | Join::Added => 0,
            });
        }
        started = true;
        let start = offset;
        let len = restored_len(body_str);
        offset = offset.saturating_add(len);
        out.push(RowMeta {
            block: block_index,
            part,
            start,
            len,
            atomic: false,
            expands: row_expands(expands, row_idx),
        });
    }
}

fn row_expands(expands: &[PasteExpand], row_idx: usize) -> Vec<(usize, usize, String)> {
    if expands.is_empty() {
        return Vec::new();
    }
    expands
        .iter()
        .filter(|(r, _, _, _)| *r == row_idx)
        .map(|(_, a, b, s)| (*a, *b, s.clone()))
        .collect()
}

fn infer_part(block: &Block, line: &Line, current: Part, row_idx: usize) -> Part {
    if !matches!(block.kind, BlockKind::Call | BlockKind::Host) {
        return current;
    }
    if row_idx == 0 {
        return Part::Head;
    }
    let prefix = line.text.get(..line.chrome).unwrap_or_default();
    if current == Part::Head && (prefix.contains('│') || prefix.contains('⎿')) {
        if block.answer.is_some() && prefix.contains('⎿') && row_idx == 1 {
            return Part::Answer;
        }
        return Part::Body;
    }
    if current == Part::Answer && prefix.contains('│') {
        return Part::Body;
    }
    if !block.tail.is_empty() && line.text.contains(&block.tail) {
        return Part::Tail;
    }
    current
}

/// For a folded call block showing its last N lines of `block.body`, compute
/// the byte offset in `block.body` where the first shown body line starts.
/// Zero heap allocations.
fn call_body_base(block: &Block, lines: &[Line]) -> usize {
    if block.kind != BlockKind::Call || block.body.is_empty() {
        return 0;
    }
    let folded = lines
        .iter()
        .any(|l| l.joins == Join::Added && l.text.contains("earlier lines"));
    if !folded {
        return 0;
    }
    let body_trimmed = block.body.strip_suffix('\n').unwrap_or(&block.body);
    let mut count = 0_usize;
    let mut tail_len = 0_usize;
    for part in body_trimmed.rsplit('\n').take(crate::layout::OUTPUT_ROWS) {
        if count > 0 {
            tail_len = tail_len.saturating_add(1);
        }
        tail_len = tail_len.saturating_add(part.len());
        count = count.saturating_add(1);
    }
    body_trimmed.len().saturating_sub(tail_len)
}

fn push_text_meta(
    block_index: usize,
    block: &Block,
    lines: &[Line],
    start_at: &dyn Fn(usize) -> Option<usize>,
    has_starts: bool,
    out: &mut Vec<RowMeta>,
) {
    let total = block.body.trim_end().len();
    let base_len = out.len();
    let mut table_start: Option<usize> = None;
    for (idx, line) in lines.iter().enumerate() {
        let is_table = line.text.contains("──┼──") || line.text.contains(" │ ");
        let raw_start = start_at(idx).unwrap_or_else(|| {
            if idx == 0 {
                0
            } else {
                out.get(base_len.saturating_add(idx).saturating_sub(1))
                    .map_or(0, |m| m.start.saturating_add(m.len))
            }
        });
        let raw_next = start_at(idx.saturating_add(1)).unwrap_or(total);
        let len = raw_next.saturating_sub(raw_start);
        if is_table {
            let anchor = *table_start.get_or_insert(raw_start);
            out.push(RowMeta {
                block: block_index,
                part: Part::Body,
                start: anchor,
                len,
                atomic: true,
                expands: Vec::new(),
            });
        } else {
            table_start = None;
            let body_str = line.text.get(line.chrome..).unwrap_or_default();
            let eff_len = if has_starts {
                if block
                    .body
                    .get(raw_start..)
                    .is_some_and(|s| s.starts_with(body_str))
                {
                    body_str.len()
                } else {
                    len
                }
            } else {
                restored_len(body_str)
            };
            out.push(RowMeta {
                block: block_index,
                part: Part::Body,
                start: raw_start,
                len: eff_len,
                atomic: false,
                expands: Vec::new(),
            });
        }
    }
}

/// Convert a `(line, meta, cell)` screen position into a stable [`Place`].
pub fn row_to_place(line: &Line, meta: &RowMeta, cell: usize, measure: Measure) -> Place {
    if meta.atomic {
        return Place {
            block: meta.block,
            part: meta.part,
            offset: meta.start,
        };
    }
    let chrome_cells: usize = line
        .text
        .get(..line.chrome)
        .unwrap_or_default()
        .chars()
        .map(measure)
        .sum();
    let target = cell.saturating_sub(chrome_cells);
    let rest = line.text.get(line.chrome..).unwrap_or_default();
    let mut col = 0_usize;
    let mut byte = 0_usize;
    for (at, ch) in rest.char_indices() {
        let w = measure(ch);
        if col >= target {
            byte = at;
            break;
        }
        col = col.saturating_add(w);
        byte = at.saturating_add(ch.len_utf8());
    }
    // Map drawn byte offset proportionally inside meta.len when markdown stripped marks.
    let drawn_len = rest.len().max(1);
    let rel = if drawn_len == meta.len || meta.len == 0 {
        byte.min(meta.len)
    } else {
        byte.saturating_mul(meta.len) / drawn_len
    };
    Place {
        block: meta.block,
        part: meta.part,
        offset: meta.start.saturating_add(rel),
    }
}

/// Find the row index in `meta_at` (of length `len`) that holds `place`.
///
/// If `place.block` is gone, settles on the first row of the next surviving
/// block; if `place.offset` exceeds the part's length, settles on the part's
/// last row (`settleOff`).
pub fn locate_row_indexed<'a>(
    len: usize,
    meta_at: &dyn Fn(usize) -> Option<&'a RowMeta>,
    place: Place,
) -> Option<usize> {
    let mut best_in_part: Option<usize> = None;
    let mut first_in_block: Option<usize> = None;
    let mut next_block: Option<usize> = None;
    for idx in 0..len {
        let Some(meta) = meta_at(idx) else {
            continue;
        };
        if meta.block == place.block {
            first_in_block.get_or_insert(idx);
            if meta.part == place.part {
                let end = meta.start.saturating_add(meta.len);
                if meta.start <= place.offset
                    && (place.offset < end || (place.offset == end && meta.len == 0))
                {
                    return Some(idx);
                }
                if meta.start <= place.offset {
                    best_in_part = Some(idx);
                } else if best_in_part.is_none() {
                    return Some(idx);
                }
            }
        } else if meta.block > place.block {
            next_block.get_or_insert(idx);
            break;
        }
    }
    best_in_part.or(first_in_block).or(next_block)
}

/// Convert `place` back to `(row_index, cell)` at the current layout width.
pub fn place_to_spot_indexed<'a>(
    len: usize,
    row_at: &dyn Fn(usize) -> Option<&'a Line>,
    meta_at: &dyn Fn(usize) -> Option<&'a RowMeta>,
    place: Place,
    measure: Measure,
) -> Option<(usize, usize)> {
    let row = locate_row_indexed(len, meta_at, place)?;
    let line = row_at(row)?;
    let meta = meta_at(row)?;
    let chrome_cells: usize = line
        .text
        .get(..line.chrome)
        .unwrap_or_default()
        .chars()
        .map(measure)
        .sum();
    if meta.block != place.block || meta.part != place.part || meta.atomic {
        return Some((row, chrome_cells));
    }
    let rest = line.text.get(line.chrome..).unwrap_or_default();
    let rel = place.offset.saturating_sub(meta.start);
    let target_byte = if meta.len == 0 {
        0
    } else if meta.len == rest.len() {
        rel.min(rest.len())
    } else {
        (rel.saturating_mul(rest.len()) / meta.len).min(rest.len())
    };
    let mut cell = chrome_cells;
    for (at, ch) in rest.char_indices() {
        if at >= target_byte {
            break;
        }
        cell = cell.saturating_add(measure(ch));
    }
    Some((row, cell))
}

#[cfg(test)]
mod tests;
