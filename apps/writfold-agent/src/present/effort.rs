//! The effort on the loop's side (#1375): the slider under the prompt, and
//! what `/effort` and `/model ID` ask for.
use super::{Present, Step};
use crate::providers;
use writfold_harness::event::ModelChoice;
use writfold_harness_view::cells::Room;
use writfold_harness_view::{
    effort,
    line::{Line, Tone},
    scene::Scene,
    slash::Command,
    status::Held,
};

/// What the row of a change of model with no effort word ends with: the
/// model is never remembered, and no effort was said.
const NOTHING_KEPT: &str =
    "nothing is remembered: the model is this session's and no effort was named";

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
        let own = models.own.get(&model.id).map(|own| own.word.as_str());
        let used = (Some(&models.used), own);
        let mut lines = effort::lines(model, used, at, letters, form, room);
        lines.push(Line::new(Tone::Plain, ""));
        Some(lines)
    }

    /// The model and effort in use: the last choice sent, until the session
    /// has said it, then what the session says.
    pub(super) fn in_use<'a>(&'a self, scene: &'a Scene) -> &'a ModelChoice {
        let said = scene.model.as_ref().unwrap_or(&self.models.used);
        self.chosen.last().unwrap_or(said)
    }

    /// The session said `choice` is in use: it is waited for no longer.
    pub(super) fn now_in_use(&mut self, choice: &ModelChoice) {
        let full = |one: &ModelChoice| providers::full(&one.id);
        let at = (self.chosen.iter())
            .position(|one| full(one) == full(choice) && one.effort == choice.effort);
        if let Some(at) = at {
            self.chosen.remove(at);
        }
    }

    /// Where the effort of `choice` is from, when it is not the model's
    /// own.
    pub fn effort_from(&self, choice: &ModelChoice) -> Option<&'static str> {
        let effort = choice.effort.as_ref()?;
        match self.kept.start(&choice.id) {
            Some((word, from)) if word == *effort && !self.set_here => Some(from),
            _ => Some("this session"),
        }
    }

    /// The keys' state while the slider or its sentence shows.
    pub(super) fn sliding(&self, scene: &Scene) -> Option<Held> {
        let typed = self.surface.typed();
        if !self.menu.shows(typed) {
            return None;
        }
        let models = self.models_now(scene);
        if effort::listed(typed) && self.short.get() {
            // Only Esc acts on a screen too short to choose on.
            return Some(Held::Slider { levels: false });
        }
        if effort::listed(typed) {
            let (_, rows) = self.found(typed, scene);
            let line = self.menu.on(&rows)?;
            let levels = !effort::levels(&models, line).is_empty();
            return Some(Held::Models { levels });
        }
        let (_, rows) = effort::rows(&models, typed)?;
        Some(Held::Slider {
            levels: !rows.is_empty(),
        })
    }

    /// `/effort WORD` and `/model ID [EFFORT]` as the one choice they ask
    /// for. The model in use keeps its effort where none is named, and a
    /// choice that changes nothing asks for nothing.
    pub(super) fn chooses(&mut self, command: Command, scene: &Scene) -> Step {
        let used = self.in_use(scene).clone();
        // Whether the line names an effort: that one is remembered (#1382).
        let named = match &command {
            Command::Effort { .. } => true,
            Command::Model(choice, _) => choice.effort.is_some(),
            _ => false,
        };
        let same = |id: &str| providers::full(id) == providers::full(&used.id);
        let (mut choice, force) = match command {
            Command::Effort { word, force } => {
                let id = used.id.clone();
                (ModelChoice { id, effort: word }, force)
            }
            Command::Model(mut choice, force) => {
                if choice.effort.is_none() {
                    // A word is never carried from one model to another.
                    match same(&choice.id) {
                        true => choice.effort.clone_from(&used.effort),
                        false => {
                            choice.effort = self.kept.start(&choice.id).map(|(word, _)| word);
                        }
                    }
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
            // A choice said out loud is a choice, whatever is in use: the
            // default may change (#1382).
            let end = match named && self.refusal(&choice).is_none() {
                true => self.kept.set(&choice.id, choice.effort.as_deref()),
                false => None,
            };
            let end = end.map_or_else(String::new, |end| format!(" · {end}"));
            // The empty row under the line, as under the slider.
            self.note = Some(format!("{id} is already at {at}{end}"));
            return Step::Continue;
        }
        // What the loop refuses is never in use, so it is not waited for.
        // A word sent with `--force` is not remembered.
        let refused = self.refusal(&choice).is_some();
        if force || !refused {
            self.chosen.push(choice.clone());
            self.set_here = true;
        }
        self.row_end = match named {
            true if !refused => self.kept.set(&choice.id, choice.effort.as_deref()),
            true => None,
            false => Some(NOTHING_KEPT.to_owned()),
        };
        Step::Slash(Command::Model(choice, force))
    }
}

/// Drop a pending choice that was refused or awaits consent (#1124).
pub(crate) fn unchoose(present: &mut Present, choice: &ModelChoice) {
    present.now_in_use(choice);
}

/// Re-queue a pending choice once the consent box approves it (#1124).
pub(crate) fn rechoose(present: &mut Present, choice: ModelChoice) {
    present.chosen.push(choice);
    present.set_here = true;
}

#[cfg(test)]
mod tests;
