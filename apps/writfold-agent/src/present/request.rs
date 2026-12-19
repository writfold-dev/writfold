//! The whole request in the pager (`Ctrl+O` while a request waits, #551).
use super::{Page, Pager, Present, Size};
use writfold_harness_view::{
    decide, layout::Room, line::Line, scene::Scene, transcript::transcript,
};

impl Present {
    /// Open the pager: on the request in front, if one waits (read from its
    /// top), else on the transcript (at its end).
    pub(super) fn open_pager(&mut self, scene: &Scene, size: Size) -> (Pager, &'static str) {
        let (mut pager, enter) = Pager::open();
        self.requesting = scene.front().is_some();
        if self.requesting {
            let total = self.pager_rows(scene, self.room(size), None).len();
            pager.moved(Page::Top, total, size.height.saturating_sub(1).max(1));
        }
        (pager, enter)
    }

    /// The rows the pager shows: the request in front, whole, while one
    /// waits and Ctrl+O opened it; the transcript otherwise.
    pub(super) fn pager_rows(
        &self,
        scene: &Scene,
        room: Room,
        only: Option<writfold_harness::id::AgentId>,
    ) -> Vec<Line> {
        match scene.front().filter(|_| self.requesting) {
            Some(ask) => decide::whole(ask, &scene.name(ask.agent), room),
            None => transcript(scene, room, only),
        }
    }
}
