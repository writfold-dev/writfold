//! The turn that runs (#874): when it began, the line over the prompt, and
//! the line that closes it.
use super::Present;
use writfold_harness::id::AgentId;
use writfold_harness_view::cells::Room;
use writfold_harness_view::{
    clock::Cause,
    line::{Line, Tone},
    scene::Scene,
    working::{self, Turn},
};

impl Present {
    /// Follow the main agent's turn: a frame is due at each beat of a
    /// running one, and one that ended leaves its line in the transcript.
    pub fn follow_turn(&mut self, scene: &mut Scene, (was_ms, now_ms): (u64, u64)) {
        self.follow_sent(now_ms);
        self.follow_pager(now_ms);
        if scene.clock(now_ms) {
            self.clock.mark(Cause::Stream);
        }
        if let Some(turn) = &mut self.turn {
            turn.follow(scene, now_ms);
        }
        match (&self.turn, scene.starting || scene.working(AgentId::MAIN)) {
            (None, true) => {
                self.turn = Some(Turn::began(scene, now_ms, self.turns));
                self.turns = self.turns.saturating_add(1);
                self.clock.mark(Cause::Stream);
            }
            // A box stands in the place of the running line.
            (Some(turn), true)
                if scene.front().is_none() && turn.beat(was_ms) != turn.beat(now_ms) =>
            {
                self.clock.mark(Cause::Stream);
            }
            (Some(turn), false) => {
                let words = turn.closed(scene, now_ms);
                scene.closing_note(&words);
                self.turn = None;
                self.clock.mark(Cause::Stream);
            }
            (None, false) | (Some(_), true) => {}
        }
    }

    /// Drop the running line and leave none in the transcript.
    pub fn forget_turn(&mut self) {
        self.turn = None;
    }

    /// The line of the running turn and its tip, under an empty row.
    pub(super) fn working(&self, scene: &Scene, now_ms: u64, room: Room) -> Vec<Line> {
        let Some(turn) = &self.turn else {
            return self.sent_rows(room);
        };
        let mut rows = vec![Line::new(Tone::Plain, "")];
        rows.extend(turn.rows(scene, now_ms, (!self.how.motion, self.how.tips), room));
        rows.extend(working::waiting(&scene.waiting, room));
        rows.extend(self.sent_rows(room));
        rows
    }

    /// Words that were not sent go before whatever is typed now.
    pub fn take_back(&mut self, scene: &mut Scene) {
        self.local.waiting = !scene.waiting.is_empty();
        let Some((mut text, mut blocks)) = scene.given_back.take() else {
            return;
        };
        if !self.surface.draft_empty() {
            let typed = self.surface.typed().to_owned();
            let (joined, joined_blocks) =
                writfold_harness::event::join_prompts(&[(text, blocks), (typed, Vec::new())]);
            text = joined;
            blocks = joined_blocks;
        }
        self.refused = (text.len() > crate::editor::MOST).then(|| super::refused::over(text.len()));
        super::input::load_prompt_with_blocks(self, text, blocks);
        self.clock.mark(Cause::Input);
    }
}
