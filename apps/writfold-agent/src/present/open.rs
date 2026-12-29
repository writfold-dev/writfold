//! The box of open on the loop's side (#1298): it takes the prompt's place
//! while no request waits and it has the keyboard.
use super::{Present, Step};
use writfold_harness_view::cells::Room;
use writfold_harness_view::{decide::Key, line::Line, open_box::OpenBox, scene::Scene};

impl Present {
    pub fn show_open_box(&mut self, kept: bool) {
        self.open_box = Some(OpenBox::new(kept));
        // Asked for, but its yes takes the sandbox away: it waits the full
        // second, as a box that came by itself.
        self.ask.open = self.ask.came();
    }

    pub fn close_open_box(&mut self) {
        self.no_box();
        self.reader_wake.set_editable(false);
        self.open_box = None;
    }

    /// Whether the box has the keys: a request comes first.
    pub(super) fn opening(&self, scene: &Scene) -> bool {
        self.open_box.is_some() && scene.front().is_none()
    }

    pub(super) fn open_box_key(&mut self, key: &Key) -> Step {
        let answer = self.open_box.as_mut().and_then(|open| open.key(key));
        answer.map_or(Step::Continue, Step::Opened)
    }

    /// The box's rows. `holds`: it has the keyboard.
    pub(super) fn paint_open_box(&mut self, room: Room, holds: bool) -> Option<Vec<Line>> {
        let painted = self.open_box.as_ref()?.paint(room, holds);
        self.reader_wake.set_editable(true);
        Some(painted.lines)
    }
}
