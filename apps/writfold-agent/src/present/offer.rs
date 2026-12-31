//! The first start's boxes on the loop's side (#1062 tools, #1063 KB home):
//! they take the prompt's place while no request waits and they have the keyboard.
use super::{Present, Size, Step};
use writfold_harness_view::cells::Room;
use writfold_harness_view::{
    decide::Key,
    line::Line,
    offer_box::{Choice, HomeOffer, Offer},
    scene::Scene,
};

pub(super) enum ActiveOffer {
    Tools(Offer),
    Home(HomeOffer),
}

impl ActiveOffer {
    fn key(&mut self, key: &Key) -> Option<Choice> {
        match self {
            ActiveOffer::Tools(offer) => offer.key(key),
            ActiveOffer::Home(offer) => offer.key(key),
        }
    }

    fn paint(&mut self, room: Room, height: usize, holds: bool) -> Vec<Line> {
        match self {
            ActiveOffer::Tools(offer) => offer.paint(room, height, holds).lines,
            ActiveOffer::Home(offer) => offer.paint(room, height, holds).lines,
        }
    }

    fn long(&self) -> bool {
        match self {
            ActiveOffer::Tools(offer) => offer.long(),
            ActiveOffer::Home(offer) => offer.long(),
        }
    }
}

impl Present {
    pub fn show_offer(&mut self, offer: Offer) {
        self.offer = Some(ActiveOffer::Tools(offer));
        // Nobody asked for it: it comes when the folders were looked through.
        self.ask.offer = self.ask.came();
    }

    pub fn show_home_offer(&mut self, offer: HomeOffer) {
        self.offer = Some(ActiveOffer::Home(offer));
        self.ask.offer = self.ask.came();
    }

    /// Whether the box may take the prompt's place now: no request, draft,
    /// other box or screen is there.
    pub fn free_for_offer(&self, scene: &Scene) -> bool {
        self.offer.is_none()
            && scene.front().is_none()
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

    /// The box's rows. `holds`: it has the keyboard.
    pub(super) fn paint_offer(
        &mut self,
        (room, size): (Room, Size),
        holds: bool,
    ) -> Option<Vec<Line>> {
        let offer = self.offer.as_mut()?;
        let lines = offer.paint(room, size.height, holds);
        self.local.long = offer.long();
        self.reader_wake.set_editable(true);
        Some(lines)
    }
}

pub(super) fn offer_key(present: &mut Present, key: &Key) -> Step {
    let choice = present.offer.as_mut().and_then(|offer| offer.key(key));
    choice.map_or(Step::Continue, Step::Offer)
}
