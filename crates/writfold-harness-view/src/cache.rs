//! Keeping a block's rows while the block and the width are unchanged.
//!
//! A streaming text block changes on every token. Its text only grows, so
//! its rows are kept with their byte offsets and only the tail is laid out
//! again: from the row its last word starts on, or the last one before it
//! where markdown can be taken up again ([`markdown::Resume`]). The cost of a token is
//! the last rows, not the whole answer.
use crate::cells::Room;
use crate::{
    colour::Cursor,
    layout::{self},
    line::{Line, Tone},
    markdown::{self, Resume, Row},
    place::{self, RowMeta},
    scene::{Block, BlockKind},
};

/// A text block's laid text, and for each row where it starts and how to
/// go on from there, for laying out only the tail when more text arrives.
#[derive(Debug)]
struct Text {
    laid: String,
    starts: Vec<(usize, Option<Resume>)>,
}

#[derive(Debug)]
struct Kept {
    rev: u32,
    width: usize,
    lines: Vec<Line>,
    meta: Vec<RowMeta>,
    expands: Vec<crate::paste_view::PasteExpand>,
    text: Option<Text>,
    /// Where the colours of each row got to, and which colours they were.
    coloured: (usize, Vec<Cursor>),
}

/// One slot per block, by its index in the scene.
#[derive(Debug, Default)]
pub struct LineCache {
    kept: Vec<Option<Kept>>,
    /// How often a block was laid out: the work a frame did.
    pub laid_out: u64,
    /// Bytes of a text block's answer wrapped, whole or as a tail. A
    /// call's layout reads only its last rows, so it adds nothing here.
    pub wrapped_bytes: u64,
}

/// A whole text's rows: at least one, which has the block's bullet.
pub(crate) fn text_rows(body: &str, ended: bool, room: Room) -> Vec<Row> {
    let room = layout::text_room(room);
    let mut rows = markdown::rows(body, Resume::default(), true, ended, room);
    if rows.is_empty() {
        rows.push(Row {
            start: 0,
            line: Line::new(Tone::Plain, ""),
            resume: Some(Resume::default()),
        });
    }
    rows
}

/// Lay a text block out from scratch.
fn whole(body: &str, ended: bool, room: Room) -> (Vec<Line>, Text) {
    let rows = text_rows(body, ended, room);
    let lines = (rows.iter().enumerate())
        .map(|(index, row)| layout::text_line(index, &row.line))
        .collect();
    let text = Text {
        laid: body.to_owned(),
        starts: rows.iter().map(|row| (row.start, row.resume)).collect(),
    };
    (lines, text)
}

/// Lay out again only the tail of a text that grew or ended: keep every row
/// before the last one that starts no later than the old text's last word
/// and that can be gone on from. `None` when `body` does not extend what
/// was laid, or no row but the first is kept, so it is laid out whole.
fn tail(kept: &mut Kept, body: &str, ended: bool, room: Room) -> Option<u64> {
    let text = kept.text.as_mut()?;
    if !body.starts_with(text.laid.as_str()) {
        return None;
    }
    let cut = (text.laid.rfind([' ', '\n'])).map_or(0, |at| at.saturating_add(1));
    let below = text.starts.partition_point(|(start, _)| *start <= cut);
    let (from_row, (from, resume)) = (text.starts.iter().enumerate().take(below))
        .rev()
        .find_map(|(at, (start, resume))| Some((at, (*start, (*resume)?))))
        .filter(|(at, _)| *at > 0)?;
    let rest = body.get(from..)?;
    kept.lines.truncate(from_row);
    kept.coloured.1.truncate(from_row);
    text.starts.truncate(from_row);
    let above = kept.lines.last();
    let blank = above.is_none_or(|line| line.text.trim().is_empty());
    let rows = markdown::rows(rest, resume, blank, ended, layout::text_room(room));
    for (offset, row) in rows.into_iter().enumerate() {
        let index = from_row.saturating_add(offset);
        kept.lines.push(layout::text_line(index, &row.line));
        text.starts
            .push((from.saturating_add(row.start), row.resume));
    }
    text.laid.clear();
    text.laid.push_str(body);
    Some(u64::try_from(rest.len()).unwrap_or(u64::MAX))
}

impl LineCache {
    /// The rows of the block at `index`, laid out only when its `rev` or
    /// the width changed since they were last asked for.
    pub fn rows(&mut self, index: usize, block: &Block, room: Room) -> &[Line] {
        self.ensure(index, block, room, false);
        self.kept
            .get(index)
            .and_then(Option::as_ref)
            .map_or(&[], |kept| kept.lines.as_slice())
    }

    /// Ensure `index` is laid out and push its [`RowMeta`] directly into `out`
    /// without allocating a per-block `Vec<RowMeta>` (zero extra allocs on
    /// 5,000-block width resizes, #1798).
    pub fn rows_push_meta(
        &mut self,
        index: usize,
        block: &Block,
        room: Room,
        out: &mut Vec<RowMeta>,
    ) -> &[Line] {
        self.ensure(index, block, room, false);
        let Some(kept) = self.kept.get(index).and_then(Option::as_ref) else {
            return &[];
        };
        let starts = kept.text.as_ref().map(|t| t.starts.as_slice());
        place::push_meta_with_starts(
            index,
            block,
            &kept.lines,
            &|i| starts.and_then(|s| s.get(i).map(|(o, _)| *o)),
            starts.is_some(),
            &kept.expands,
            out,
        );
        kept.lines.as_slice()
    }

    /// Ensure an open block has both `lines` and `meta` cached for indexed lookup.
    pub fn rows_cached_meta(&mut self, index: usize, block: &Block, room: Room) -> &[Line] {
        self.ensure(index, block, room, true);
        self.kept
            .get(index)
            .and_then(Option::as_ref)
            .map_or(&[], |kept| kept.lines.as_slice())
    }

    fn ensure(&mut self, index: usize, block: &Block, room: Room, cache_meta: bool) {
        if self.kept.len() <= index {
            self.kept.resize_with(index.saturating_add(1), || None);
        }
        let Some(slot) = self.kept.get_mut(index) else {
            return;
        };
        let same_width = slot.as_ref().is_some_and(|kept| kept.width == room.width);
        let fresh = same_width && slot.as_ref().is_some_and(|kept| kept.rev == block.rev);
        if !fresh {
            self.laid_out = self.laid_out.saturating_add(1);
            let text = block.kind == BlockKind::Text;
            let body = block.body.trim_end();
            let grown = match slot.as_mut() {
                Some(kept) if text && same_width => tail(kept, body, !block.open, room),
                _ => None,
            };
            let bytes = match (grown, slot.as_mut()) {
                (Some(bytes), Some(kept)) => {
                    kept.rev = block.rev;
                    kept.meta.clear();
                    bytes
                }
                _ => {
                    let (lines, expands, laid) = if text {
                        let (lines, laid) = whole(body, !block.open, room);
                        (lines, Vec::new(), Some(laid))
                    } else {
                        let (lines, expands) = layout::lines_with_expands(block, room);
                        (lines, expands, None)
                    };
                    *slot = Some(Kept {
                        rev: block.rev,
                        width: room.width,
                        lines,
                        meta: Vec::new(),
                        expands,
                        text: laid,
                        coloured: (block.colour.version(), Vec::new()),
                    });
                    if text {
                        u64::try_from(body.len()).unwrap_or(u64::MAX)
                    } else {
                        0
                    }
                }
            };
            self.wrapped_bytes = self.wrapped_bytes.saturating_add(bytes);
            if let Some(kept) = slot.as_mut() {
                let (seen, after) = &mut kept.coloured;
                if let Some(at) = block.colour.changed_from(*seen) {
                    let above = kept.text.as_ref().map_or(0, |text| {
                        text.starts.partition_point(|(start, _)| *start < at)
                    });
                    after.truncate(above);
                }
                *seen = block.colour.version();
                block
                    .colour
                    .apply_new(&mut kept.lines, &mut kept.coloured.1);
            }
        }
        if cache_meta
            && let Some(kept) = slot.as_mut()
            && kept.meta.len() != kept.lines.len()
        {
            kept.meta.clear();
            let starts = kept.text.as_ref().map(|t| t.starts.as_slice());
            place::push_meta_with_starts(
                index,
                block,
                &kept.lines,
                &|i| starts.and_then(|s| s.get(i).map(|(o, _)| *o)),
                starts.is_some(),
                &kept.expands,
                &mut kept.meta,
            );
        }
    }

    /// Look up one already-cached row of `block` without cloning (#1800).
    pub fn cached_row(&self, block: usize, row: usize) -> Option<&Line> {
        self.kept.get(block)?.as_ref()?.lines.get(row)
    }

    /// Look up one already-cached [`RowMeta`] of `block` without cloning (#1798).
    pub fn cached_meta(&self, block: usize, row: usize) -> Option<&RowMeta> {
        self.kept.get(block)?.as_ref()?.meta.get(row)
    }

    /// Forget a committed block's rows: they are in the scrollback now.
    pub fn forget(&mut self, index: usize) {
        if let Some(slot) = self.kept.get_mut(index) {
            *slot = None;
        }
    }
}

#[cfg(test)]
mod tests;
