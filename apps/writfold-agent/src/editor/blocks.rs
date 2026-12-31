//! A long paste as one word (#1464): a range of the draft's one text, with a
//! number. Folding changes how the range is drawn and where the cursor may
//! stand, never the text, so what moves the cursor and what folds are given
//! the ranges and not the text. The arithmetic is [`super::spans`].
use super::spans::{self, Place};
use writfold_harness::event::PasteBlock;
use writfold_harness_view::inert;

/// A paste that folded when it came.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Block {
    pub from: usize,
    pub to: usize,
    /// Its number in the session, never given twice.
    pub number: usize,
    pub folded: bool,
    /// The facts of its text, kept in step while it is unfolded.
    pub lines: usize,
    pub characters: usize,
    /// It holds a character that is not drawn as itself.
    pub unseen: bool,
    /// The operator edited inside it while unfolded (#1465).
    pub edited: bool,
    /// It matched a secret pattern when pasted (#1468).
    pub secret: bool,
}

impl Block {
    /// Whether the word carries `! ` (unseen characters or a possible secret).
    pub fn marked(&self) -> bool {
        self.unseen || self.secret
    }

    /// What it counts, as its word says it: `8` `lines`, `14,652`
    /// `characters`.
    pub fn counted(&self) -> (String, &'static str) {
        match self.lines {
            0 | 1 => (grouped(self.characters), "characters"),
            lines => (grouped(lines), "lines"),
        }
    }

    /// The cells of its word where the terminal is wide enough for all of
    /// it: `paste 1 · 8 lines` with a cell on each side, and `! ` before a
    /// paste with a character that is not drawn or a possible secret.
    fn cells(&self) -> usize {
        let (count, unit) = self.counted();
        let edited = if self.edited { " . edited" } else { "" };
        let words = format!("paste {} . {count} {unit}{edited}", self.number);
        let mark = if self.marked() { 2 } else { 0 };
        words.chars().count().saturating_add(mark).saturating_add(2)
    }

    fn range(&self) -> (usize, usize) {
        (self.from, self.to)
    }

    /// Count `text`, which is this block's.
    pub fn count(&mut self, text: &str) {
        let ends = text.matches('\n').count();
        let open = !text.is_empty() && !text.ends_with('\n');
        self.lines = ends.saturating_add(usize::from(open));
        self.characters = text.chars().count();
        self.unseen = inert::counted(text).any();
    }
}

/// A folded block as the loop draws it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Folded {
    pub block: Block,
    /// The cursor is on it.
    pub on: bool,
}

/// 14652 as `14,652`.
fn grouped(count: usize) -> String {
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

/// What of a draft's pastes the screen needs.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Pastes {
    pub folded: Vec<Folded>,
    /// Unfolded blocks shown in place with a gutter and line numbers (#1465).
    pub unfolded: Vec<Block>,
    /// The cursor is on a paste (false) or in an unfolded one (true).
    pub at: Option<bool>,
    /// 1-based `(line, total_lines)` while cursor is inside an unfolded block (#1465).
    pub paste_line: Option<(usize, usize)>,
    /// What Enter would send begins with a paste.
    pub leads: bool,
}

/// The blocks of a draft, in order and apart.
#[derive(Debug, Default)]
pub struct Blocks {
    pub list: Vec<Block>,
    /// The cursor is on the folded block it begins.
    pub on: bool,
    /// The last number given.
    pub given: usize,
}

impl Blocks {
    fn folded(&self) -> impl Iterator<Item = &Block> {
        self.list.iter().filter(|block| block.folded)
    }

    /// The folded ranges, for the keys: each is one thing to them.
    pub fn ranges(&self) -> impl Iterator<Item = (usize, usize)> {
        self.folded().map(Block::range)
    }

    pub fn starting(&self, at: usize) -> Option<Block> {
        self.folded().find(|block| block.from == at).copied()
    }

    pub fn ending(&self, at: usize) -> Option<Block> {
        self.folded().find(|block| block.to == at).copied()
    }

    /// What stands in `row`, which begins at byte `start`: where each thing
    /// is in it, and the cells it takes. A character takes one, and a folded
    /// paste what its word does, not what it holds (#1511).
    pub fn across<'a>(
        &'a self,
        row: &'a str,
        start: usize,
    ) -> impl Iterator<Item = (usize, usize)> + 'a {
        let mut past = 0;
        row.char_indices().filter_map(move |(at, _)| {
            let byte = start.saturating_add(at);
            if byte < past {
                return None;
            }
            let block = self.starting(byte);
            past = block.map_or(past, |block| block.to);
            Some((at, block.map_or(1, |block| block.cells())))
        })
    }

    /// The block the cursor is on.
    pub fn held(&self, cursor: usize) -> Option<Block> {
        self.starting(cursor).filter(|_| self.on)
    }

    /// The unfolded block the cursor touches: the one it is inside before
    /// one it only ends.
    fn open(&self, cursor: usize) -> Option<usize> {
        let touches = |end: bool| {
            self.list.iter().position(|block| {
                !block.folded
                    && block.from <= cursor
                    && (cursor < block.to || end && cursor == block.to)
            })
        };
        touches(false).or_else(|| touches(true))
    }

    /// The unfolded block the cursor is in; at its very end it is after it.
    fn within(&self, cursor: usize) -> Option<usize> {
        (self.list.iter()).position(|b| !b.folded && b.from <= cursor && cursor < b.to)
    }

    pub fn inside(&self, cursor: usize) -> bool {
        (self.list.iter()).any(|b| !b.folded && b.from < cursor && cursor < b.to)
    }

    /// Where a move that would end at `to` leaves the cursor.
    pub fn go(&mut self, to: usize, cursor: &mut usize) {
        (*cursor, self.on) = (to, false);
        let on = self
            .folded()
            .find(|b| spans::settle(to, b.range()) == Place::On);
        if let Some(from) = on.map(|block| block.from) {
            (*cursor, self.on) = (from, true);
        }
    }

    /// The cursor is on the block that begins at `from`.
    pub fn take_up(&mut self, from: usize, cursor: &mut usize) {
        (*cursor, self.on) = (from, true);
    }

    /// Off a block the cursor is on, to after it.
    pub fn leave(&mut self, cursor: &mut usize) {
        if let Some(block) = self.held(*cursor) {
            *cursor = block.to;
        }
        self.on = false;
    }

    /// The range a key that would delete `taken` deletes.
    pub fn widen(&self, taken: (usize, usize)) -> (usize, usize) {
        (self.folded()).fold(taken, |taken, block| spans::widen(taken, block.range()))
    }

    /// Mark any unfolded block whose interior `edit` touched as `edited` (#1465).
    pub fn mark_edited(&mut self, (start, end, _): (usize, usize, usize)) {
        for block in &mut self.list {
            if block.folded {
                continue;
            }
            let deleted_inside = start < end && start < block.to && end > block.from;
            let inserted_inside = start == end && start > block.from && start < block.to;
            if deleted_inside || inserted_inside {
                block.edited = true;
            }
        }
    }

    /// Mark the block numbered `number` as potentially holding a secret (#1468).
    pub fn set_secret(&mut self, number: usize) {
        if let Some(block) = self.list.iter_mut().find(|b| b.number == number) {
            block.secret = true;
        }
    }

    /// Export all blocks (folded or unfolded) relative to `cut` for prompt submit (#1466).
    pub fn export(&self, cut: usize) -> Vec<PasteBlock> {
        self.list
            .iter()
            .filter(|b| b.from >= cut && b.from < b.to)
            .map(|b| PasteBlock {
                from: b.from.saturating_sub(cut),
                to: b.to.saturating_sub(cut),
                number: b.number,
                edited: b.edited,
            })
            .collect()
    }

    /// Restore persisted paste blocks folded from a rewind or take-back (#1466).
    pub fn restore(&mut self, text: &str, blocks: &[PasteBlock]) {
        for &pb in blocks {
            let Some(slice) = text.get(pb.from..pb.to).filter(|s| !s.is_empty()) else {
                continue;
            };
            let mut block = Block {
                from: pb.from,
                to: pb.to,
                number: pb.number,
                folded: true,
                lines: 0,
                characters: 0,
                unseen: false,
                edited: pb.edited,
                secret: false,
            };
            block.count(slice);
            self.given = self.given.max(pb.number);
            self.add(block);
        }
    }

    /// `edit` happened to the text.
    pub fn moved(&mut self, edit: (usize, usize, usize)) {
        self.on = false;
        self.list.retain_mut(|block| {
            let Some(range) = spans::moved(block.range(), edit) else {
                return false;
            };
            (block.from, block.to) = range;
            true
        });
    }

    /// Add a block, in its place.
    pub fn add(&mut self, block: Block) {
        let at = self.list.partition_point(|b| b.from < block.from);
        self.list.insert(at, block);
    }

    /// A number no block has had.
    pub fn number(&mut self) -> usize {
        self.given = self.given.saturating_add(1);
        self.given
    }

    /// `tab`: unfold the paste the cursor is on, or fold the one it is in
    /// and stand after it. False where it is at none.
    pub fn tab(&mut self, cursor: &mut usize) -> bool {
        if let Some(held) = self.held(*cursor) {
            if let Some(block) = self.list.iter_mut().find(|b| b.from == held.from) {
                block.folded = false;
            }
            self.on = false;
            return true;
        }
        self.fold(cursor)
    }

    fn fold(&mut self, cursor: &mut usize) -> bool {
        let Some(block) = self.open(*cursor).and_then(|at| self.list.get_mut(at)) else {
            return false;
        };
        block.folded = true;
        *cursor = block.to;
        true
    }

    /// `esc`: the nearest thing closes first.
    pub fn esc(&mut self, cursor: &mut usize) -> bool {
        if self.held(*cursor).is_some() {
            self.leave(cursor);
            return true;
        }
        self.within(*cursor).is_some() && self.fold(cursor)
    }

    pub fn shown(&self, cursor: usize) -> Pastes {
        let held = self.held(cursor);
        let unfolded: Vec<Block> = self.list.iter().filter(|b| !b.folded).copied().collect();
        Pastes {
            folded: (self.folded())
                .map(|&block| Folded {
                    block,
                    on: held == Some(block),
                })
                .collect(),
            unfolded,
            at: match held {
                Some(_) => Some(false),
                None => self.within(cursor).map(|_| true),
            },
            paste_line: None,
            leads: false,
        }
    }

    /// Compute 1-based `(line, total_lines)` when `cursor` lies inside an unfolded block.
    pub fn cursor_line(&self, text: &str, cursor: usize) -> Option<(usize, usize)> {
        let idx = self.within(cursor)?;
        let block = self.list.get(idx)?;
        let before = text.get(block.from..cursor)?;
        let line = before.matches('\n').count().saturating_add(1);
        Some((line, block.lines.max(1)))
    }
}
