//! The mouse: when it is reported, and what a press means.
use super::{Present, Size, Step};
use crate::inline::Inline;
use crate::terminal::{MOUSE_OFF, MOUSE_ON};
use std::io::{self, Write};
use writfold_harness_view::{picker::Key as PickKey, scene::Scene};

impl Present {
    /// A press on a row of the screen: an agent row focuses, opens or
    /// returns. Only where a screen row names a row of the region: always
    /// on an opened agent's screen, whose chrome is fixed at the bottom,
    /// and inline once what was written fills the screen.
    pub(super) fn click<W: Write>(
        &mut self,
        row: u16,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        if let Some(step) = self.click_choice(row, screen, scene) {
            return Ok(step);
        }
        let hit = if self.pager.is_some() {
            // The chrome is fixed at the bottom of the alternate screen.
            usize::from(row)
                .checked_sub(size.height.saturating_sub(self.hits.len()))
                .and_then(|at| self.hits.get(at).copied().flatten())
        } else {
            // Inline: the agent rows are the region's last rows.
            let first = screen.region_len().saturating_sub(self.hits.len());
            screen
                .region_row(usize::from(row))
                .and_then(|at| at.checked_sub(first))
                .and_then(|at| self.hits.get(at).copied().flatten())
        };
        let Some(agent) = hit else {
            return Ok(Step::Continue);
        };
        let was = self.picker.mode;
        self.picker.key(PickKey::Click(agent), &Self::roster(scene));
        self.crossed(was, screen)?;
        self.shared.moved(self.picker.mode);
        Ok(Step::Continue)
    }

    /// Mouse reporting follows the agent rows: on while they show.
    pub(super) fn mouse<W: Write>(&mut self, want: bool, screen: &mut Inline<W>) -> io::Result<()> {
        if want == self.mouse {
            return Ok(());
        }
        self.mouse = want;
        screen.raw(if want { MOUSE_ON } else { MOUSE_OFF })
    }
}
