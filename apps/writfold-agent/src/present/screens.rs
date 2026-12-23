//! The opened agent's screen: the breadcrumb, its transcript and the chrome.
use super::{PAGER_MS, Present, Size};
use crate::{edge::Page, inline::Inline, pager::Pager};
use std::io::{self, Write};
use writfold_harness::id::AgentId;
use writfold_harness_view::{
    line::Line,
    openview,
    picker::{self, Item},
    rows as agent_rows,
    scene::Scene,
};

impl Present {
    /// A key or the wheel moved the pager.
    pub(super) fn paged(&mut self, key: Page, scene: &Scene, size: Size) {
        let room = self.room(size);
        let only = self.opened();
        let total = self.pager_rows(scene, room, only).len();
        if let Some(pager) = self.pager.as_mut() {
            // An opened agent has a breadcrumb above and the chrome below;
            // the output pager has one status row.
            let used = if only.is_some() {
                self.open_chrome.saturating_add(1)
            } else {
                1
            };
            pager.moved(key, total, size.height.saturating_sub(used).max(1));
        }
    }

    /// The pager's frame, or an opened agent's, over everything else.
    pub(super) fn paint_pager<W: Write>(
        &mut self,
        now_ms: u64,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Option<usize>> {
        let only = self.opened();
        let room = self.room(size);
        let Some(mut pager) = self.pager.take() else {
            return Ok(None);
        };
        // The pager hides the box: no key may answer what is not seen.
        self.shared.set_box(false, false);
        self.surface.set_box(None);
        self.ask.hits.clear();
        let recent = (self.paged_at).is_some_and(|at| now_ms.saturating_sub(at) < PAGER_MS);
        if recent && !self.page_key {
            // Settle the clock so the loop sleeps until the next frame.
            self.clock.painted(now_ms);
            self.pager = Some(pager);
            return Ok(None);
        }
        let rows = self.pager_rows(scene, room, only);
        let shown = match only {
            Some(agent) => self.open_screen(&mut pager, scene, agent, rows, size, screen),
            None => {
                let copying = self.hand.word();
                let last = (self.shows(), rows, copying.as_ref());
                pager.screen(last, (room, size.height), screen.theme())
            }
        };
        self.pager = Some(pager);
        screen.raw(&shown)?;
        self.clock.painted(now_ms);
        (self.paged_at, self.page_key) = (Some(now_ms), false);
        Ok(Some(shown.len()))
    }

    /// An opened agent's screen: breadcrumb, transcript and the chrome.
    pub(super) fn open_screen<W: Write>(
        &mut self,
        pager: &mut Pager,
        scene: &Scene,
        agent: AgentId,
        rows: Vec<Line>,
        size: Size,
        screen: &Inline<W>,
    ) -> String {
        let room = self.room(size);
        let focus = Some(Item::Agent(agent));
        let (agents, hits) = agent_rows::agent_rows_with(scene, room, focus);
        self.hits = hits;
        let name = (scene.agents.iter())
            .find(|row| row.agent == agent)
            .map_or("agent", |row| row.name.as_str());
        let to = self.addressee(scene);
        let roster = picker::agents(scene).len();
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
        let bar = self.status(scene, &words, roster, room);
        let (below, _) = self.surface.chrome(room, bar, agents, Some(&to));
        pager.open_screen((&crumb, rows, &below), (room, size.height), screen.theme())
    }

    /// The name of the agent a submit goes to.
    pub(super) fn root(scene: &Scene) -> String {
        (scene.agents.iter())
            .find(|row| row.parent.is_none())
            .map_or_else(|| "main".to_owned(), |row| row.name.clone())
    }
}
