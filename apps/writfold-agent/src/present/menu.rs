//! The composer's command menu on the loop's side (`/`): its keys, and the
//! rows under the prompt.
use super::{Present, Step};
use writfold_harness_view::{scene::Scene, slash};

impl Present {
    /// A key of the command menu. Enter runs a line: a command, or a note
    /// saying why it is none; a prompt never reaches here.
    pub(super) fn menu_key(&mut self, key: slash::Key, scene: &Scene) -> Step {
        let typed = self.surface.typed().to_owned();
        let list = slash::items(&typed, &scene.approvals);
        let Some(line) = self.menu.key(key, &typed, &list) else {
            return Step::Continue;
        };
        self.run_line(line)
    }

    /// A submitted line: a command, a note saying why it is none, or a prompt.
    pub(super) fn run_line(&mut self, line: String) -> Step {
        match slash::parse(&line) {
            Ok(slash::Command::Login) => Step::Login,
            Ok(command) => Step::Slash(command),
            Err(slash::Refused::Unknown(what)) => {
                self.note = Some(format!("no such command: {what}; type / to list them"));
                Step::Continue
            }
            Err(slash::Refused::NotACommand) => Step::Submit(line),
        }
    }

    /// The menu's rows, or the note a refused command left.
    pub(super) fn menu_rows(
        &self,
        scene: &Scene,
        room: writfold_harness_view::layout::Room,
    ) -> Vec<writfold_harness_view::line::Line> {
        if let Some(dialog) = &self.login {
            return dialog.rows(room);
        }
        if self.rewind.is_some() {
            return self.rewind_rows(scene, room);
        }
        if let Some(note) = &self.note {
            let line = writfold_harness_view::line::Line::new(
                writfold_harness_view::line::Tone::Dim,
                format!("  {note}"),
            );
            return vec![writfold_harness_view::layout::fit_line(line, room)];
        }
        let typed = self.surface.typed();
        if !self.menu.shows(typed) {
            return Vec::new();
        }
        let list = slash::items(typed, &scene.approvals);
        self.menu.lines(&list, room)
    }
}
