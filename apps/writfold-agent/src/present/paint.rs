//! When to paint, and the frame: the screen on top, or the transcript with
//! the prompt, the status box and the agent rows.
use super::*;
use writfold_harness_view::{line::Line, status};

/// The rows a decision box and the status box under it need at the least.
const BOX_ROWS: usize = 25;

impl Present {
    /// Paint if the clock says a frame is due. The bytes written, if any.
    pub fn paint<W: Write>(
        &mut self,
        now_ms: u64,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Option<usize>> {
        self.owner.tick_now(now_ms);
        self.expire_pick(now_ms, screen, scene, size)?;
        if self.ripened(now_ms) {
            self.clock.mark(Cause::Stream);
        }
        self.follow_size(screen, size);
        self.hear_record();
        self.hear_plan(scene.settled());
        self.tell(now_ms, screen, scene)?;
        if !self.clock.due(now_ms) {
            return Ok(None);
        }
        if let Some(bytes) = self.paint_screens(screen, scene, size)? {
            self.owner.hide_box(now_ms, &self.reader_wake);
            self.clock.painted(now_ms);
            return Ok(Some(bytes));
        }
        let room = self.room(size);
        let (roster, listed) = prepare_prompt_menu(self, scene, now_ms, room, size.height);
        self.local.rows = !roster.is_empty();
        self.settle_lists(&roster, screen)?;
        if self.pager.is_some() {
            return self.paint_pager(now_ms, screen, scene, size);
        }
        let focus = self.picker.focus.filter(|_| self.picker.mode == Mode::List);
        let (agents, hits) = Self::agents_under(scene, room, focus, size.height);
        self.hits = hits;
        self.mouse(!agents.is_empty(), screen)?;
        let fleet = agents.len().saturating_add(usize::from(!agents.is_empty()));
        let over = Size {
            height: size.height.saturating_sub(fleet),
            ..size
        };
        let under = status::rows(size.height);
        let missing = 3_usize.saturating_sub(under);
        let goal = self.goal_rows(scene, room, size.height);
        let to = self.addressee(scene);
        let to = (!self.hits.is_empty()).then_some(to.as_str());
        let place = boxed::Place {
            room,
            size: over,
            under: under.saturating_add(goal),
            band: self.surface.band(room, to),
        };
        let frame_n = self.begin_frame(now_ms, scene);
        let boxed = self.decide(scene, place, screen);
        let working = self.working(scene, now_ms, room);
        let above = if boxed > 0 {
            boxed.saturating_add(place.beneath(self.surface.waits()))
        } else {
            (PROMPT_ROWS.saturating_add(CHROME_ROWS))
                .saturating_sub(missing)
                .max(listed.saturating_add(3).saturating_add(under))
                .saturating_add(goal)
                .saturating_add(working.len())
        };
        self.surface.set_working(working);
        let chrome = above.saturating_add(fleet);
        let bar = self.status(scene, None, roster.len(), (room, size.height));
        let bytes = self.paint_surface(
            screen,
            scene,
            (frame_n, room),
            (size.height, chrome),
            (bar, agents),
            to,
        )?;
        self.finish_paint(frame_n, now_ms, scene);
        Ok(Some(bytes))
    }

    fn finish_paint(&mut self, frame_n: u64, now_ms: u64, scene: &Scene) {
        self.clock.painted(now_ms);
        if self.has_writer() || self.replay_async_wrote {
            self.files.list.drawn();
        } else {
            self.drawn(frame_n, now_ms, scene);
        }
    }

    /// Paint the transcript and surface, using indexed open rows on full screen.
    fn paint_surface<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
        scene: &Scene,
        (frame_n, room): (u64, Room),
        heights: (usize, usize),
        rows: (Vec<Line>, Vec<Line>),
        to: Option<&str>,
    ) -> io::Result<usize> {
        let (height, chrome) = heights;
        let (bar, agents) = rows;
        if screen.full.is_some() {
            let (commit, commit_meta, open_len) = self.composer.prepare_open_with_meta(scene, room);
            if let Some(full) = screen.full.as_mut() {
                full.set_anchors(self.composer.anchors(), room);
            }
            let frame = writfold_harness_view::live::Frame {
                commit,
                ..writfold_harness_view::live::Frame::default()
            };
            self.ask.top = 0;
            let full_frame = self.surface.frame(frame, room, bar, agents, to);
            let composer = &self.composer;
            let (bytes, dropped) = self.out_full_frame(
                screen,
                frame_n,
                full_frame,
                commit_meta,
                open_len,
                &|i| composer.open_row(i),
                &|i| composer.open_meta(i),
            )?;
            if dropped {
                self.note = Some("selection dropped: the text changed".to_owned());
            }
            return Ok(bytes);
        }
        let live_rows = LIVE_ROWS.min(height.saturating_sub(chrome).max(1));
        let frame = self.composer.compose(scene, room, live_rows);
        self.ask.top = frame.live.len();
        self.out_inline_frame(
            screen,
            frame_n,
            self.surface.frame(frame, room, bar, agents, to),
        )
    }

    /// The agent and task rows and what a click on each means.
    fn agents_under(
        scene: &Scene,
        room: Room,
        focus: Option<Item>,
        height: usize,
    ) -> (Vec<Line>, Vec<Option<Item>>) {
        let (agents, hits) = agent_rows::rows_with(scene, room, focus, height);
        match scene.front().is_some() && height < agents.len().saturating_add(BOX_ROWS) {
            true => (Vec::new(), Vec::new()),
            false => (agents, hits),
        }
    }

    /// The rows a goal or a plan's step has over the status line.
    fn goal_rows(&self, scene: &Scene, room: Room, height: usize) -> usize {
        let rowed = scene.goal().is_some() || self.stepped().is_some();
        status::goal_rows(rowed, room, height)
    }

    /// The picker on the items there are now: a list it closes gives the
    /// prompt back synchronously on the owner thread.
    pub(super) fn settle_lists<W: Write>(
        &mut self,
        roster: &[Item],
        screen: &mut Inline<W>,
    ) -> io::Result<()> {
        let was = self.picker.mode;
        let was_confirm = self.picker.confirm.is_some();
        let was_mailing = self.picker.mailing.is_some();
        if self.picker.settle(roster) {
            self.reader.close_picker();
            self.surface.take_mail();
            self.crossed(was, screen)?;
        } else {
            if was_mailing && self.picker.mailing.is_none() {
                self.reader.refuse_mail();
                self.surface.take_mail();
            }
            if was_confirm && self.picker.confirm.is_none() {
                self.reader.move_picker(self.picker.mode);
            }
        }
        self.tell_lists();
        Ok(())
    }

    /// Who the prompt is addressed to: the root, or the child a line of
    /// mail is for (`tester ✉`).
    pub(super) fn addressee(&self, scene: &Scene) -> String {
        match (self.picker.mailing)
            .and_then(|agent| scene.agents.iter().find(|row| row.agent == agent))
        {
            Some(row) => format!("{} ✉", row.name),
            None => Self::root(scene),
        }
    }
}

fn prepare_prompt_menu(
    present: &mut Present,
    scene: &Scene,
    now_ms: u64,
    room: Room,
    height: usize,
) -> (Vec<writfold_harness_view::picker::Item>, usize) {
    present.surface.set_height(height);
    present.fields.news.paste_line = present.surface.paste_line();
    let roster = Present::roster(scene);
    let taken = present
        .working(scene, now_ms, room)
        .len()
        .saturating_add(agent_rows::rows_with(scene, room, None, height).0.len());
    let rows = present.menu_rows(scene, room, (height, taken));
    let listed = rows.len();
    present.surface.set_menu(rows);
    (roster, listed)
}
