//! The first start's box on the loop's side (#1062): it takes the prompt's
//! place while no request waits, and its keys are the box's.
use super::{Present, Size, Step};
use writfold_harness_view::cells::Room;
use writfold_harness_view::{decide::Key, offer_box::Offer, scene::Scene};

/// How long after a key the box waits.
const QUIET_MS: u64 = 500;

impl Present {
    pub fn show_offer(&mut self, offer: Offer) {
        self.offer = Some(offer);
        self.typed_before();
    }

    /// Whether the box may take the prompt's place now: no request, draft,
    /// other box or screen is there, and no key was just pressed, so that
    /// one typed for the prompt does not answer it.
    pub fn free_for_offer(&self, scene: &Scene) -> bool {
        scene.front().is_none()
            && self.surface.draft_empty()
            && self.review.is_none()
            && self.goal_box.is_none()
            && self.login.is_none()
            && self.rewind.is_none()
            && self.pager.is_none()
            && self.usage.is_none()
            && self.modes.is_none()
            && self.ask.idle(QUIET_MS)
    }

    /// The box, taken away: it was answered.
    pub fn close_offer(&mut self) {
        self.surface.set_box(None);
        self.shared.set_box(false, false);
        self.shared.set_editable(false);
        self.offer = None;
    }

    /// Whether the box has the keys: a request comes first.
    pub(super) fn offering(&self, scene: &Scene) -> bool {
        self.offer.is_some() && scene.front().is_none()
    }

    pub(super) fn offer_key(&mut self, key: &Key) -> Step {
        let choice = self.offer.as_mut().and_then(|offer| offer.key(key));
        choice.map_or(Step::Continue, Step::Offer)
    }

    /// Put the box in the prompt's place. The rows it takes.
    pub(super) fn paint_offer(&mut self, room: Room, size: Size) -> usize {
        let Some(offer) = self.offer.as_mut() else {
            return 0;
        };
        let painted = offer.paint(room, size.height);
        let rows = painted.lines.len();
        self.surface.set_box(Some(painted.lines));
        self.shared.set_box(true, false);
        self.shared.set_long(offer.long());
        self.shared.set_editable(true);
        rows
    }
}
