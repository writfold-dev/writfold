//! The agent and background-task picker's keys, and opening an agent's
//! transcript or a task's output (#530, #950).
use super::{Present, Step};
use crate::{inline::Inline, pager::Pager};
use std::io::{self, Write};
use writfold_harness_view::{
    picker::{self, Action, Item, Key as PickKey, Mode},
    scene::Scene,
};

impl Present {
    /// The agent or task whose view the picker has open.
    pub(super) fn opened(&self) -> Option<Item> {
        self.picker.focus.filter(|_| self.picker.mode == Mode::Open)
    }

    pub(super) fn roster(scene: &Scene) -> Vec<Item> {
        picker::items(scene)
    }

    /// Open or close the agent/task view when the picker's mode crosses it.
    pub(super) fn crossed<W: Write>(
        &mut self,
        was: Mode,
        screen: &mut Inline<W>,
    ) -> io::Result<()> {
        let now = self.picker.mode;
        if was != Mode::Open && now == Mode::Open {
            self.pager = Some(Pager::default());
            return self.out_overlay(screen, true);
        }
        if was == Mode::Open && now != Mode::Open {
            self.pager = None;
            return self.out_overlay(screen, false);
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
        let roster = Self::roster(scene);
        let action = self.picker.key(key, &roster);
        if roster.is_empty() {
            // Nothing to pick from: the reader's list is closed too (#1770).
            self.reader.close_picker();
        }
        self.crossed(was, screen)?;
        if key == PickKey::Stop && self.picker.confirm.is_none() {
            // Refused (e.g. a retired opened child): clear confirming state on the reader.
            self.reader.move_picker(self.picker.mode);
        }
        if key == PickKey::Mail && self.picker.mailing.is_none() {
            // Refused (the root, a task, or no one): the line the edge began goes.
            self.reader.refuse_mail();
        }
        let sent = if key == PickKey::Send {
            let reader_text = crate::edge::take_mail_sent(&mut self.reader);
            let surface_text = self.surface.take_mail();
            reader_text.or_else(|| surface_text.map(|text| text.trim().to_owned()))
        } else if key == PickKey::Cancel || (key == PickKey::Mail && self.picker.mailing.is_none())
        {
            self.surface.take_mail();
            None
        } else {
            None
        };
        Ok(match (action, sent) {
            (Some(Action::Stop(agent)), _) => Step::Stop(agent),
            (Some(Action::StopTask(id)), _) => Step::StopTask(id),
            (Some(Action::Mail(agent)), Some(text)) => Step::Mail(agent, text),
            (Some(Action::Mail(_)) | None, _) => Step::Continue,
        })
    }
}
