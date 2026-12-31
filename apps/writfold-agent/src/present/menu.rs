//! The command list on the loop's side (`/`): its keys, the rows under the
//! prompt, and `/help`.
use super::{Present, Showing, Size, Step};
use crate::edge::Page;
use crate::inline::Inline;
use crate::pager::Pager;
use std::io::{self, Write};
use writfold_harness::event::ModelChoice;
use writfold_harness_view::cells::{Room, fit_line};
use writfold_harness_view::{
    declared::{self, Def},
    effort,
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
        // A key ends what was said of the last paste.
        self.refused = None;
        (self.fields.news.unseen, self.fields.news.folded) = Default::default();
        self.fields.news.removed = None;
        self.fields.news.secret = None;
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
        // What Enter would take is not on the screen: it stays as it is.
        if self.short.get() && effort::listed(&typed) && !rows.is_empty() && key != slash::Key::Esc
        {
            if key == slash::Key::List(list::Key::Enter) {
                let menu = self.menu.clone();
                self.fill(typed, true);
                self.menu = menu;
            }
            return Step::Continue;
        }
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
        let did = if effort::listed(&typed) {
            let line = self.menu.on(&rows);
            let levels = line.map_or_else(Vec::new, |line| {
                effort::levels(&self.models_now(scene), line)
            });
            self.menu.model_key(key, &typed, &rows, &levels)
        } else {
            self.menu.key(key, &typed, &rows)
        };
        match did {
            Some(Did::Allow(id)) => self.allow_key(id, scene),
            Some(Did::Run(line)) => self.run_line(line, scene),
            Some(Did::Fill(text)) => {
                // ← or → after letters keeps the cursor it just moved.
                let moved = matches!(key, slash::Key::Lower | slash::Key::Higher)
                    .then(|| self.menu.clone());
                self.fill(text, key == slash::Key::List(list::Key::Enter));
                self.menu = moved.unwrap_or_default();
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
        let short = crate::providers::short(&id);
        let full = crate::providers::full(&id);
        if full == crate::providers::full(&self.in_use(scene).id) {
            self.note = Some(format!(
                "{short} is the session's model: subagents may always use it"
            ));
            return Step::Continue;
        }
        if self
            .models
            .allowed
            .iter()
            .any(|one| one == &short || one == &full || one == &id)
        {
            return Step::Allow {
                id: short,
                on: false,
            };
        }
        if self.listed_children {
            return Step::Allow {
                id: short,
                on: true,
            };
        }
        self.asking = Some(short);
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
        self.load_prompt(text);
        self.menu.typed();
    }

    /// The rows for `typed` and their header.
    pub(super) fn found(&self, typed: &str, scene: &Scene) -> (String, Vec<Row>) {
        let models = self.models_now(scene);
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

    /// The models as they stand: the one in use as the session says.
    pub(super) fn models_now(&self, scene: &Scene) -> models::Models {
        let mut models = self.models.clone();
        models.used = self.in_use(scene).clone();
        // The model in use is always a row, whatever could be read.
        let used_full = crate::providers::full(&models.used.id);
        let present = models.all.iter().any(|model| {
            model.id == models.used.id
                || crate::providers::full(&model.id) == used_full
                || (!model.provider.is_empty()
                    && format!("{}/{}", model.provider, model.id) == used_full)
        });
        if !present {
            if models.groups.is_empty() {
                models
                    .all
                    .push(crate::providers::models::known(&models.used.id));
            } else {
                let row = crate::providers::for_model(None, &models.used.id);
                let wire = crate::providers::wire(&models.used.id);
                models
                    .all
                    .push(crate::providers::models::known_for(row.id, &wire));
            }
        }
        models.own = self.reported.all();
        models.starts = (models.all.iter())
            .filter_map(|one| {
                let key = if one.provider.is_empty() {
                    one.id.clone()
                } else {
                    format!("{}/{}", one.provider, one.id)
                };
                let start = self.kept.start(&key).or_else(|| self.kept.start(&one.id))?;
                Some((one.id.clone(), start.0))
            })
            .collect();
        models
    }

    /// What is typed, where it may be a command: not a prompt that begins
    /// with a paste.
    fn command_typed(&self) -> &str {
        let typed = self.surface.typed();
        match self.surface.begins_as_prompt() {
            true => "",
            false => typed,
        }
    }

    /// Whether the prompt is at the list of models.
    pub fn choosing_model(&self) -> bool {
        self.command_typed().starts_with(models::WORD)
    }

    /// Whether the prompt is at the list of report drafts.
    pub fn choosing_report(&self) -> bool {
        self.command_typed()
            .starts_with(writfold_harness_view::drafts::WORD)
    }

    /// Whether the prompt is at the list of sessions.
    pub fn choosing_session(&self) -> bool {
        self.command_typed().starts_with(sessions::WORD)
    }

    /// The definition the list is on, for Ctrl+O to read.
    pub(super) fn definition(&self, scene: &Scene) -> Option<Def> {
        let typed = self.command_typed();
        let (_, rows) = self.found(typed, scene);
        let line = self.menu.on(&rows).filter(|_| self.menu.shows(typed))?;
        self.declared.reads(line).cloned()
    }

    /// Why `/model` does not set `choice` unless insisted on.
    pub fn refusal(&self, choice: &ModelChoice) -> Option<String> {
        let mut choice = choice.clone();
        choice.id = crate::providers::short(&choice.id);
        let full = crate::providers::full(&choice.id);
        let listed = self.models.all.iter().find(|one| {
            one.id == choice.id
                || (!one.provider.is_empty() && format!("{}/{}", one.provider, one.id) == full)
        });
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
    pub(super) fn run_line(&mut self, line: String, scene: &Scene) -> Step {
        match slash::parse(&line) {
            Ok(command @ (slash::Command::Model(..) | slash::Command::Effort { .. })) => {
                self.chooses(command, scene)
            }
            Ok(slash::Command::Efforts) => {
                self.fill(effort::WORD.to_owned(), true);
                Step::Continue
            }
            Ok(slash::Command::Login(provider)) => Step::Login(provider),
            Ok(slash::Command::Quit) => Step::Quit,
            Ok(slash::Command::Models) => {
                self.fill(models::WORD.to_owned(), true);
                Step::Continue
            }
            Ok(slash::Command::Sessions) => {
                self.fill(sessions::WORD.to_owned(), true);
                Step::Continue
            }
            Ok(slash::Command::Report(None)) => {
                self.fill(writfold_harness_view::drafts::WORD.to_owned(), true);
                Step::Continue
            }
            Ok(slash::Command::Skills) => {
                self.fill(declared::SKILLS.to_owned(), true);
                Step::Continue
            }
            Ok(slash::Command::Agents(None)) => {
                self.fill(declared::AGENTS.to_owned(), true);
                Step::Continue
            }
            Ok(slash::Command::Agents(Some(id))) => {
                let id = writfold_harness_view::decide::escape(&id);
                self.note = Some(format!("the model spawns {id}: ask for it in a prompt"));
                Step::Continue
            }
            Ok(command) => Step::Slash(command),
            Err(slash::Refused::Unknown(what)) => {
                let what = writfold_harness_view::decide::escape(&what);
                self.note = Some(format!("{what} is not a command · /help lists them"));
                Step::Continue
            }
            Err(slash::Refused::NotACommand) => Step::Submit(line),
        }
    }

    /// One key of the command list, and what it asks for done.
    pub(super) fn menu_answered<W: Write>(
        &mut self,
        key: slash::Key,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        let step = self.menu_key(key, scene);
        self.answered_here(step, screen, scene, size)
    }

    /// `/help`, `/find` and `/usage` are answered here. Every other step is the
    /// loop's.
    pub(super) fn answered_here<W: Write>(
        &mut self,
        step: Step,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        let step = self.viewed(step, screen)?;
        let step = super::request::open_find(self, step, screen, scene, size)?;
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
        self.reader.open_pager();
        self.out_overlay(screen, true)?;
        Ok(Step::Continue)
    }

    /// Whether the command list shows rows now.
    pub(super) fn listing(&self, scene: &Scene) -> bool {
        let typed = self.surface.typed();
        self.menu.shows(typed) && !self.found(typed, scene).1.is_empty()
    }

    /// The list's rows, or the note a command left.
    /// `taken` are the rows a running turn and the agents have of `height`.
    pub(super) fn menu_rows(
        &self,
        scene: &Scene,
        room: Room,
        (height, taken): (usize, usize),
    ) -> Vec<Line> {
        self.short.set(false);
        if self.picker.mailing.is_some() {
            return self
                .refused
                .as_ref()
                .map_or_else(Vec::new, |refused| super::refused::rows(refused, room));
        }
        if self.rewind.is_some() {
            return self.rewind_rows(scene, room);
        }
        if self.files.list.open() {
            let note = self
                .note
                .as_ref()
                .map(|note| fit_line(Line::new(Tone::Dim, format!("  {note}")), room));
            return self
                .files
                .list
                .lines(room)
                .into_iter()
                .chain(note)
                .collect();
        }
        if let Some(list) = &self.files.skills {
            return list.lines(&self.declared, &scene.loaded, room);
        }
        let typed = self.surface.typed();
        let dim = |words: &str| {
            let line = Line::new(Tone::Dim, format!("  {words}"));
            fit_line(line, room)
        };
        let shows = self.menu.shows(typed) && !self.surface.begins_as_prompt();
        let listing = shows && effort::listed(typed);
        if let Some(refused) = &self.refused {
            return super::refused::rows(refused, room);
        }
        // When the cursor rests on a folded paste, open its preview card where
        // the lists open (#1465).
        if self.surface.paste_at() == Some(false) {
            return self.surface.paste_card(room, height);
        }
        // A note takes the list's place, except at the models, where what
        // Ctrl+S said stands under the list it is about.
        if let Some(note) = self.note.as_ref().filter(|_| !listing) {
            return note.split('\n').map(dim).collect();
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
        if let Some(lines) = self.slider_rows(scene, room, height) {
            return lines;
        }
        let (header, rows) = self.found(typed, scene);
        if listing && !rows.is_empty() {
            let models = self.models_now(scene);
            let listed = (header.as_str(), rows.as_slice());
            let said = self.note.as_deref();
            let screen = (self.menu).screen(&models, listed, said, room, (height, taken));
            self.short.set(screen.short);
            return screen.lines;
        }
        self.menu.lines((&header, &rows), room)
    }
}

/// Grouped multi-provider models to list (#1124).
pub(crate) fn offer_grouped(
    present: &mut Present,
    header: String,
    groups: Vec<models::ProviderGroup>,
    all: impl Iterator<Item = models::Known>,
    whole: bool,
) {
    present.models.header = header;
    present.models.whole = whole;
    present.models.groups = groups;
    present.models.all = all.collect();
}

#[cfg(test)]
mod tests;
