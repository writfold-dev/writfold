//! Keeping a block's rows while the block and the width are unchanged.
use crate::{
    layout::{self, Room},
    line::Line,
    scene::Block,
};

#[derive(Debug)]
struct Kept {
    rev: u32,
    width: usize,
    lines: Vec<Line>,
}

/// One slot per block, by its index in the scene.
#[derive(Debug, Default)]
pub struct LineCache {
    kept: Vec<Option<Kept>>,
    /// How often a block was laid out: the work a frame did.
    pub laid_out: u64,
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
        let fresh = slot
            .as_ref()
            .is_some_and(|kept| kept.rev == block.rev && kept.width == room.width);
        if !fresh {
            self.laid_out = self.laid_out.saturating_add(1);
            *slot = Some(Kept {
                rev: block.rev,
                width: room.width,
                lines: layout::lines(block, room),
            });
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
