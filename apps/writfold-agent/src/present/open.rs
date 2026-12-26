//! The box of open on the loop's side (#1298): it takes the prompt's place
//! while no request waits, and its keys are the box's.
use super::{Present, Step};
use writfold_harness_view::cells::Room;
use writfold_harness_view::{decide::Key, open_box::OpenBox, scene::Scene};

impl Present {
    pub fn show_open_box(&mut self, kept: bool) {
        self.open_box = Some(OpenBox::new(kept));
        self.typed_before();
    }

    pub fn close_open_box(&mut self) {
        self.surface.set_box(None);
        self.shared.set_box(false, false);
        self.shared.set_editable(false);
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

    /// Put the box in the prompt's place. The rows it takes.
    pub(super) fn paint_open_box(&mut self, room: Room) -> usize {
        let Some(open) = self.open_box else {
            return 0;
        };
        let painted = open.paint(room);
        let rows = painted.lines.len();
        self.surface.set_box(Some(painted.lines));
        self.shared.set_box(true, false);
        self.shared.set_editable(true);
        rows
    }
}
