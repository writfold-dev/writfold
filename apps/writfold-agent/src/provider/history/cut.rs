//! Weighing and cutting one agent's conversation (#457, #854, #1588):
//! keeping the newest items within `room` (and never fewer than the unsent
//! tail since the last response), planning with the proved
//! `native::compact::plan`, and leaving the cut marker, summary, and prompts.
use super::{Item, One, SUMMARY};
use writfold_core::{native::compact, packet};
use writfold_harness::event::{Cut, Weight};

impl One {
    pub(super) fn kinds(&self) -> Vec<compact::Item> {
        self.items.iter().map(Item::kind).collect()
    }

    pub(super) fn dropped(&self, keep: usize) -> &[Item] {
        let kinds = self.kinds();
        let at = compact::cut_at(&kinds, keep);
        self.items.get(..at).unwrap_or_default()
    }

    pub(super) fn weigh(
        &self,
        room: usize,
        context_room: Option<usize>,
        image_tokens: u64,
    ) -> Weight {
        let sizes: Vec<usize> = self
            .items
            .iter()
            .rev()
            .map(|item| item.size_with(image_tokens))
            .collect();
        let keep = packet::cut(&sizes, room).max(1).max(self.unsent);
        let kinds = self.kinds();
        let at = compact::cut_at(&kinds, keep);
        let (dropped_slice, kept_slice) = self.items.split_at(at);
        let dropped = dropped_slice.iter().filter(|item| item.goes()).count();
        let dropped_chars: usize = dropped_slice
            .iter()
            .filter(|item| item.goes())
            .map(|item| item.size_with(image_tokens))
            .sum();
        let room_left = context_room.map(|budget| {
            let left = left_by(dropped_slice, None, false);
            let stay: usize = kept_slice
                .iter()
                .chain(left.iter())
                .map(|item| item.size_with(image_tokens))
                .sum();
            budget.saturating_sub(stay)
        });
        Weight {
            dropped,
            keep,
            dropped_chars,
            room_left,
        }
    }

    pub(super) fn cut(
        &mut self,
        keep: usize,
        (owed, room): (usize, usize),
        summary: Option<&str>,
        inside: bool,
        image_tokens: u64,
    ) -> Cut {
        let keep = keep.max(self.unsent);
        let kinds = self.kinds();
        let at = compact::cut_at(&kinds, keep);
        let (dropped, kept) = self.items.split_at(at);
        let mut left = left_by(dropped, summary, inside);
        let prompts = (left.iter())
            .filter(|item| matches!(item, Item::Prompt(_)))
            .count();
        let stay: usize = kept
            .iter()
            .chain(left.iter())
            .map(|item| item.size_with(image_tokens))
            .sum();
        match compact::plan(&kinds, keep, owed, room.saturating_sub(stay)) {
            compact::Plan::Open => Cut::Open,
            compact::Plan::Tiny => Cut::Tiny,
            compact::Plan::Parted => Cut::Parted,
            compact::Plan::Cut(n) => {
                left.extend(self.items.split_off(n));
                let kept = left.len();
                self.items = left;
                self.kept.clear();
                Cut::Done {
                    dropped: n.saturating_sub(prompts),
                    kept,
                    prompts,
                }
            }
        }
    }
}

/// What stands in place of `dropped`: the marker, the summary (this one,
/// else an earlier one) and the operator's prompts, unchanged.
fn left_by(dropped: &[Item], summary: Option<&str>, inside: bool) -> Vec<Item> {
    let gone = dropped.iter().filter(|item| item.goes()).count();
    let marker = if inside {
        format!(
            "[context cut inside a turn] {gone} earlier items were dropped. The operator's prompts follow unchanged. The turn goes on: continue from what follows. Anything else you need from before the cut, read again."
        )
    } else {
        format!(
            "[context cut] {gone} earlier items were dropped. The operator's earlier prompts follow unchanged; anything else you need from before the cut, read again."
        )
    };
    let mut left = vec![Item::Left(marker)];
    match summary {
        Some(text) => left.push(Item::Left(format!("{SUMMARY}\n{text}"))),
        None => left.extend(
            (dropped.iter())
                .filter(|item| matches!(item, Item::Left(text) if text.starts_with(SUMMARY)))
                .cloned(),
        ),
    }
    let prompts = dropped.iter().filter(|i| matches!(i, Item::Prompt(_)));
    left.extend(prompts.cloned());
    left
}
