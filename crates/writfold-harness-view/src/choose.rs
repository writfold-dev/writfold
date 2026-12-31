//! Pure checkbox list view and reducer for `writfold-agent choose` (#1155,
//! RFC `docs/rfcs/2026-12-23-one-install.md`, frames `docs/design/install.md`).
//!
//! Draws one list of optional items with a filled tab title, lead, optional
//! note, `▸` focus indicator, `[x]` ticks in `Tone::Accent`, a fixed-height
//! `--does` explanation block under the list, and a dynamic footer row.
//! Every row starts unticked; no option pre-ticks a row (L5).
mod paint;

use crate::cells::Room;
use crate::line::Line;

/// How long after the first paint keys are ignored, matching decision boxes (#970).
pub const ARM_MS: u64 = 300;
/// Maximum `--does` detail lines accepted per row.
pub const MAX_DOES_PER_ROW: usize = 3;
/// Minimum terminal width required to draw the list.
pub const MIN_COLS: usize = 40;
/// Minimum fixed height (in rows) of the `--does` block under the list.
pub const MIN_DOES_ROWS: usize = 3;

/// One `--does` explanation row for a list item (e.g. `runs`, `writes`, `adds`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Does {
    pub label: String,
    pub text: String,
}

/// One selectable option in the list.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub id: String,
    pub label: String,
    pub says: String,
    pub does: Vec<Does>,
}

/// Immutable specification of a `choose` list passed by the caller.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Spec {
    pub title: String,
    pub lead: String,
    pub note: Option<String>,
    pub rows: Vec<Row>,
}

/// A key handled by the `choose` reducer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    Space,
    /// 1-based row digit (`1..=9`).
    Digit(u8),
    Enter,
    Esc,
    Quit,
    CtrlC,
}

/// Result of applying one [`Key`] to [`State`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Outcome {
    Continue,
    /// Answered cleanly (exit 0): ticked IDs in row order (empty for Esc/`q`).
    Finished(Vec<String>),
    /// Interrupted by Ctrl+C (exit 130).
    Interrupted,
}

/// Pure UI state for `writfold-agent choose`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct State {
    spec: Spec,
    focus: usize,
    ticked: Vec<bool>,
    /// True under `NO_COLOR`: brackets the open tab (`[ ? Title ]`).
    pub bare: bool,
}

impl State {
    /// Start a list with every row unticked and focus on the first row.
    pub fn new(spec: Spec) -> Self {
        let count = spec.rows.len();
        State {
            spec,
            focus: 0,
            ticked: vec![false; count],
            bare: false,
        }
    }

    pub fn spec(&self) -> &Spec {
        &self.spec
    }

    pub fn focused(&self) -> usize {
        self.focus
    }

    pub fn is_ticked(&self, index: usize) -> bool {
        self.ticked.get(index).copied().unwrap_or(false)
    }

    pub fn ticked_count(&self) -> usize {
        self.ticked.iter().filter(|&&t| t).count()
    }

    /// Ticked row IDs in the caller's row order.
    pub fn ticked_ids(&self) -> Vec<String> {
        self.spec
            .rows
            .iter()
            .zip(&self.ticked)
            .filter(|&(_, &on)| on)
            .map(|(row, _)| row.id.clone())
            .collect()
    }

    /// Reduce one key into the next state and [`Outcome`].
    pub fn key(&mut self, key: Key) -> Outcome {
        match key {
            Key::CtrlC => Outcome::Interrupted,
            Key::Esc | Key::Quit => Outcome::Finished(Vec::new()),
            Key::Enter => Outcome::Finished(self.ticked_ids()),
            Key::Up => {
                self.focus = self.focus.saturating_sub(1);
                Outcome::Continue
            }
            Key::Down => {
                if self.focus.saturating_add(1) < self.spec.rows.len() {
                    self.focus = self.focus.saturating_add(1);
                }
                Outcome::Continue
            }
            Key::Space => {
                if let Some(slot) = self.ticked.get_mut(self.focus) {
                    *slot = !*slot;
                }
                Outcome::Continue
            }
            Key::Digit(n) => {
                if let Some(idx) = n.checked_sub(1).map(usize::from)
                    && let Some(slot) = self.ticked.get_mut(idx)
                {
                    *slot = !*slot;
                    self.focus = idx;
                }
                Outcome::Continue
            }
        }
    }

    /// Render the list box for `room`.
    pub fn paint(&self, room: Room) -> Vec<Line> {
        let lines = paint::paint(self, room);
        crate::cells::assert_frame(&lines, room, &crate::cells::Declared::default());
        lines
    }
}
