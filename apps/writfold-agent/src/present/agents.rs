//! The agent picker's keys, and opening an agent's transcript.
use super::{Present, Step};
use crate::{inline::Inline, pager::Pager};
use std::io::{self, Write};
use writfold_harness::id::AgentId;
use writfold_harness_view::{
    picker::{self, Action, Key as PickKey, Mode},
    scene::Scene,
};

impl Present {
    /// The agent whose transcript the picker has open.
    pub(super) fn opened(&self) -> Option<AgentId> {
        self.picker.focus.filter(|_| self.picker.mode == Mode::Open)
    }

    pub(super) fn roster(scene: &Scene) -> Vec<AgentId> {
        picker::roster(scene)
            .into_iter()
            .map(|(agent, _)| agent)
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
        let roster = Self::roster(scene);
        let action = self.picker.key(key, &roster);
        if roster.is_empty() {
            // Nothing to pick from: the reader's list is closed too (#1770).
            self.shared.close();
        }
        self.crossed(was, screen)?;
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
            (Some(Action::Mail(agent)), Some(text)) => Step::Mail(agent, text.trim().to_owned()),
            (Some(Action::Mail(_)) | None, _) => Step::Continue,
        })
    }
}
