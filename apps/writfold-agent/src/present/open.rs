//! The box of open (#1298) and the mid-session provider consent box (#1124):
//! they take the prompt's place while no request waits and have the keyboard.
use super::{Present, Step};
use writfold_harness::event::ModelChoice;
use writfold_harness_view::cells::Room;
use writfold_harness_view::{
    decide::Key,
    line::Line,
    open_box::{OpenBox, SendProviderBox},
    scene::Scene,
};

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

/// Open the mid-session provider switch consent box (#1124).
pub(crate) fn show_send_box(
    present: &mut Present,
    provider_id: String,
    provider_name: String,
    choice: ModelChoice,
) {
    let model = crate::providers::full(&choice.id);
    let boxed = SendProviderBox::new(provider_name.clone(), model);
    present.providers.send_box = Some((boxed, choice, provider_id, provider_name));
    present.ask.send = present.ask.came();
}

/// Close the consent box and return `(choice, provider_id, provider_name)`.
pub(crate) fn take_send_box(present: &mut Present) -> Option<(ModelChoice, String, String)> {
    present.no_box();
    present.reader_wake.set_editable(false);
    let (_, choice, id, name) = present.providers.send_box.take()?;
    Some((choice, id, name))
}

/// Whether the provider consent box has the keys: a request comes first.
pub(super) fn sending_provider(present: &Present, scene: &Scene) -> bool {
    present.providers.send_box.is_some() && scene.front().is_none()
}

pub(super) fn send_box_key(present: &mut Present, key: &Key) -> Step {
    let answer = present
        .providers
        .send_box
        .as_mut()
        .and_then(|(boxed, ..)| boxed.key(key));
    answer.map_or(Step::Continue, Step::SendProvider)
}

pub(super) fn paint_send_box(present: &mut Present, room: Room, holds: bool) -> Option<Vec<Line>> {
    let (boxed, ..) = present.providers.send_box.as_ref()?;
    let painted = boxed.paint(room, holds);
    present.reader_wake.set_editable(true);
    Some(painted.lines)
}
