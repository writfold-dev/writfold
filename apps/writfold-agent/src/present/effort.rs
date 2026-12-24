//! The effort on the loop's side (#1375): the slider under the prompt, and
//! what `/effort` and `/model ID` ask for.
use super::{Present, Step};
use crate::providers;
use writfold_harness::event::ModelChoice;
use writfold_harness_view::{
    effort,
    layout::Room,
    line::{Line, Tone},
    scene::Scene,
    slash::Command,
    status::Held,
};

impl Present {
    /// The slider under the prompt, with the empty row under it.
    pub(super) fn slider_rows(
        &self,
        scene: &Scene,
        room: Room,
        height: usize,
    ) -> Option<Vec<Line>> {
        let typed = self.surface.typed();
        let models = self.models_now(scene);
        let (model, letters) = effort::shown(&models, typed)?;
        let (_, rows) = effort::rows(&models, typed)?;
        let at = self.menu.cursor(typed, &rows);
        let free = height.saturating_sub(effort::TRACK_CHROME);
        let columns = effort::columns(room);
        let form = effort::form(model.efforts.words().len(), columns, free);
        let used = Some(&models.used);
        let mut lines = effort::lines(model, used, at, letters, form, room);
        lines.push(Line::new(Tone::Plain, ""));
        Some(lines)
    }

    /// The keys' state while the slider or its sentence shows.
    pub(super) fn sliding(&self, scene: &Scene) -> Option<Held> {
        let typed = self.surface.typed();
        if !self.menu.shows(typed) {
            return None;
        }
        let (_, rows) = effort::rows(&self.models_now(scene), typed)?;
        Some(Held::Slider {
            levels: !rows.is_empty(),
            back: !typed.starts_with(effort::WORD),
        })
    }

    /// `/effort WORD` and `/model ID [EFFORT]` as the one choice they ask
    /// for. The model in use keeps its effort where none is named, and a
    /// choice that changes nothing asks for nothing.
    pub(super) fn chooses(&mut self, command: Command, scene: &Scene) -> Step {
        let used = scene.model.as_ref().unwrap_or(&self.models.used);
        let same = |id: &str| providers::full(id) == providers::full(&used.id);
        let (mut choice, force) = match command {
            Command::Effort { word, force } => {
                let id = used.id.clone();
                (ModelChoice { id, effort: word }, force)
            }
            Command::Model(mut choice, force) => {
                if choice.effort.is_none() && same(&choice.id) {
                    choice.effort.clone_from(&used.effort);
                }
                (choice, force)
            }
            other => return Step::Slash(other),
        };
        // `default`, said outright, is no effort.
        choice.effort = choice.effort.filter(|word| word != effort::DEFAULT);
        if same(&choice.id) && choice.effort == used.effort {
            let id = providers::short(&used.id);
            let at = match &used.effort {
                Some(word) => format!("effort {word}"),
                None => "the default effort".to_owned(),
            };
            // The empty row under the line, as under the slider.
            self.note = Some(format!("{id} is already at {at}\n"));
            return Step::Continue;
        }
        Step::Slash(Command::Model(choice, force))
    }
}
