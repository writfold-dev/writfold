//! The terminal's title and the bell (#1589). Only a session with a
//! terminal paints, so a headless run writes neither.
use super::Present;
use crate::inline::Inline;
use std::io::{self, Write};
use writfold_harness::id::AgentId;
use writfold_harness_view::{presence::Now, scene::Scene};

impl Present {
    /// Write the title when the word changed, and the bell when it is due.
    pub(super) fn tell<W: Write>(
        &mut self,
        now_ms: u64,
        screen: &mut Inline<W>,
        scene: &Scene,
    ) -> io::Result<()> {
        let main = scene.agents.iter().find(|row| row.agent == AgentId::MAIN);
        let boxed = self.open_box.is_some() || self.offer.is_some() || self.review.is_some();
        let now = Now {
            ms: now_ms,
            working: scene.working(AgentId::MAIN),
            starting: scene.starting,
            asking: !scene.asks.is_empty() || boxed,
            ended: main.and_then(|row| row.ended),
        };
        let told = self.presence.tell(now, self.how.bell);
        if let Some(word) = told.title {
            // The folder's own name, escaped as the status line shows it.
            let folder = self.fields.place.folder.as_deref();
            let folder = folder.and_then(|path| path.rsplit('/').find(|part| !part.is_empty()));
            let folder = folder.unwrap_or("writfold");
            screen.raw(&format!("\x1b]2;{folder} \u{b7} {}\x07", word.as_str()))?;
        }
        if told.ring {
            screen.raw("\x07")?;
        }
        Ok(())
    }
}
