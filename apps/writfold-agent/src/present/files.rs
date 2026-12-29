//! The file list on the loop's side (#1043): what the input thread and the
//! names thread say, and what a sent prompt brings with it.
use super::Present;
use crate::edge::{
    Input,
    words::{Answer, Said},
};
use crate::names::Names;
use writfold_harness::event::{Attach, Event, Named};
use writfold_harness::tool::Kind;
use writfold_harness_view::paths::{self, Files};
use writfold_harness_view::status::Size;
use writfold_harness_view::words::Listing;

/// What a pick says that found no row while the tree is walked.
const STILL: &str = "the files are still being listed; try again in a moment";
/// What an Enter says that was pressed for a box that is gone.
const DOUBLED: &str =
    "that enter was taken for the box that closed; press it again in a moment to send";

/// What a `ctrl+g` says that gave the box nothing.
const LATE: &str = "the box came as you pressed ctrl+g; press it again to answer";

/// The paths, the names not looked up, the places of what is named, and the
/// skills.
type Brought = (Vec<String>, Vec<String>, Vec<(usize, usize)>, Vec<String>);

/// The list, its names and what the next prompt brings.
#[derive(Default)]
pub struct Listed {
    pub list: Files,
    pub names: Option<Names>,
    /// The number of the pick that waits for rows.
    taking: Option<u64>,
    brought: Option<Brought>,
    /// What the prompt just submitted brings, until it is sent or queued
    /// with it; the next input drops what nothing took.
    next: Option<Sent>,
    /// The list of skills (#1669).
    pub skills: Option<Listing>,
}

/// What goes before a prompt that names files or skills.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Bringing {
    /// The skills to load, each once.
    pub skills: Vec<String>,
    pub attach: Option<Event>,
}

/// The same, with the prompt's words, before it is sent.
struct Sent {
    attach: Attach,
    skills: Vec<String>,
}

/// The harness's own call for a picked path: `read` for a file, and for a
/// folder, which `read` refuses, a `search` that lists its names.
fn call(path: String) -> Named {
    let (tool, subject, args) = match path.strip_suffix('/') {
        Some(folder) => (
            "search",
            format!("--paths {path}"),
            serde_json::json!({"path": folder}).to_string(),
        ),
        // `read` takes the lines wanted here: none, so the whole file.
        None => ("read", path, String::new()),
    };
    Named {
        tool: tool.to_owned(),
        kind: Kind::Read,
        args,
        subject,
    }
}

impl Present {
    /// Take an input of the file list; anything else is given back.
    pub(super) fn files_input(&mut self, input: Input) -> Option<Input> {
        let said = match input {
            Input::File(said) => said,
            other => {
                self.files.next = None;
                return Some(other);
            }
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
            Said::Take(word, asked) => {
                if (self.files.list.now(Some(word.clone())))
                    && let Some(names) = &self.files.names
                {
                    names.rows(word.letters, false);
                }
                self.files.taking = Some(asked);
                self.answer_pick();
            }
            Said::LookUp(name) => {
                if let Some(names) = &self.files.names {
                    names.look_up(name);
                }
            }
            Said::Rows(found) => {
                self.files.list.found(found);
                if !self.files.list.looking() && self.note.as_deref() == Some(STILL) {
                    self.note = None;
                }
                self.answer_pick();
            }
            Said::Brought {
                paths,
                unlooked,
                places,
                skills,
            } => self.files.brought = Some((paths, unlooked, places, skills)),
            Said::Acts(places) => self.surface.set_acts(places),
            Said::Skills(list) => self.files.skills = list,
            Said::Marks(places) => self.surface.set_paths(places),
            Said::TooLong(bytes) => self.refused = Some(super::refused::too_large(bytes)),
            Said::NotText => self.refused = Some(super::refused::NOT_TEXT.to_owned()),
            Said::Unseen(count) => self.fields.news.unseen = count,
            Said::Folded((lines, characters)) => {
                self.fields.news.folded = Some(Size { lines, characters });
            }
            Said::Removed(number) => self.fields.news.removed = Some(number),
            Said::Over(bytes) => self.refused = Some(super::refused::over(bytes)),
            Said::Off(why) => self.note = Some(why),
            Said::Still => {
                self.files.taking = None;
                self.note = Some(STILL.to_owned());
            }
            Said::Lost => self.note = Some("that file is gone; nothing was taken".to_owned()),
            Said::Doubled => self.note = Some(DOUBLED.to_owned()),
            Said::Late => self.note = Some(LATE.to_owned()),
            Said::Full => {
                self.note = Some(format!("a prompt carries {} files at most", paths::MOST));
            }
        }
        None
    }

    /// Answer a pick once the rows are those of its word; while the walk may
    /// still bring the first one, say so and keep the pick.
    fn answer_pick(&mut self) {
        // With no names thread there is no row to wait for.
        let ready = self.files.list.ready() || self.files.names.is_none();
        let Some(asked) = self.files.taking.filter(|_| ready) else {
            return;
        };
        let answer = match self.files.list.focused() {
            Some(path) => Answer::Row(path),
            None if self.files.names.is_some() && self.files.list.looking() => Answer::Listing,
            None if self.files.list.lost() => Answer::Lost,
            None => Answer::Nothing,
        };
        if answer != Answer::Listing {
            self.files.taking = None;
        }
        self.shared.at.answer(asked, answer);
    }

    /// The prompt `text` was submitted: what the input thread said it brings
    /// is bound to this submission, not to its words.
    pub(super) fn brings(&mut self, text: &str) {
        let brought = self.files.brought.take();
        self.files.next = brought.map(|(paths, unlooked, places, skills)| Sent {
            attach: Attach {
                text: text.to_owned(),
                named: paths.into_iter().map(call).collect(),
                reads: Vec::new(),
                unlooked,
                places,
            },
            skills,
        });
    }

    /// Start the names of the work tree `tree`.
    pub fn names_of(&mut self, tree: std::path::PathBuf, keys: &crate::edge::Keys) {
        self.files.names = Some(crate::names::start(
            tree,
            keys.sender(),
            self.shared.clone(),
        ));
    }

    /// What goes before the prompt `text` that was just submitted.
    pub fn attaching(&mut self, text: &str) -> Bringing {
        let sent = self.files.next.take();
        sent.filter(|one| one.attach.text == text)
            .map_or_else(Bringing::default, |sent| Bringing {
                skills: sent.skills,
                attach: Some(Event::Attach(Box::new(sent.attach))),
            })
    }
}

#[cfg(test)]
mod tests;
