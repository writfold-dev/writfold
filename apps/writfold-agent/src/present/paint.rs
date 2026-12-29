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
        let unseen = self.shared.clock(now_ms);
        // The program stood still: this frame is owed to that.
        self.slow &= !unseen;
        if self.ripened(now_ms) || unseen {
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
            self.shared.hide_box();
            self.clock.painted(now_ms);
            return Ok(Some(bytes));
        }
        let room = self.room(size);
        let roster = Self::roster(scene);
        let taken = self.working(scene, now_ms, room).len().saturating_add(
            agent_rows::rows_with(scene, room, None, size.height)
                .0
                .len(),
        );
        let rows = self.menu_rows(scene, room, (size.height, taken));
        let listed = rows.len();
        self.surface.set_menu(rows);
        self.shared.set_rows(!roster.is_empty());
        self.settle_lists(&roster, screen)?;
        if self.pager.is_some() {
            return self.paint_pager(now_ms, screen, scene, size);
        }
        let focus = self.picker.focus.filter(|_| self.picker.mode == Mode::List);
        let (agents, hits) = Self::agents_under(scene, room, focus, size.height);
        self.hits = hits;
        self.mouse(!agents.is_empty(), screen)?;
        let fleet = agents.len().saturating_add(usize::from(!agents.is_empty()));
        // The agent rows (and their divider) stand under the box: it has that much less.
        let over = Size {
            height: size.height.saturating_sub(fleet),
            ..size
        };
        // The status line has one row where the terminal is short.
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
        let boxed = self.decide(scene, place, screen);
        let working = self.working(scene, now_ms, room);
        let above = if boxed > 0 {
            boxed.saturating_add(place.beneath(self.surface.waits()))
        } else {
            // A tall list, like the slider, takes the transcript's rows.
            (PROMPT_ROWS.saturating_add(CHROME_ROWS))
                .saturating_sub(missing)
                .max(listed.saturating_add(3).saturating_add(under))
                .saturating_add(goal)
                .saturating_add(working.len())
        };
        self.surface.set_working(working);
        let chrome = above.saturating_add(fleet);
        let bar = self.status(scene, None, roster.len(), (room, size.height));
        self.paint_surface(
            screen,
            scene,
            room,
            (size.height, chrome),
            (bar, agents),
            to,
        )?;
        self.clock.painted(now_ms);
        self.drawn(scene);
        Ok(Some(screen.last_bytes))
    }

    /// Paint the transcript and surface, using indexed open rows on full screen.
    fn paint_surface<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
        scene: &Scene,
        room: Room,
        heights: (usize, usize),
        rows: (Vec<Line>, Vec<Line>),
        to: Option<&str>,
    ) -> io::Result<()> {
        let (height, chrome) = heights;
        let (bar, agents) = rows;
        if screen.full.is_some() {
            let (commit, open_len) = self.composer.prepare_open(scene, room);
            let frame = writfold_harness_view::live::Frame {
                commit,
                ..writfold_harness_view::live::Frame::default()
            };
            self.ask.top = 0;
            let full_frame = self.surface.frame(frame, room, bar, agents, to);
            let composer = &self.composer;
            return screen.paint_full(full_frame, open_len, &|i| composer.open_row(i));
        }
        let live_rows = LIVE_ROWS.min(height.saturating_sub(chrome).max(1));
        let frame = self.composer.compose(scene, room, live_rows);
        self.ask.top = frame.live.len();
        screen.paint(self.surface.frame(frame, room, bar, agents, to))
    }

    /// The agent and task rows and what a click on each means.
    fn agents_under(
        scene: &Scene,
        room: Room,
        focus: Option<Item>,
        height: usize,
    ) -> (Vec<Line>, Vec<Option<Item>>) {
        let (agents, hits) = agent_rows::rows_with(scene, room, focus, height);
        // A box taller than the screen loses its top, and rows nobody saw
        // would count as read (#1309): on a short screen it stands alone.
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
    /// prompt back.
    fn settle_lists<W: Write>(
        &mut self,
        roster: &[Item],
        screen: &mut Inline<W>,
    ) -> io::Result<()> {
        let was = self.picker.mode;
        if self.picker.settle(roster) {
            self.shared.close();
            self.surface.take_mail();
            self.crossed(was, screen)?;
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
