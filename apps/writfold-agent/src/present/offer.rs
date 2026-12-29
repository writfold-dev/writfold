//! The first start's box on the loop's side (#1062): it takes the prompt's
//! place while no request waits and it has the keyboard.
use super::{Present, Size, Step};
use writfold_harness_view::cells::Room;
use writfold_harness_view::{decide::Key, line::Line, offer_box::Offer, scene::Scene};

impl Present {
    pub fn show_offer(&mut self, offer: Offer) {
        self.offer = Some(offer);
        // Nobody asked for it: it comes when the folders were looked through.
        self.ask.offer = self.ask.came();
    }

    /// Whether the box may take the prompt's place now: no request, draft,
    /// other box or screen is there.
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
    }

    /// The box, taken away: it was answered.
    pub fn close_offer(&mut self) {
        self.no_box();
        self.reader_wake.set_editable(false);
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

    /// The box's rows. `holds`: it has the keyboard.
    pub(super) fn paint_offer(
        &mut self,
        (room, size): (Room, Size),
        holds: bool,
    ) -> Option<Vec<Line>> {
        let offer = self.offer.as_mut()?;
        let painted = offer.paint(room, size.height, holds);
        self.local.long = offer.long();
        self.reader_wake.set_editable(true);
        Some(painted.lines)
    }
}
