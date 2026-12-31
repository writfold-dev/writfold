//! The rewind list (#454): Esc twice on an empty prompt lists the prompts
//! the main agent was given, under the prompt. Up and Down move, Enter goes
//! back to before the chosen prompt and puts its words in the editor to
//! change and send again, Esc closes.
use super::{Present, Step};
use crate::edge::Rewind;
use writfold_harness_view::cells::Room;
use writfold_harness_view::{
    line::Line,
    list::{Around, List, Pick, Row},
    scene::Scene,
};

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
                self.rewind = Some(List::on((count - 1).to_string()));
                self.local.rewinding = true;
                Step::Continue
            }
            Rewind::Key(key) => {
                let rows = prompts(scene);
                let picked = self.rewind.as_mut().and_then(|list| list.key(key, &rows));
                let Some(Pick::Row(id)) = picked else {
                    return Step::Continue;
                };
                self.close_rewind();
                let keep = id.parse::<usize>().ok();
                let chosen = keep.and_then(|at| Some((at, scene.prompts.get(at)?.clone())));
                let Some((keep, (text, blocks))) = chosen else {
                    return Step::Continue;
                };
                super::input::load_prompt_with_blocks(self, text, blocks);
                Step::Rewind(keep)
            }
            Rewind::Close => {
                self.close_rewind();
                Step::Continue
            }
        }
    }

    pub(super) fn close_rewind(&mut self) {
        self.rewind = None;
        self.local.rewinding = false;
    }

    /// The list's rows, the newest prompt last.
    pub(super) fn rewind_rows(&self, scene: &Scene, room: Room) -> Vec<Line> {
        let around = Around {
            header: Some("rewind to before a prompt · enter edits it · esc closes"),
            more: "↑ for the older ones",
        };
        (self.rewind.as_ref())
            .map(|list| list.lines(&prompts(scene), around, room))
            .unwrap_or_default()
    }
}

/// The prompts as rows; a row's identity is its place in the conversation.
fn prompts(scene: &Scene) -> Vec<Row> {
    (scene.prompts.iter().enumerate())
        .map(|(at, (text, _))| Row {
            id: at.to_string(),
            label: format!("{:>3}", at + 1),
            middle: super::flat(text),
            ..Row::default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::cells;
    use writfold_harness_view::list::Key;
    use writfold_harness_view::status::Fields;

    fn present() -> Present {
        Present::new(Fields::default(), cells)
    }

    fn scene(prompts: &[&str]) -> Scene {
        let mut scene = Scene::default();
        scene.prompts = prompts
            .iter()
            .map(|p| ((*p).to_owned(), Vec::new()))
            .collect();
        scene
    }

    fn room() -> Room {
        Room {
            draw: writfold_harness_view::cells::Draw::Full,
            width: 60,
            measure: cells,
        }
    }

    #[test]
    fn the_list_opens_on_the_newest_prompt_moves_and_enter_rewinds_to_the_chosen_one() {
        let (mut present, scene) = (present(), scene(&["one", "two\nlines", "three"]));
        assert_eq!(present.rewind_key(Rewind::Open, &scene), Step::Continue);
        assert!(present.local.rewinding);
        let rows: Vec<String> = present
            .rewind_rows(&scene, room())
            .iter()
            .map(|l| l.text.clone())
            .collect();
        assert_eq!(rows.len(), 4);
        assert!(rows[3].contains("3  three"), "{rows:?}");
        present.rewind_key(Rewind::Key(Key::Up), &scene);
        present.rewind_key(Rewind::Key(Key::Up), &scene);
        present.rewind_key(Rewind::Key(Key::Up), &scene);
        assert_eq!(
            present.rewind,
            Some(List::on("0".into())),
            "it stops at the first"
        );
        present.rewind_key(Rewind::Key(Key::Down), &scene);
        assert_eq!(
            present.rewind_key(Rewind::Key(Key::Enter), &scene),
            Step::Rewind(1)
        );
        assert!(!present.local.rewinding);
        assert_eq!(
            present.surface.typed(),
            "two\nlines",
            "the prompt is back to be edited"
        );
        assert!(present.reader.draft_non_empty());
    }

    #[test]
    fn with_no_prompt_there_is_nothing_to_rewind_and_esc_closes_the_list() {
        let (mut present, empty) = (present(), scene(&[]));
        present.rewind_key(Rewind::Open, &empty);
        assert!(!present.local.rewinding && present.note.is_some());
        let some = scene(&["one"]);
        present.rewind_key(Rewind::Open, &some);
        present.rewind_key(Rewind::Close, &some);
        assert!(present.rewind.is_none() && !present.local.rewinding);
    }
}
