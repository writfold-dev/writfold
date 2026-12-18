//! Keeping a block's rows while the block and the width are unchanged.
//!
//! A streaming text block changes on every token. Its text only grows, so
//! its rows are kept with their byte offsets and only the tail is wrapped
//! again: from the row its last word starts on (wrapping is greedy, so a
//! row start is a fresh state, [`layout::spans`]). The cost of a token is
//! the last rows, not the whole answer.
use crate::{
    layout::{self, Room},
    line::Line,
    scene::{Block, BlockKind},
};

/// A text block's laid text and its rows' starts, for wrapping only the
/// tail when more text arrives.
#[derive(Debug)]
struct Text {
    laid: String,
    starts: Vec<usize>,
}

#[derive(Debug)]
struct Kept {
    rev: u32,
    width: usize,
    lines: Vec<Line>,
    text: Option<Text>,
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

/// Lay a text block out from scratch.
fn whole(body: &str, room: Room) -> (Vec<Line>, Text) {
    let spans = layout::spans(body, layout::text_width(room), room.measure);
    let lines = (spans.iter().enumerate())
        .map(|(index, (_, row))| layout::text_line(index, row))
        .collect();
    let starts = spans.into_iter().map(|(start, _)| start).collect();
    let text = Text {
        laid: body.to_owned(),
        starts,
    };
    (lines, text)
}

/// Wrap again only the tail of a text that grew: keep every row before
/// the one the old text's last word starts on. `None` when `body` does
/// not extend what was laid, so the block must be laid out whole.
fn tail(kept: &mut Kept, body: &str, room: Room) -> Option<u64> {
    let text = kept.text.as_mut()?;
    if !body.starts_with(text.laid.as_str()) {
        return None;
    }
    let cut = text
        .laid
        .rfind([' ', '\n'])
        .map_or(0, |at| at.saturating_add(1));
    let from_row = (text.starts.partition_point(|start| *start <= cut)).saturating_sub(1);
    let from = text.starts.get(from_row).copied().unwrap_or(0);
    let rest = body.get(from..)?;
    let spans = layout::spans(rest, layout::text_width(room), room.measure);
    kept.lines.truncate(from_row);
    text.starts.truncate(from_row);
    for (offset, (start, row)) in spans.into_iter().enumerate() {
        let index = from_row.saturating_add(offset);
        kept.lines.push(layout::text_line(index, &row));
        text.starts.push(from.saturating_add(start));
    }
    text.laid.clear();
    text.laid.push_str(body);
    Some(u64::try_from(rest.len()).unwrap_or(u64::MAX))
}

impl LineCache {
    /// The rows of the block at `index`, laid out only when its `rev` or
    /// the width changed since they were last asked for.
    pub fn rows(&mut self, index: usize, block: &Block, room: Room) -> &[Line] {
        if self.kept.len() <= index {
            self.kept.resize_with(index.saturating_add(1), || None);
        }
        let Some(slot) = self.kept.get_mut(index) else {
            return &[];
        };
        let same_width = slot.as_ref().is_some_and(|kept| kept.width == room.width);
        let fresh = same_width && slot.as_ref().is_some_and(|kept| kept.rev == block.rev);
        if !fresh {
            self.laid_out = self.laid_out.saturating_add(1);
            let text = block.kind == BlockKind::Text;
            let body = block.body.trim_end();
            let grown = match slot.as_mut() {
                Some(kept) if text && same_width => tail(kept, body, room),
                _ => None,
            };
            let bytes = match (grown, slot.as_mut()) {
                (Some(bytes), Some(kept)) => {
                    kept.rev = block.rev;
                    bytes
                }
                _ => {
                    let (lines, laid) = if text {
                        let (lines, laid) = whole(body, room);
                        (lines, Some(laid))
                    } else {
                        (layout::lines(block, room), None)
                    };
                    *slot = Some(Kept {
                        rev: block.rev,
                        width: room.width,
                        lines,
                        text: laid,
                    });
                    if text {
                        u64::try_from(body.len()).unwrap_or(u64::MAX)
                    } else {
                        0
                    }
                }
            };
            self.wrapped_bytes = self.wrapped_bytes.saturating_add(bytes);
        }
        slot.as_ref().map_or(&[], |kept| kept.lines.as_slice())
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
