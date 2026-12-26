//! `/goal` on the loop's side (#1600): what it says of the goal as the rows
//! have it, and the box that asks before one is opened. It takes the
//! prompt's place while no request waits, and its keys are the box's.
use super::{Present, Step};
use writfold_harness_view::{
    decide::Key,
    goal::{self, GoalBox, Stated, Typed},
    layout::Room,
    scene::Scene,
};

/// What the operator's `/goal` comes to: a box, words, or the word to end it.
pub(crate) enum Asked {
    Shown,
    Done,
    Drop,
}

impl Present {
    /// Read what followed `/goal`. A goal to set opens its box.
    pub(crate) fn goal_typed(
        &mut self,
        rest: &str,
        scene: &mut Scene,
        running: bool,
    ) -> Option<Asked> {
        let open = scene.goal().cloned();
        let said = match (goal::typed(rest), open) {
            (Err(why), _) => why,
            (Ok(Typed::Show), Some(stated)) => goal::standing(&stated, scene.early()),
            (Ok(Typed::Show), None) => goal::NONE.to_owned(),
            (Ok(Typed::Done), Some(_)) => return Some(Asked::Done),
            (Ok(Typed::Drop), Some(_)) => return Some(Asked::Drop),
            (Ok(Typed::Done | Typed::Drop), None) => "no goal is open".to_owned(),
            (Ok(Typed::Set(_)), Some(stated)) => goal::second(&stated),
            (Ok(Typed::Set(stated)), None) => {
                self.goal_box = Some(GoalBox::new(stated, running));
                return Some(Asked::Shown);
            }
        };
        scene.goal_note(&said);
        None
    }

    /// The box was answered: the goal to open, when it was approved.
    pub(crate) fn close_goal_box(&mut self, approved: bool) -> Option<Stated> {
        self.surface.set_box(None);
        self.shared.set_box(false, false);
        self.shared.set_editable(false);
        let boxed = self.goal_box.take()?;
        approved.then_some(boxed.stated)
    }

    /// Whether the box has the keys: a request comes first.
    pub(super) fn asking_goal(&self, scene: &Scene) -> bool {
        self.goal_box.is_some() && scene.front().is_none()
    }

    pub(super) fn goal_box_key(&mut self, key: &Key) -> Step {
        let answer = self.goal_box.as_mut().and_then(|boxed| boxed.key(key));
        answer.map_or(Step::Continue, Step::Goal)
    }

    /// Put the box in the prompt's place. The rows it takes.
    pub(super) fn paint_goal_box(&mut self, room: Room) -> usize {
        let now = self.ask.now;
        let Some(boxed) = self.goal_box.as_mut() else {
            return 0;
        };
        boxed.tick(now);
        let painted = boxed.paint(room);
        let rows = painted.lines.len();
        self.surface.set_box(Some(painted.lines));
        self.shared.set_box(true, false);
        self.shared.set_editable(true);
        rows
    }
}
