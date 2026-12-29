//! The terminal's title, the bell, and typing-grace wake control (#1589, #950, #1604).
//! Only a session with a terminal paints, so a headless run writes neither.
use super::Present;
use crate::inline::Inline;
use std::io::{self, Write};
use writfold_harness::{
    event::{Event, TaskEvent},
    id::AgentId,
};
use writfold_harness_view::{
    presence::{Now, title},
    scene::Scene,
};

impl Present {
    /// Whether the operator has a draft, list, or screen open (so keys within
    /// the last 60s defer background wakes without touching draft bytes, #950).
    pub(super) fn composing(&self, scene: &Scene) -> bool {
        !self.surface.draft_empty()
            || self.paging()
            || self.rewind.is_some()
            || self.files.list.open()
            || self.listing(scene)
            || self.open_box.is_some()
            || self.goal_box.is_some()
    }

    /// Emit `Event::Task(TaskEvent::Typing(active))` whenever the 60s typing
    /// grace state flips (#950).
    pub fn typing_event(&mut self, now_ms: u64, scene: &Scene) -> Option<Event> {
        let active = self.presence.typing_active(now_ms, self.composing(scene));
        if active == self.typing_sent {
            return None;
        }
        self.typing_sent = active;
        Some(Event::Task(TaskEvent::Typing(active)))
    }

    /// Write the title when the word changed, and the bell when it is due.
    pub(super) fn tell<W: Write>(
        &mut self,
        now_ms: u64,
        screen: &mut Inline<W>,
        scene: &Scene,
    ) -> io::Result<()> {
        let main = scene.agents.iter().find(|row| row.agent == AgentId::MAIN);
        let boxed = self.open_box.is_some()
            || self.goal_box.is_some()
            || self.offer.is_some()
            || self.review.is_some();
        let now = Now {
            ms: now_ms,
            working: scene.working(AgentId::MAIN),
            starting: scene.starting,
            asking: !scene.asks.is_empty() || boxed,
            ended: main.and_then(|row| row.ended),
            session: scene.presence.word.map(Into::into),
        };
        let told = self.presence.tell(now, self.how.bell);
        if let Some(word) = told.title {
            let text = title(self.fields.place.folder.as_deref(), word);
            screen.raw(&format!("\x1b]2;{text}\x07"))?;
        }
        if told.ring {
            screen.raw("\x07")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::cells;
    use writfold_harness_view::status::Fields;

    /// At 59s after a key with a draft, typing grace stays active (`Typing(true)`);
    /// at 61s, it releases (`Typing(false)`) and the draft's bytes are untouched (#950).
    #[test]
    fn typing_grace_releases_at_61s_without_touching_draft_bytes() -> io::Result<()> {
        let mut present = Present::new(Fields::default(), cells);
        let mut screen = Inline::new(Vec::new());
        let scene = Scene::default();
        present.surface.load("half-typed prompt");
        present.presence.key();
        present.tell(1_000, &mut screen, &scene)?;
        assert_eq!(
            present.typing_event(60_000, &scene),
            Some(Event::Task(TaskEvent::Typing(true))),
            "59s after key holds wake"
        );
        assert_eq!(present.typing_event(60_500, &scene), None);
        assert_eq!(
            present.typing_event(62_000, &scene),
            Some(Event::Task(TaskEvent::Typing(false))),
            "61s after key releases wake"
        );
        assert_eq!(present.surface.typed(), "half-typed prompt");
        Ok(())
    }
}
