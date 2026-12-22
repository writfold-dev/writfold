//! The whole request in the pager (`Ctrl+O` while a request waits, #551).
use super::{Page, Pager, Present, Showing, Size};
use writfold_harness_view::{
    decide,
    layout::{self, Room},
    line::{Line, Tone},
    scene::Scene,
    slash,
    transcript::transcript,
};

impl Showing {
    /// The word the pager's last row begins with.
    pub(super) fn name(self) -> &'static str {
        match self {
            Showing::Help => "help",
            Showing::Text => "definition",
            Showing::Request | Showing::Transcript => "output",
        }
    }
}

impl Present {
    /// Open the pager: on the request in front, if one waits (read from its
    /// top), else on the definition a list is on, else on the transcript (at
    /// its end).
    pub(super) fn open_pager(&mut self, scene: &Scene, size: Size) -> (Pager, &'static str) {
        let (mut pager, enter) = Pager::open();
        self.reading = self.definition(scene);
        self.showing = match scene.front() {
            Some(_) => Showing::Request,
            None if self.reading.is_some() => Showing::Text,
            None => Showing::Transcript,
        };
        if self.showing != Showing::Transcript {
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
        if self.showing == Showing::Help {
            let rows = slash::help(crate::VERSION).into_iter();
            return rows.map(|line| layout::fit_line(line, room)).collect();
        }
        if let Some(def) = self
            .reading
            .as_ref()
            .filter(|_| self.showing == Showing::Text)
        {
            let title = Line::new(Tone::Strong, format!("{} · {}", def.id, def.file));
            let text = def.text.lines().map(decide::escape);
            let rows = text.flat_map(|row| layout::wrap(&row, room.width, room.measure));
            return [layout::fit_line(title, room), Line::new(Tone::Plain, "")]
                .into_iter()
                .chain(rows.map(|row| Line::new(Tone::Plain, row)))
                .collect();
        }
        match (scene.front()).filter(|_| self.showing == Showing::Request) {
            Some(ask) => decide::whole(ask, &scene.name(ask.agent), room),
            None => transcript(scene, room, only),
        }
    }
}
