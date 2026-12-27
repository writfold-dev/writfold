//! The terminal's title and the bell (#1589). Only a session with a
//! terminal paints, so a headless run writes neither.
use super::Present;
use crate::inline::Inline;
use std::io::{self, Write};
use writfold_harness::id::AgentId;
use writfold_harness_view::{
    presence::{Now, title},
    scene::Scene,
};

impl Present {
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
