//! The command list on the loop's side (`/`): its keys, the rows under the
//! prompt, and `/help`.
use super::{Present, Showing, Size, Step};
use crate::edge::Page;
use crate::inline::Inline;
use crate::pager::Pager;
use std::io::{self, Write};
use writfold_harness::event::ModelChoice;
use writfold_harness_view::{
    declared::{self, Def},
    layout::{self, Room},
    line::{Line, Tone},
    list::{self, Row},
    models,
    scene::Scene,
    sessions,
    slash::{self, Did},
};

impl Present {
    /// The prompt changed to `text`, before the surface takes it.
    pub(super) fn drafted(&mut self, text: &str) {
        // The models open: what is left stands beside their provider.
        let word = writfold_harness_view::models::WORD;
        if text.starts_with(word) && !self.surface.typed().starts_with(word) {
            self.ask_left();
        }
        self.menu.typed();
        // The empty draft after Enter must not wipe what Enter said.
        if !text.is_empty() {
            self.note = None;
            self.asking = None;
        }
    }

    /// A key of the command list. Enter runs a line: a command, or a note
    /// saying why it is none.
    pub(super) fn menu_key(&mut self, key: slash::Key, scene: &Scene) -> Step {
        let typed = self.surface.typed().to_owned();
        let (_, rows) = self.found(&typed, scene);
        self.note = None;
        // A question waits: the same key answers yes, and any other drops
        // it. Enter then does nothing: it must not choose the model.
        if let Some(id) = self.asking.take() {
            if key == slash::Key::Allow {
                return Step::Allow { id, on: true };
            }
            if key == slash::Key::List(list::Key::Enter) {
                return Step::Continue;
            }
        }
        match self.menu.key(key, &typed, &rows) {
            Some(Did::Allow(id)) => self.allow_key(id, scene),
            Some(Did::Run(line)) => self.run_line(line),
            Some(Did::Fill(text)) => {
                self.fill(text, key == slash::Key::List(list::Key::Enter));
                Step::Continue
            }
            Some(Did::Say(why)) => {
                self.note = Some(why);
                Step::Continue
            }
            None => Step::Continue,
        }
    }

    /// Ctrl+S on a model: disallow one that is allowed, allow one that is
    /// not, asking first where the file has never listed any.
    fn allow_key(&mut self, id: String, scene: &Scene) -> Step {
        let used = scene.model.as_ref().unwrap_or(&self.models.used);
        if id == used.id {
            self.note = Some(format!(
                "{id} is the session's model: subagents may always use it"
            ));
            return Step::Continue;
        }
        if self.models.allowed.contains(&id) {
            return Step::Allow { id, on: false };
        }
        if self.listed_children {
            return Step::Allow { id, on: true };
        }
        self.asking = Some(id);
        Step::Continue
    }

    /// What the operator's and the project's files allow subagents.
    pub fn marked(&mut self, marks: crate::child_models::Marks) {
        self.listed_children = marks.listed;
        self.models.allowed = marks.allowed;
        self.models.removed = marks.removed;
    }

    /// Put `text` in the prompt. After Enter the input thread clears its
    /// draft, and that empty draft must not take the text away again.
    fn fill(&mut self, text: String, entered: bool) {
        self.surface.load(&text);
        self.filled = entered.then(|| text.clone());
        self.shared.load(text);
        self.menu.typed();
    }

    /// The rows for `typed` and their header.
    fn found(&self, typed: &str, scene: &Scene) -> (String, Vec<Row>) {
        let mut models = self.models.clone();
        if let Some(choice) = &scene.model {
            models.used = choice.clone();
        }
        // The model in use is always a row, whatever could be read.
        if !models.all.iter().any(|model| model.id == models.used.id) {
            models
                .all
                .push(crate::providers::models::known(&models.used.id));
        }
        let known = slash::Known {
            approvals: &scene.approvals,
            models: &models,
            sessions: &self.sessions,
            drafts: &self.drafts,
            declared: &self.declared,
            loaded: &scene.loaded,
        };
        slash::rows(typed, known)
    }

    /// Whether the prompt is at the list of models.
    pub fn choosing_model(&self) -> bool {
        self.surface.typed().starts_with(models::WORD)
    }

    /// Whether the prompt is at the list of report drafts.
    pub fn choosing_report(&self) -> bool {
        self.surface
            .typed()
            .starts_with(writfold_harness_view::drafts::WORD)
    }

    /// Whether the prompt is at the list of sessions.
    pub fn choosing_session(&self) -> bool {
        self.surface.typed().starts_with(sessions::WORD)
    }

    /// The definition the list is on, for Ctrl+O to read.
    pub(super) fn definition(&self, scene: &Scene) -> Option<Def> {
        let typed = self.surface.typed();
        let (_, rows) = self.found(typed, scene);
        let line = self.menu.on(&rows).filter(|_| self.menu.shows(typed))?;
        self.declared.reads(line).cloned()
    }

    /// The models to list, and where they are from.
    pub fn offer(&mut self, header: String, all: impl Iterator<Item = models::Known>, whole: bool) {
        self.models.header = header;
        self.models.whole = whole;
        self.models.all = all.collect();
    }

    /// Why `/model` does not set `choice` unless insisted on.
    pub fn refusal(&self, choice: &ModelChoice) -> Option<String> {
        let mut choice = choice.clone();
        choice.id = crate::providers::short(&choice.id);
        let listed = self.models.all.iter().find(|one| one.id == choice.id);
        let ids = crate::providers::ids();
        let near = writfold_harness::names::near(&choice.id, &ids);
        if let (None, Some((provider, id))) = (listed, near) {
            return Some(format!(
                "there is no provider of that name: did you mean {provider}/{id}? · not set; \
                 /model {} --force uses it as it is",
                choice.id
            ));
        }
        let known = listed
            .cloned()
            .unwrap_or_else(|| crate::providers::models::known(&choice.id));
        models::refusal(&self.models, &known, &choice)
    }

    /// A submitted line: a command, a note saying why it is none, or a prompt.
    pub(super) fn run_line(&mut self, line: String) -> Step {
        match slash::parse(&line) {
            Ok(slash::Command::Login) => Step::Login,
            Ok(slash::Command::Quit) => Step::Quit,
            Ok(slash::Command::Models) => {
                self.fill(models::WORD.to_owned(), true);
                Step::Continue
            }
            Ok(slash::Command::Sessions) => {
                self.fill(sessions::WORD.to_owned(), true);
                Step::Continue
            }
            Ok(slash::Command::Reports) => {
                self.fill(writfold_harness_view::drafts::WORD.to_owned(), true);
                Step::Continue
            }
            Ok(slash::Command::Skills) => {
                self.fill(declared::SKILLS.to_owned(), true);
                Step::Continue
            }
            Ok(slash::Command::Agents) => {
                self.fill(declared::AGENTS.to_owned(), true);
                Step::Continue
            }
            Ok(slash::Command::Agent(id)) => {
                self.note = Some(format!("the model spawns {id}: ask for it in a prompt"));
                Step::Continue
            }
            Ok(command) => Step::Slash(command),
            Err(slash::Refused::Unknown(what)) => {
                self.note = Some(format!("{what} is not a command · /help lists them"));
                Step::Continue
            }
            Err(slash::Refused::NotACommand) => Step::Submit(line),
        }
    }

    /// `/help` and `/usage` are answered here. Every other step is the
    /// loop's.
    pub(super) fn answered_here<W: Write>(
        &mut self,
        step: Step,
        screen: &mut Inline<W>,
        size: Size,
    ) -> io::Result<Step> {
        let step = self.viewed(step, screen)?;
        self.helped(step, screen, size)
    }

    /// `/help`: the pager, from its top.
    fn helped<W: Write>(
        &mut self,
        step: Step,
        screen: &mut Inline<W>,
        size: Size,
    ) -> io::Result<Step> {
        if step != Step::Slash(slash::Command::Help) {
            return Ok(step);
        }
        let mut pager = Pager::default();
        let total = slash::help(crate::VERSION).len();
        pager.moved(Page::Top, total, size.height.saturating_sub(1).max(1));
        self.showing = Showing::Help;
        self.pager = Some(pager);
        self.shared.paged();
        screen.overlay(true)?;
        Ok(Step::Continue)
    }

    /// Whether the command list shows rows now.
    pub(super) fn listing(&self, scene: &Scene) -> bool {
        let typed = self.surface.typed();
        self.menu.shows(typed) && !self.found(typed, scene).1.is_empty()
    }

    /// The list's rows, or the note a command left.
    pub(super) fn menu_rows(&self, scene: &Scene, room: Room) -> Vec<Line> {
        if let Some(dialog) = &self.login {
            return dialog.rows(room);
        }
        if self.rewind.is_some() {
            return self.rewind_rows(scene, room);
        }
        if self.files.list.open() {
            let note = self
                .note
                .as_ref()
                .map(|note| layout::fit_line(Line::new(Tone::Dim, format!("  {note}")), room));
            return self
                .files
                .list
                .lines(room)
                .into_iter()
                .chain(note)
                .collect();
        }
        let typed = self.surface.typed();
        let dim = |words: &str| {
            let line = Line::new(Tone::Dim, format!("  {words}"));
            layout::fit_line(line, room)
        };
        let shows = self.menu.shows(typed);
        let listing = typed.strip_prefix(models::WORD);
        let listing = shows && listing.is_some_and(|rest| !rest.contains(' '));
        // A note takes the list's place, except at the models, where what
        // Ctrl+S said stands under the list it is about.
        if let Some(note) = self.note.as_ref().filter(|_| !listing) {
            return vec![dim(note)];
        }
        if !shows {
            return Vec::new();
        }
        if let Some(id) = &self.asking {
            return vec![
                dim(&format!(
                    "A subagent may then be started on {id}, at any effort it takes."
                )),
                dim("This writes ~/.config/writfold/harness.toml."),
                dim("ctrl+s allows it · esc leaves things as they are"),
            ];
        }
        let (header, rows) = self.found(typed, scene);
        let mut lines = self.menu.lines((&header, &rows), room);
        if listing && !rows.is_empty() {
            lines.extend(match &self.note {
                Some(note) => Some(dim(note)),
                None => models::hint(&self.models).map(dim),
            });
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edge::Input;
    use crate::theme::cells;
    use writfold_harness_view::status::Fields;

    /// Opening, moving in, filling from and closing the list, and typing in
    /// it, ask nothing of the loop, so no event reaches the engine: every
    /// sequence of up to four such inputs.
    #[test]
    fn a_list_that_runs_nothing_reaches_nothing() -> io::Result<()> {
        let typed = |text: &str| Input::Draft {
            text: text.to_owned(),
            cursor: text.len(),
        };
        let inputs = [
            typed("/"),
            typed("/lo"),
            typed(""),
            Input::Menu(slash::Key::List(list::Key::Down)),
            Input::Menu(slash::Key::List(list::Key::PageDown)),
            Input::Menu(slash::Key::List(list::Key::Up)),
            Input::Menu(slash::Key::Tab),
            Input::Menu(slash::Key::Esc),
        ];
        let size = Size {
            width: 80,
            height: 24,
        };
        let (scene, count) = (Scene::default(), inputs.len());
        for tape in 0..count.pow(4) {
            let mut present = Present::new(Fields::default(), cells);
            let mut screen = Inline::new(Vec::new());
            let mut rest = tape;
            for _ in 0..4 {
                let step =
                    present.input(inputs[rest % count].clone(), &mut screen, &scene, size)?;
                assert_eq!(step, Step::Continue, "tape {tape}");
                rest /= count;
            }
        }
        Ok(())
    }

    #[test]
    fn help_opens_the_pager_at_its_top_and_a_path_is_a_prompt() -> io::Result<()> {
        let size = Size {
            width: 80,
            height: 12,
        };
        let (scene, mut screen) = (Scene::default(), Inline::new(Vec::new()));
        let mut present = Present::new(Fields::default(), cells);
        let help = Input::Submit("/help".into());
        assert_eq!(
            present.input(help, &mut screen, &scene, size)?,
            Step::Continue
        );
        assert!(present.paging() && present.shared.take_paged());
        present.paint(0, &mut screen, &scene, size, "idle")?;
        present.input(Input::Page(Page::Close), &mut screen, &scene, size)?;
        assert!(!present.paging());
        let path = "/home/u/x.rs fails to build";
        assert_eq!(present.run_line(path.into()), Step::Submit(path.into()));
        assert_eq!(present.run_line("/quit".into()), Step::Quit);
        assert_eq!(present.run_line("/nope".into()), Step::Continue);
        let painted = String::from_utf8_lossy(&screen.finish()?).into_owned();
        assert!(painted.contains("Commands") && painted.contains("help · rows 1–11 of"));
        Ok(())
    }

    /// `/model` opens the models, Enter on one that takes an effort opens
    /// its efforts, Esc goes back, Enter there asks for both; a model typed
    /// whole is asked for as it is, listed or not.
    #[test]
    fn a_model_is_chosen_in_two_steps_or_typed() -> io::Result<()> {
        let size = Size {
            width: 80,
            height: 24,
        };
        let (scene, mut screen) = (Scene::default(), Inline::new(Vec::new()));
        let mut present = Present::new(Fields::default(), cells);
        present.models.used.id = "gpt-6-luna".into();
        let empty = || Input::Draft {
            text: String::new(),
            cursor: 0,
        };
        let mut press = |present: &mut Present, key| -> io::Result<Step> {
            let step = present.input(Input::Menu(key), &mut screen, &scene, size)?;
            if key == slash::Key::List(list::Key::Enter) {
                present.input(empty(), &mut screen, &scene, size)?;
            }
            Ok(step)
        };
        let (enter, down) = (
            slash::Key::List(list::Key::Enter),
            slash::Key::List(list::Key::Down),
        );
        present.surface.load("/model");
        assert_eq!(press(&mut present, enter)?, Step::Continue);
        assert!(present.choosing_model());
        assert_eq!(press(&mut present, enter)?, Step::Continue);
        assert_eq!(present.surface.typed(), "/model gpt-6-luna ");
        press(&mut present, slash::Key::Esc)?;
        assert_eq!(present.surface.typed(), "/model ");
        press(&mut present, enter)?;
        press(&mut present, down)?;
        let chosen = |id: &str, effort: Option<&str>| {
            Step::Slash(slash::Command::Model(
                writfold_harness::event::ModelChoice {
                    id: id.into(),
                    effort: effort.map(str::to_owned),
                },
                false,
            ))
        };
        assert_eq!(
            press(&mut present, enter)?,
            chosen("gpt-6-luna", Some("none"))
        );
        assert_eq!(
            present.surface.typed(),
            "",
            "the prompt is empty after a choice"
        );
        for (line, want) in [
            ("/model gpt-6-luna", chosen("gpt-6-luna", None)),
            ("/model not-listed", chosen("not-listed", None)),
            ("/model not-listed high", chosen("not-listed", Some("high"))),
        ] {
            present.surface.load(line);
            assert_eq!(press(&mut present, enter)?, want, "{line}");
        }
        Ok(())
    }
}
