//! The agent picker's keys, and opening an agent's transcript.
use super::{PAGER_MS, Present, Step};
use crate::{inline::Inline, pager::Pager};
use std::io::{self, Write};
use writfold_harness_view::{
    clock::Cause,
    picker::{self, Action, Item, Key as PickKey, Mode},
    scene::Scene,
};

impl Present {
    /// The row the picker has open: an agent's transcript or a task's output.
    pub(super) fn opened(&self) -> Option<Item> {
        self.picker.focus.filter(|_| self.picker.mode == Mode::Open)
    }

    /// What an open screen has yet to show: a change that came too soon
    /// after its last frame, and an opened task's output, which grows with
    /// no view to say so.
    pub fn follow_output(&mut self, now_ms: u64) {
        let due = (self.paged_at).is_none_or(|at| now_ms.saturating_sub(at) >= PAGER_MS);
        if self.stale && due && self.pager.is_some() {
            self.clock.mark(Cause::Stream);
        }
        let Some(Item::Task(id)) = self.opened() else {
            return;
        };
        let written = self.tasks.as_ref().and_then(|tasks| tasks.written(id));
        if written != self.written {
            self.written = written;
            self.clock.mark(Cause::Stream);
        }
    }

    pub(super) fn roster(scene: &Scene) -> Vec<Item> {
        picker::roster(scene)
            .into_iter()
            .map(|(item, _)| item)
            .collect()
    }

    /// Open or close the agent view when the picker's mode crosses it.
    pub(super) fn crossed<W: Write>(
        &mut self,
        was: Mode,
        screen: &mut Inline<W>,
    ) -> io::Result<()> {
        let now = self.picker.mode;
        if was != Mode::Open && now == Mode::Open {
            self.pager = Some(Pager::default());
            return screen.overlay(true);
        }
        if was == Mode::Open && now != Mode::Open {
            self.pager = None;
            return screen.overlay(false);
        }
        Ok(())
    }

    pub(super) fn pick<W: Write>(
        &mut self,
        key: PickKey,
        screen: &mut Inline<W>,
        scene: &Scene,
    ) -> io::Result<Step> {
        let was = self.picker.mode;
        let action = self.picker.key(key, &Self::roster(scene));
        self.crossed(was, screen)?;
        // The reader goes to an opened view on Enter and Ctrl+T; where there
        // was nothing to open, it is told where the picker stayed.
        let opens = matches!(key, PickKey::Enter | PickKey::Jump);
        if opens && self.picker.mode != Mode::Open {
            self.shared.moved(self.picker.mode);
        }
        // Only what runs can be stopped.
        let ended = |id| (scene.tasks.iter()).any(|task| task.id == id && task.ended.is_some());
        if matches!(self.picker.confirm, Some(Item::Task(id)) if ended(id)) {
            self.picker.confirm = None;
        }
        if key == PickKey::Mail && self.picker.mailing.is_none() {
            // Refused (the root, or no one): the line the edge began goes.
            self.shared.refuse_mail();
        }
        let line = if matches!(key, PickKey::Send | PickKey::Cancel)
            || (key == PickKey::Mail && self.picker.mailing.is_none())
        {
            self.surface.take_mail()
        } else {
            None
        };
        Ok(match (action, line) {
            (Some(Action::Stop(agent)), _) => Step::Stop(agent),
            (Some(Action::StopTask(id)), _) => Step::StopTask(id),
            (Some(Action::Mail(agent)), Some(text)) => Step::Mail(agent, text.trim().to_owned()),
            (Some(Action::Mail(_)) | None, _) => Step::Continue,
        })
    }
}
