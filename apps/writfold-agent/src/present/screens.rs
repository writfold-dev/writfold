//! The opened agent's screen: the breadcrumb, its transcript and the chrome.
use super::{Present, Size};
use crate::{inline::Inline, pager::Pager};
use std::io::Write;
use writfold_harness::id::AgentId;
use writfold_harness_view::{line::Line, openview, rows as agent_rows, scene::Scene};

impl Present {
    /// An opened agent's screen: breadcrumb, transcript and the chrome.
    pub(super) fn open_screen<W: Write>(
        &mut self,
        pager: &Pager,
        scene: &Scene,
        agent: AgentId,
        rows: &[Line],
        (size, doing): (Size, &str),
        screen: &Inline<W>,
    ) -> String {
        let room = self.room(size);
        let focus = Some(agent);
        let (agents, hits) = agent_rows::agent_rows_with(scene, room, focus);
        self.hits = hits;
        let name = (scene.agents.iter())
            .find(|row| row.agent == agent)
            .map_or("agent", |row| row.name.as_str());
        let to = self.addressee(scene);
        let roster = Self::roster(scene).len();
        let rows_below = self
            .surface
            .chrome(
                room,
                self.status(scene, "", roster, room),
                agents.clone(),
                Some(&to),
            )
            .0
            .len();
        self.open_chrome = rows_below;
        let page = size
            .height
            .saturating_sub(rows_below)
            .saturating_sub(1)
            .max(1);
        let (top, end, following) = pager.window(rows.len(), page);
        let from = top.saturating_add(1).min(end);
        let words = openview::doing(name, (from, end, following), rows.len());
        let crumb = openview::crumb(scene, agent, room);
        let _ = doing;
        let bar = self.status(scene, &words, roster, room);
        let (below, _) = self.surface.chrome(room, bar, agents, Some(&to));
        pager.open_screen(&crumb, rows, &below, size.height, screen.theme())
    }

    /// The name of the agent a submit goes to.
    pub(super) fn root(scene: &Scene) -> String {
        (scene.agents.iter())
            .find(|row| row.parent.is_none())
            .map_or_else(|| "main".to_owned(), |row| row.name.clone())
    }
}
