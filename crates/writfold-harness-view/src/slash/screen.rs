//! The keys of `/model` in one screen (#1375): ↑ and ↓ choose the model,
//! ← and → the level under it, and Enter takes both.
use super::{Did, Key, Menu};
use crate::{
    effort,
    list::{self, List, Row},
};

impl Menu {
    /// Where the cursor of the slider under the list stands.
    pub fn level(&self, levels: &[Row]) -> Option<usize> {
        let moved =
            (self.level.focused()).and_then(|id| levels.iter().position(|row| row.id == id));
        moved.or_else(|| effort::opened(levels))
    }

    /// One key at the list of models; `levels` are the slider's rows for the
    /// model in focus, none where it has no slider.
    pub fn model_key(
        &mut self,
        key: Key,
        typed: &str,
        rows: &[Row],
        levels: &[Row],
    ) -> Option<Did> {
        match key {
            Key::Lower | Key::Higher => {
                let from = self.level(levels)?;
                let to = match key {
                    Key::Lower => from.saturating_sub(1),
                    _ => (from.saturating_add(1)).min(levels.len().saturating_sub(1)),
                };
                self.level = List::on(levels.get(to)?.id.clone());
                None
            }
            Key::List(list::Key::Enter) => {
                let level = self.level(levels).and_then(|at| levels.get(at));
                let model = self.on(rows).map(str::trim_end);
                let run = level.map(|row| row.id.as_str()).or(model);
                Some(Did::Run(run.unwrap_or_else(|| typed.trim()).to_owned()))
            }
            Key::List(_) => {
                // Another model's slider starts again.
                self.level = List::default();
                self.key(key, typed, rows)
            }
            Key::Tab | Key::Esc | Key::Allow => self.key(key, typed, rows),
        }
    }
}
