//! `/goal` on the loop's side (#1600): what it says of the goal as the rows
//! have it, and the box that asks before one is opened. It takes the
//! prompt's place while no request waits and it has the keyboard.
use super::{Present, Step};
use writfold_harness_view::{
    cells::Room,
    decide::Key,
    goal::{self, GoalBox, Stated, Typed},
    line::Line,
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
                self.ask.goal = self.ask.opened();
                return Some(Asked::Shown);
            }
        };
        scene.goal_note(&said);
        None
    }

    /// The box was answered: the goal to open, when it was approved.
    pub(crate) fn close_goal_box(&mut self, approved: bool) -> Option<Stated> {
        self.no_box();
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

    /// The box's rows. `holds`: it has the keyboard.
    pub(super) fn paint_goal_box(&mut self, room: Room, holds: bool) -> Option<Vec<Line>> {
        let painted = self.goal_box.as_ref()?.paint(room, holds);
        self.shared.set_editable(true);
        Some(painted.lines)
    }
}
