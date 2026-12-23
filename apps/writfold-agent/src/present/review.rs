//! The report draft's box on the loop's side (#890): it takes the prompt's
//! place while no request waits, and its keys are the box's.
use super::{Present, Size, Step};
use crate::look::Sheet;
use writfold_harness_view::{decide::Key, layout::Room, review_box::Review, scene::Scene};

impl Present {
    pub fn show_review(&mut self, review: Review) {
        self.review = Some(review);
    }

    /// The box, taken away: it was answered.
    pub fn close_review(&mut self) -> Option<Review> {
        self.surface.set_box(None);
        self.shared.set_box(false, false);
        self.review.take()
    }

    /// Whether the report's box has the keys: a request comes first.
    pub(super) fn reviewing(&self, scene: &Scene) -> bool {
        self.review.is_some() && scene.front().is_none()
    }

    pub(super) fn review_key(&mut self, key: &Key) -> Step {
        let choice = self.review.as_mut().and_then(|review| review.key(key));
        choice.map_or(Step::Continue, Step::Report)
    }

    /// Put the box in the prompt's place, when one is open and no request
    /// waits. The rows it takes in the live region.
    pub(super) fn paint_review(&mut self, room: Room, size: Size) -> usize {
        let Some(review) = self.review.as_mut() else {
            return 0;
        };
        let painted = review.paint(room, size.height);
        let rows = painted.lines.len();
        self.surface.set_box(Some(painted.lines));
        self.shared.set_box(true, false);
        rows
    }

    /// The bytes of the draft in the box, for the pager.
    pub(super) fn review_sheet(&self) -> Option<Sheet> {
        let review = self.review.as_ref()?;
        let mut rows = vec![review.title.clone(), String::new()];
        rows.extend(review.body.lines().map(str::to_owned));
        Some(Sheet {
            name: "report",
            title: format!("report {} as it would be posted", review.id),
            rows,
        })
    }
}
