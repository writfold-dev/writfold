//! The opened agent's screen: the breadcrumb, its transcript and the chrome.
use super::{PAGER_MS, Present, Size};
use crate::{edge::Page, inline::Inline, pager::Pager};
use std::io::{self, Write};
use writfold_harness_view::{
    clock::Cause, line::Line, openview, picker::Item, rows as agent_rows, scene::Scene,
    status::OpenRows,
};

impl Present {
    /// A key or the wheel moved the pager (or updated pager search, #1802).
    pub(super) fn paged(&mut self, key: Page, scene: &Scene, size: Size) {
        let room = self.room(size);
        let only = self.opened();
        let (rows, anchors, metas) = super::request::pager_rows_with_meta(self, scene, room, only);
        let total = rows.len();
        let used = if only.is_some() {
            self.open_chrome.saturating_add(1)
        } else {
            1
        };
        let page = size.height.saturating_sub(used).max(1);
        let search_scene =
            (self.showing == super::Showing::Transcript && only.is_none()).then_some(scene);
        let only_agent = match only {
            Some(Item::Agent(a)) => Some(a),
            _ => None,
        };
        if let Some(pager) = self.pager.as_mut() {
            pager.set_anchors(anchors);
            if pager.handle_search(key, search_scene, only_agent, &rows, &metas, page) {
                return;
            }
            pager.moved(key, total, page);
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
        self.owner.hide_box(now_ms, &self.reader_wake);
        self.surface.set_box(None, false);
        self.ask.hits.clear();
        let recent = (self.paged_at).is_some_and(|at| now_ms.saturating_sub(at) < PAGER_MS);
        if recent && !self.page_key {
            // Settle the clock so the loop sleeps until the next frame.
            self.clock.painted(now_ms);
            self.pager = Some(pager);
            self.stale = true;
            return Ok(None);
        }
        let (rows, anchors, metas) = super::request::pager_rows_with_meta(self, scene, room, only);
        pager.set_anchors(anchors);
        let shown = match only {
            Some(item) => self.open_screen(&mut pager, scene, item, rows, size, screen),
            None => {
                self.read_in_pager(&pager, scene, room, (rows.len(), size.height));
                let copying = self.hand.word();
                let last = (self.shows(), rows, metas, copying.as_ref());
                pager.screen_with_meta(last, (room, size.height), screen.theme())
            }
        };
        self.pager = Some(pager);
        let bytes = self.out_overlay_frame(screen, shown)?;
        self.clock.painted(now_ms);
        self.stale = false;
        (self.paged_at, self.page_key) = (Some(now_ms), false);
        Ok(Some(bytes))
    }

    /// A change that came too soon after the pager's last frame is painted
    /// once that frame is old enough: nothing else may ever ask for one.
    pub(super) fn follow_pager(&mut self, now_ms: u64) {
        let due = (self.paged_at).is_none_or(|at| now_ms.saturating_sub(at) >= PAGER_MS);
        if self.stale && due && self.pager.is_some() {
            self.clock.mark(Cause::Stream);
        }
    }

    /// An opened agent's or task's screen: breadcrumb, output and the chrome.
    pub(super) fn open_screen<W: Write>(
        &mut self,
        pager: &mut Pager,
        scene: &Scene,
        item: Item,
        rows: Vec<Line>,
        size: Size,
        screen: &Inline<W>,
    ) -> String {
        let room = self.room(size);
        let focus = Some(item);
        let (agents, hits) = agent_rows::rows_with(scene, room, focus, size.height);
        self.hits = hits;
        let to = self.addressee(scene);
        let roster = Self::roster(scene).len();
        let rows_below = self
            .surface
            .chrome(
                room,
                self.status(scene, None, roster, (room, size.height)),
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
        let shown = OpenRows {
            from,
            end,
            total: rows.len(),
            following,
        };
        let crumb = match item {
            Item::Agent(agent) => openview::crumb(scene, agent, room),
            Item::Task(id) => openview::task_crumb(scene, id, room),
        };
        let bar = self.status(scene, Some(shown), roster, (room, size.height));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        edge::{Input, Page},
        load::agents,
        theme::cells,
    };
    use writfold_harness::event::View;
    use writfold_harness::id::AgentId;
    use writfold_harness::turn::Ended;
    use writfold_harness_view::{
        picker::{Key, Mode},
        status::Fields,
    };

    const SIZE: Size = Size {
        width: 100,
        height: 40,
    };

    /// With a screen open over the session, hear `agent`'s last line 100 ms
    /// after its frame, with the main turn's end when `over`: the loop's own
    /// steps for three seconds more, then whether the line was ever drawn and
    /// whether the screen is still open.
    fn shown(child: bool, over: bool) -> io::Result<(bool, bool)> {
        let mut scene = agents();
        let agent = (scene.agents.iter())
            .find(|row| row.parent.is_some() == child)
            .map(|row| row.agent)
            .ok_or_else(|| io::Error::other("no such agent"))?;
        scene.apply(&View::AgentStatus {
            agent: AgentId::MAIN,
            status: "thinking".into(),
        });
        let mut present = Present::new(Fields::default(), cells);
        let mut screen = Inline::new(Vec::new());
        present.follow_turn(&mut scene, (0, 0));
        if child {
            let roster = Present::roster(&scene);
            present.picker.key(Key::Down, &roster);
            present.picker.focus = Some(Item::Agent(agent));
            present.picker.key(Key::Enter, &roster);
            present.crossed(Mode::List, &mut screen)?;
        } else {
            present.input(Input::Page(Page::Open), &mut screen, &scene, SIZE)?;
        }
        present.clock.mark(Cause::Input);
        present.paint(0, &mut screen, &scene, SIZE)?;
        scene.apply(&View::Text {
            agent,
            text: "zebra-last-line".into(),
        });
        if over {
            let how = Ended::Settled;
            scene.apply(&View::TurnEnded {
                agent: AgentId::MAIN,
                how,
            });
        }
        present.clock.mark(Cause::Stream);
        let mut was = 0;
        for now in (100..3_000).step_by(30) {
            present.follow_turn(&mut scene, (was, now));
            present.paint(now, &mut screen, &scene, SIZE)?;
            was = now;
        }
        let open = present.pager.is_some();
        let sink = String::from_utf8_lossy(&screen.finish()?).into_owned();
        crate::terminal::overlay(false);
        Ok((sink.contains("zebra-last-line"), open))
    }

    /// A frame that came too soon after the last is painted when it is due,
    /// whether or not anything else ever happens: the output pager stays open
    /// after a turn, and nothing more comes.
    #[test]
    fn the_pager_shows_what_came_right_after_a_frame() -> io::Result<()> {
        assert_eq!(shown(false, false)?, (true, true), "while a turn runs");
        assert_eq!(
            shown(false, true)?,
            (true, true),
            "when the turn ends with it"
        );
        Ok(())
    }

    /// An opened child's screen closes with the main turn, so it is never left
    /// behind; while the turn runs, the next beat paints it.
    #[test]
    fn an_opened_child_is_followed_while_the_turn_runs_and_closes_with_it() -> io::Result<()> {
        assert_eq!(shown(true, false)?, (true, true));
        assert!(!shown(true, true)?.1, "the screen closed");
        Ok(())
    }
}
