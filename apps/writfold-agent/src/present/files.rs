//! The file list on the loop's side (#1043): what the input thread and the
//! names thread say, and what a sent prompt brings with it.
use super::Present;
use crate::edge::{Input, at::Said};
use crate::names::Names;
use writfold_harness::event::{Attach, Event, Wanted};
use writfold_harness::tool::Kind;
use writfold_harness_view::paths::{self, Files};

/// The list, its names and what the next prompt brings.
#[derive(Default)]
pub struct Listed {
    pub list: Files,
    pub names: Option<Names>,
    /// A pick waits for rows.
    taking: bool,
    brought: Option<(Vec<String>, Vec<String>)>,
    /// What each prompt not yet sent to the engine brings, by its text.
    held: Vec<Attach>,
}

/// The harness's own call for a picked path: `read` for a file, and for a
/// folder, which `read` refuses, a `search` that lists its names.
fn call(path: String) -> Wanted {
    let (tool, subject, args) = match path.strip_suffix('/') {
        Some(folder) => (
            "search",
            format!("--paths {path}"),
            serde_json::json!({"path": folder}).to_string(),
        ),
        // `read` takes the lines wanted here: none, so the whole file.
        None => ("read", path, String::new()),
    };
    Wanted {
        tool: tool.to_owned(),
        kind: Kind::Read,
        args,
        subject,
        net: false,
        shows: Vec::new(),
    }
}

impl Present {
    /// Take an input of the file list; anything else is given back.
    pub(super) fn files_input(&mut self, input: Input) -> Option<Input> {
        let said = match input {
            Input::File(said) => said,
            other => return Some(other),
        };
        match said {
            Said::Word(word) => {
                let opened = word.is_some() && !self.files.list.open();
                let letters = word.as_ref().map(|word| word.letters.clone());
                if let (true, Some(letters), Some(names)) = (
                    self.files.list.now(word) || opened,
                    letters,
                    &self.files.names,
                ) {
                    names.rows(letters, opened);
                }
            }
            Said::Move(key) => self.files.list.key(key),
            Said::Take(word) => {
                if (self.files.list.now(Some(word.clone())))
                    && let Some(names) = &self.files.names
                {
                    names.rows(word.letters, false);
                }
                self.files.taking = true;
                self.answer_pick();
            }
            Said::LookUp(name) => {
                if let Some(names) = &self.files.names {
                    names.look_up(name);
                }
            }
            Said::Rows(found) => {
                self.files.list.found(found);
                self.answer_pick();
            }
            Said::Brought { paths, unlooked } => self.files.brought = Some((paths, unlooked)),
            Said::Full => {
                self.note = Some(format!("a prompt carries {} files at most", paths::MOST));
            }
        }
        None
    }

    /// Answer a pick once the rows are those of its word.
    fn answer_pick(&mut self) {
        // With no names thread there is no row to wait for.
        let ready = self.files.list.ready() || self.files.names.is_none();
        if self.files.taking && ready {
            self.files.taking = false;
            self.shared.at.answer(self.files.list.focused());
        }
    }

    /// The prompt `text` is on its way: what it brings is kept with it.
    pub(super) fn brings(&mut self, text: &str) {
        // The same words held from before bring nothing now.
        self.files.held.retain(|one| one.text != text);
        if let Some((paths, unlooked)) = self.files.brought.take() {
            self.files.held.push(Attach {
                text: text.to_owned(),
                reads: paths.into_iter().map(call).collect(),
                unlooked,
            });
        }
    }

    /// Start the names of the work tree `tree`.
    pub fn names_of(&mut self, tree: std::path::PathBuf, keys: &crate::edge::Keys) {
        self.files.names = Some(crate::names::start(
            tree,
            keys.sender(),
            self.shared.clone(),
        ));
    }

    /// The event to send before the prompt `text`, when it brings anything.
    pub fn attaching(&mut self, text: &str) -> Option<Event> {
        let at = self.files.held.iter().position(|one| one.text == text)?;
        Some(Event::Attach(Box::new(self.files.held.remove(at))))
    }
}
