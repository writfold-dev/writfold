//! Scroll-anchor and selection survival across terminal width changes (#1798,
//! RFC `2026-12-27-a-place-in-the-transcript`).
use super::Full;
use crate::select::{Selection, Spot, Unit};
use writfold_harness_view::cells::Measure;
use writfold_harness_view::line::Line;
use writfold_harness_view::place::{self, Place, RowMeta};

/// Saved viewport and selection places captured before a width resize.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SavedPlace {
    /// `None` means the viewport was following the end (`held == None`).
    pub top: Option<Place>,
    /// Active selection endpoints and unit, plus the selected prefix for `keepSel`.
    pub selection: Option<(Place, Place, Unit)>,
}

impl Full {
    /// Look up [`RowMeta`] at transcript row `index`.
    pub(super) fn meta<'a, 'b: 'a>(
        &'a self,
        index: usize,
        open_meta: &'b dyn Fn(usize) -> Option<&'b RowMeta>,
    ) -> Option<&'a RowMeta> {
        match index.checked_sub(self.kept_meta.len()) {
            None => self.kept_meta.get(index),
            Some(open) => open_meta(open),
        }
    }

    /// The [`Place`] at the top of the viewport when scrolled up, or `None`
    /// when following the end (#1798).
    pub fn top_place<'b>(
        &self,
        open_meta: &'b dyn Fn(usize) -> Option<&'b RowMeta>,
    ) -> Option<Place> {
        self.held?;
        let top = self.top();
        let total = self.total();
        for idx in top..total {
            if let Some(m) = self.meta(idx, open_meta) {
                return Some(Place {
                    block: m.block,
                    part: m.part,
                    offset: m.start,
                });
            }
        }
        None
    }

    /// Capture both the scroll anchor and any active selection before a width
    /// resize drops the laid rows (#1798).
    pub fn capture_for_resize<'b>(
        &self,
        measure: Measure,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
        open_meta: &'b dyn Fn(usize) -> Option<&'b RowMeta>,
    ) -> SavedPlace {
        let top = self.top_place(open_meta);
        let selection = self.selection.and_then(|sel| {
            let (first, last) = sel.span();
            let from_line = self.row(first.row, open_at)?;
            let from_meta = self.meta(first.row, open_meta)?;
            let to_line = self.row(last.row, open_at)?;
            let to_meta = self.meta(last.row, open_meta)?;
            Some((
                place::row_to_place(from_line, from_meta, first.cell, measure),
                place::row_to_place(to_line, to_meta, last.cell, measure),
                sel.unit(),
            ))
        });
        SavedPlace { top, selection }
    }

    /// Forget laid rows for a width change while remembering `saved` so the
    /// next frame resolves the scroll anchor and selection at the new width.
    pub fn clear_keeping_place(&mut self, saved: SavedPlace) {
        self.clear();
        self.saved = Some(saved);
    }

    /// Resolve any pending [`SavedPlace`] against the newly laid rows at the
    /// new terminal width (#1798). Returns `true` if a selection had to be
    /// dropped because its block was gone.
    pub fn resolve_saved_place<'b>(
        &mut self,
        measure: Measure,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
        open_meta: &'b dyn Fn(usize) -> Option<&'b RowMeta>,
    ) -> bool {
        let Some(saved) = self.saved.take() else {
            return false;
        };
        let total = self.total();
        if let Some(top_place) = saved.top
            && let Some(row) =
                place::locate_row_indexed(total, &|i| self.meta(i, open_meta), top_place)
        {
            let clamped = row.min(self.last_top());
            self.held = (clamped < self.last_top()).then_some((clamped, total));
        }
        let mut dropped = false;
        if let Some((from, to, unit)) = saved.selection {
            let f = place::place_to_spot_indexed(
                total,
                &|i| self.row(i, open_at),
                &|i| self.meta(i, open_meta),
                from,
                measure,
            );
            let t = place::place_to_spot_indexed(
                total,
                &|i| self.row(i, open_at),
                &|i| self.meta(i, open_meta),
                to,
                measure,
            );
            if let (Some((fr, fc)), Some((tr, tc))) = (f, t) {
                let same_from = self
                    .meta(fr, open_meta)
                    .is_some_and(|m| m.block == from.block);
                let same_to = self
                    .meta(tr, open_meta)
                    .is_some_and(|m| m.block == to.block);
                if same_from && same_to {
                    self.selection = Some(Selection::from_spots(
                        Spot { row: fr, cell: fc },
                        Spot { row: tr, cell: tc },
                        unit,
                    ));
                } else {
                    dropped = true;
                }
            } else {
                dropped = true;
            }
        }
        dropped
    }
}
