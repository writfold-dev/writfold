//! The rewind list (#454): Esc twice on an empty prompt lists the prompts
//! the main agent was given, under the prompt. Up and Down move, Enter goes
//! back to before the chosen prompt and puts its words in the editor to
//! change and send again, Esc closes.
use super::{Present, Step};
use crate::edge::Rewind;
use writfold_harness_view::{
    layout::{self, Room},
    line::{Fill, Line, Tone},
    scene::Scene,
};

/// The most prompts the list shows, the newest.
const SHOWN: usize = 8;

impl Present {
    /// A key of the rewind list.
    pub(super) fn rewind_key(&mut self, key: Rewind, scene: &Scene) -> Step {
        let count = scene.prompts.len();
        match key {
            Rewind::Open if count == 0 => {
                self.note = Some("nothing to rewind: no prompt was sent yet".to_owned());
                Step::Continue
            }
            Rewind::Open => {
                self.rewind = Some(count - 1);
                self.shared.set_rewinding(true);
                Step::Continue
            }
            Rewind::Up => {
                self.rewind = self.rewind.map(|at| at.saturating_sub(1));
                Step::Continue
            }
            Rewind::Down => {
                self.rewind = self.rewind.map(|at| (at + 1).min(count.saturating_sub(1)));
                Step::Continue
            }
            Rewind::Close => {
                self.close_rewind();
                Step::Continue
            }
            Rewind::Enter => {
                let chosen = self
                    .rewind
                    .and_then(|at| Some((at, scene.prompts.get(at)?.clone())));
                self.close_rewind();
                let Some((keep, text)) = chosen else {
                    return Step::Continue;
                };
                self.surface.load(&text);
                self.shared.load(text);
                Step::Rewind(keep)
            }
        }
    }

    fn close_rewind(&mut self) {
        self.rewind = None;
        self.shared.set_rewinding(false);
    }

    /// The list's rows: the newest prompts, the chosen one filled.
    pub(super) fn rewind_rows(&self, scene: &Scene, room: Room) -> Vec<Line> {
        let Some(chosen) = self.rewind else {
            return Vec::new();
        };
        let first = (chosen + 1).saturating_sub(SHOWN);
        let mut rows = vec![layout::fit_line(
            Line::new(
                Tone::Dim,
                "  rewind to before a prompt · enter edits it · esc closes",
            ),
            room,
        )];
        for (at, text) in scene.prompts.iter().enumerate().skip(first).take(SHOWN) {
            let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut line = Line::new(Tone::Plain, "  ");
            line.push(Tone::Accent, &format!("{:>3}  ", at + 1));
            line.push(Tone::Plain, &one_line);
            let line = if at == chosen {
                line.filled(Fill::Focus)
            } else {
                line
            };
            rows.push(layout::fit_line(line, room));
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::cells;
    use writfold_harness_view::status::Fields;

    fn present() -> Present {
        Present::new(Fields::default(), cells)
    }

    fn scene(prompts: &[&str]) -> Scene {
        let mut scene = Scene::default();
        scene.prompts = prompts.iter().map(|p| (*p).to_owned()).collect();
        scene
    }

    fn room() -> Room {
        Room {
            width: 60,
            measure: cells,
        }
    }

    #[test]
    fn the_list_opens_on_the_newest_prompt_moves_and_enter_rewinds_to_the_chosen_one() {
        let (mut present, scene) = (present(), scene(&["one", "two\nlines", "three"]));
        assert_eq!(present.rewind_key(Rewind::Open, &scene), Step::Continue);
        assert!(present.shared.rewinding());
        let rows: Vec<String> = present
            .rewind_rows(&scene, room())
            .iter()
            .map(|l| l.text.clone())
            .collect();
        assert_eq!(rows.len(), 4);
        assert!(rows[3].contains("3  three"), "{rows:?}");
        present.rewind_key(Rewind::Up, &scene);
        present.rewind_key(Rewind::Up, &scene);
        present.rewind_key(Rewind::Up, &scene);
        assert_eq!(present.rewind, Some(0), "it stops at the first");
        present.rewind_key(Rewind::Down, &scene);
        assert_eq!(present.rewind_key(Rewind::Enter, &scene), Step::Rewind(1));
        assert!(!present.shared.rewinding());
        assert_eq!(
            present.surface.typed(),
            "two\nlines",
            "the prompt is back to be edited"
        );
        assert_eq!(present.shared.take_loaded().as_deref(), Some("two\nlines"));
    }

    #[test]
    fn with_no_prompt_there_is_nothing_to_rewind_and_esc_closes_the_list() {
        let (mut present, empty) = (present(), scene(&[]));
        present.rewind_key(Rewind::Open, &empty);
        assert!(!present.shared.rewinding() && present.note.is_some());
        let some = scene(&["one"]);
        present.rewind_key(Rewind::Open, &some);
        present.rewind_key(Rewind::Close, &some);
        assert!(present.rewind.is_none() && !present.shared.rewinding());
    }
}
